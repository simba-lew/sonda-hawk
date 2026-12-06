//! Balloon log: every log line goes to the serial console as before and also into a RAM buffer,
//! which `sd_log_task` writes to a new file on the SD card (`L0001.TXT`, `L0002.TXT`, ... one file
//! per boot), so the log of a flight can be read afterwards. The card library blocks (for seconds
//! when the card is missing), so this task runs alone on the second CPU core (see `main.rs`). A
//! missing or failed card then never affects the rest of the firmware: the task only logs a
//! warning and retries.

use core::cell::{Cell, RefCell};
use core::fmt::Write;

use critical_section::Mutex;
use embassy_time::{Delay, Duration, Instant, Timer};
use embedded_hal_bus::spi::ExclusiveDevice;
use embedded_sdmmc::{Block, BlockDevice, BlockIdx, Mode, SdCard, TimeSource, Timestamp, VolumeIdx, VolumeManager};
use esp_hal::gpio::Output;
use esp_hal::spi::master::Spi;
use esp_hal::Blocking;
use heapless::Deque;
use log::{info, warn, Level, LevelFilter, Log, Metadata, Record};

/// Log lines waiting for the SD card. A line that does not fit is dropped whole.
const BUFFER_BYTES: usize = 8192;
/// How often the buffer is written to the card, and how often the file is flushed (so a power
/// loss costs at most this much of the log).
const WRITE_PERIOD_MS: u64 = 500;
const FLUSH_PERIOD_MS: u64 = 2_000;
/// Wait after a failed card start before trying again.
const RETRY_S: u64 = 10;
const MAX_FILES: u16 = 9_999;

static BUFFER: Mutex<RefCell<Deque<u8, BUFFER_BYTES>>> = Mutex::new(RefCell::new(Deque::new()));
static DROPPED_LINES: Mutex<Cell<u32>> = Mutex::new(Cell::new(0));

type SdSpi = ExclusiveDevice<Spi<'static, Blocking>, Output<'static>, Delay>;

/// Writes into `BUFFER`; the whole line is dropped if it does not fit.
struct Line {
    bytes: heapless::Vec<u8, 256>,
}

impl Write for Line {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        // An overlong line is cut, not dropped.
        let n = s.len().min(self.bytes.capacity().saturating_sub(self.bytes.len() + 1));
        let _ = self.bytes.extend_from_slice(&s.as_bytes()[..n]);
        Ok(())
    }
}

struct TeeLogger;

impl Log for TeeLogger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        metadata.level() <= Level::Info
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        esp_println::println!("{} - {}", record.level(), record.args());
        let mut line = Line { bytes: heapless::Vec::new() };
        let _ = write!(line, "[{:>9}] {} - {}", Instant::now().as_millis(), record.level(), record.args());
        let _ = line.bytes.push(b'\n');
        critical_section::with(|cs| {
            let mut buf = BUFFER.borrow_ref_mut(cs);
            if buf.capacity() - buf.len() >= line.bytes.len() {
                for b in line.bytes {
                    let _ = buf.push_back(b);
                }
            } else {
                let counter = DROPPED_LINES.borrow(cs);
                counter.set(counter.get().saturating_add(1));
            }
        });
    }

    fn flush(&self) {}
}

/// Installs the logger (console + SD buffer). Call once, first thing in `main`.
pub fn init() {
    // SAFETY: called once at start-up, before any other task runs.
    unsafe {
        let _ = log::set_logger_racy(&TeeLogger);
        log::set_max_level_racy(LevelFilter::Info);
    }
}

/// No real-time clock: files get a fixed date.
struct NoClock;

impl TimeSource for NoClock {
    fn get_timestamp(&self) -> Timestamp {
        Timestamp { year_since_1970: 56, zero_indexed_month: 0, zero_indexed_day: 0, hours: 0, minutes: 0, seconds: 0 }
    }
}

/// Copy without removing: an unsuccessful write must not silently discard the chunk.
fn peek_chunk(out: &mut [u8]) -> usize {
    critical_section::with(|cs| {
        let buf = BUFFER.borrow_ref(cs);
        let n = out.len().min(buf.len());
        for (dst, src) in out[..n].iter_mut().zip(buf.iter()) {
            *dst = *src;
        }
        n
    })
}

fn consume_chunk(n: usize) {
    critical_section::with(|cs| {
        let mut buf = BUFFER.borrow_ref_mut(cs);
        for _ in 0..n { let _ = buf.pop_front(); }
    });
}

fn buffer_status() -> (usize, u32) {
    critical_section::with(|cs| (BUFFER.borrow_ref(cs).len(), DROPPED_LINES.borrow(cs).get()))
}

