//! Authenticated diagnostic-only set-power request/acknowledgement.
//! Never compiled into the flight firmware. The acknowledgement reports the
//! requested/configured setpoint, not calibrated RF output power.
use hmac::Mac;
use crate::{config::TEAM_ID, ping::mac};
pub const SIZE: usize = 15;
pub fn allowed(power: i8) -> bool { matches!(power, -9 | 0 | 10 | 20 | 22) }
pub fn encode(id: u32, power: i8, ack: bool) -> [u8; SIZE] {
    let mut f = [0; SIZE];
    f[0] = if ack { 0xD5 } else { 0xD4 };
    f[1] = TEAM_ID;
    f[2..6].copy_from_slice(&id.to_le_bytes());
    f[6] = power as u8;
    let tag = mac(&f[..7]).finalize().into_bytes();
    f[7..].copy_from_slice(&tag[..8]);
    f
}
pub fn decode(data: &[u8], ack: bool) -> Option<(u32, i8)> {
    let f: &[u8; SIZE] = data.try_into().ok()?;
    let power = f[6] as i8;
    if f[0] != (if ack { 0xD5 } else { 0xD4 }) || f[1] != TEAM_ID || !allowed(power)
        || mac(&f[..7]).verify_truncated_left(&f[7..]).is_err() { return None; }
    Some((u32::from_le_bytes([f[2], f[3], f[4], f[5]]), power))
}
