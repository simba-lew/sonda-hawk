# Badania radiowe (tylko na ziemi)

**Nie używać firmware radio-test do lotu. Fizycznie odłączyć przecinak.** Oba urządzenia muszą mieć firmware z dodatkową funkcją Cargo radio-test. Zwykła kompilacja bez tej funkcji pozostaje lotna.

- Gondola: `cargo build --release --features balloon,radio-test`
- Heltec: `cargo build --release --features ground,radio-test`
- Flashowanie zgodnie z README i konfiguracją sprzętu; klucz lokalny jak dotychczas.
- Panel: `python3 scripts/panel.py --port /dev/ttyUSB0 --radio-test`
- Otwórz http://127.0.0.1:8000/radio, potwierdź firmware, ustaw moce obu stron, następnie parametry testu i rozpocznij serię.
- Standardowe poziomy: -9, 0, 10, 20 dBm. Pełne 22 dBm tylko na stanowisku ekranowanym lub po potwierdzeniu zgodności całego toru z obowiązującymi limitami; opcja `--rf-lab-22`.
- Potwierdzenie mocy dotyczy wartości zadanej, nie pomiaru RF. Przed serią zweryfikuj ustawienia.
- Jedna próba POKE bez ponowień, odstęp minimum 5 s; zwykła telemetria pozostaje co 10 s. PDR pełnej wymiany nie jest osobnym PDR obu kierunków.
- Próbki i markery są zapisywane do logu panelu. Wczytanie logu lub JSON pozwala odtworzyć wykres i tabelę. CSV zawiera datę, ID i konfigurację.
- W przypadku braku potwierdzenia mocy przerwij pomiar; przywróć komunikację blisko stanowiska.
- Testy: 500/1000/2000 m, orientacja, RS41 ON/OFF/ON. Zapisuj wysokości anten i uwagi.
- Przed lotem ponownie wgraj właściwy firmware bez radio-test. Testowa kompilacja celowo nie uruchamia mechanizmu wykonawczego ani failsafe.

Status: wymaga kompilacji ESP32-S3 i testu na obu fizycznych płytkach. Nie traktować wyników jako kalibracji mocy ani gwarancji zasięgu lotnego.