#[derive(Debug)]
#[allow(dead_code)] // only read through `Debug`, in the warning
enum SdError {
    /// Which step failed, and the library's error.
    Card(&'static str, heapless::String<80>),
    NoFreeName,
}

fn card_error(step: &'static str, e: impl core::fmt::Debug) -> SdError {
    let mut text = heapless::String::new();
    let _ = write!(text, "{:?}", e);
    SdError::Card(step, text)
}

/// Checks the card's first partition before the library parses it: embedded-sdmmc 0.9 panics
/// (divide by zero, which resets the chip) on a boot sector that is not FAT16/FAT32, e.g. a card
/// without a partition table or an exFAT card. Only the partition types the library accepts are
/// looked into; it reports the others as an error by itself.
fn check_fat(vm: &VolumeManager<SdCard<SdSpi, Delay>, NoClock>) -> Result<(), SdError> {
    let mut result = Ok(());
    vm.device(|sd| {
        let mut block = [Block::new()];
        let read = |idx: u32, block: &mut [Block; 1]| {
            sd.read(block, BlockIdx(idx)).map_err(|e| card_error("read", e))
        };
        result = (|| {
            read(0, &mut block)?;
            let mbr = &block[0].contents;
            // partition 1: type at +4, first sector at +8
            if mbr[510] != 0x55 || mbr[511] != 0xAA || !matches!(mbr[446 + 4], 0x04 | 0x06 | 0x0B | 0x0C | 0x0E) {
                return Ok(());
            }
            let start = u32::from_le_bytes([mbr[454], mbr[455], mbr[456], mbr[457]]);
            read(start, &mut block)?;
            let bpb = &block[0].contents;
            let bytes_per_sector = u16::from_le_bytes([bpb[11], bpb[12]]);
            if bytes_per_sector != 512 || bpb[13] == 0 || bpb[16] == 0 {
                return Err(card_error("boot sector", "not FAT16/FAT32 (format it as FAT32 with an MBR)"));
            }
            Ok(())
        })();
        NoClock
    });
    result
}

/// Opens the next unused `Lnnnn.TXT` in the root directory of the first volume.
fn open_log(
    vm: &VolumeManager<SdCard<SdSpi, Delay>, NoClock>,
    name: &mut heapless::String<12>,
) -> Result<embedded_sdmmc::RawFile, SdError> {
    check_fat(vm)?;
    let volume = vm.open_raw_volume(VolumeIdx(0)).map_err(|e| card_error("open volume", e))?;
    let root = vm.open_root_dir(volume).map_err(|e| card_error("open root dir", e))?;
    for n in 1..=MAX_FILES {
        name.clear();
        let _ = write!(name, "L{:04}.TXT", n);
        // Skip only existing names; a genuine I/O failure is not a filename collision.
        let file = match vm.open_file_in_dir(root, name.as_str(), Mode::ReadWriteCreate) {
            Ok(f) => f,
            Err(embedded_sdmmc::Error::FileAlreadyExists) => continue,
            Err(e) => return Err(card_error("create log", e)),
        };
        // Exercise the new log itself: write, flush, seek and compare readback.
        // This checks the filesystem path, not long-term SD reliability.
        let marker = b"HAWKEYE SD SELFTEST v2\n";
        let result = (|| {
            vm.write(file, marker).map_err(|e| card_error("selftest write", e))?;
            vm.flush_file(file).map_err(|e| card_error("selftest flush", e))?;
            vm.file_seek_from_start(file, 0).map_err(|e| card_error("selftest seek", e))?;
            let mut readback = [0u8; b"HAWKEYE SD SELFTEST v2\n".len()];
            let n = vm.read(file, &mut readback).map_err(|e| card_error("selftest read", e))?;
            if n != marker.len() || &readback[..n] != marker {
                return Err(card_error("selftest verify", "readback mismatch"));
            }
            Ok(())
        })();
        if let Err(e) = result {
            let _ = vm.close_file(file);
            return Err(e);
        }
        if let Err(e) = vm.close_dir(root) {
            let _ = vm.close_file(file);
            return Err(card_error("close root dir", e));
        }
        return Ok(file);
    }
    Err(SdError::NoFreeName)
}

/// Writes the log buffer to the SD card, for the whole run.
#[embassy_executor::task]
pub async fn sd_log_task(spi: SdSpi) {
    let mut card = SdCard::new(spi, Delay);
    let mut chunk = [0u8; 256];
    loop {
        // Fresh manager after each failure: stale volume/dir/file handles must not
        // prevent the next mount. The card and SPI device themselves are reused.
        let vm = VolumeManager::new(card, NoClock);
        let mut name = heapless::String::<12>::new();
        match open_log(&vm, &mut name) {
            Ok(file) => {
                info!("SD log: writing to {}; self-test PASS (write/flush/readback)", name);
                let mut last_flush = Instant::now();
                let mut last_health = Instant::now();
                'logging: loop {
                    Timer::after(Duration::from_millis(WRITE_PERIOD_MS)).await;
                    loop {
                        let n = peek_chunk(&mut chunk);
                        if n == 0 { break; }
                        if let Err(e) = vm.write(file, &chunk[..n]) {
                            warn!("SD log: write failed {:?}; retained chunk may duplicate partial tail on recovery", e);
                            break 'logging;
                        }
                        consume_chunk(n);
                    }
                    if last_flush.elapsed() >= Duration::from_millis(FLUSH_PERIOD_MS) {
                        if let Err(e) = vm.flush_file(file) {
                            warn!("SD log: flush failed {:?}", e);
                            break 'logging;
                        }
                        last_flush = Instant::now();
                        if last_health.elapsed() >= Duration::from_secs(30) {
                            let (queued, dropped) = buffer_status();
                            info!("SD log: flush OK; buffered {} bytes; dropped {} lines since boot", queued, dropped);
                            last_health = Instant::now();
                        }
                    }
                }
                if let Err(e) = vm.close_file(file) {
                    warn!("SD log: close failed {:?}", e);
                }
            }
            Err(e) => warn!("SD log: self-test/open FAIL {:?}", e),
        }
        let (mut recovered, _) = vm.free();
        recovered.mark_card_uninit();
        card = recovered;
        let (queued, dropped) = buffer_status();
        warn!("SD log: reopening in {} s; buffered {} bytes; dropped {} lines since boot", RETRY_S, queued, dropped);
        Timer::after(Duration::from_secs(RETRY_S)).await;
    }
}
