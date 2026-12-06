# Badania radiowe v2 (tylko na ziemi)

**Nie używać firmware radio-test do lotu. Fizycznie odłączyć przecinak.** Nie zmieniono logiki sterowania przecinakiem ani failsafe. Gałąź rozwojowa nie jest zatwierdzonym firmware lotnym (także logger wymaga testów).

## Kompilacja i uruchomienie

- Gondola (porównanie z wcześniejszym SF7): `cargo build --release --features balloon,radio-test`
- Heltec: `cargo build --release --features ground,radio-test`
- RX Boost jako niezależna zmienna: dopisz `,radio-rx-boost` do listy features danego urządzenia. Można włączyć na jednej stronie albo obu; nie zmienia formatu radiowego.
- Opcjonalny zapis lokalnych próbek co około 2 s: dopisz `,radio-local-log` podczas kompilacji gondoli.
- Flashowanie zgodnie z README, ten sam lokalny klucz. Oba urządzenia powinny mieć v2. Panel: `./start.sh --port /dev/ttyUSB0 --radio-test`; otwórz http://127.0.0.1:8000/radio i sprawdź firmware.

## Moc i pomiary

- Ustaw Heltec i T-Beam osobno lub oba (Heltec pierwszy). Domyślna wartość zadana Helteka w formularzu to 20 dBm, ale po restarcie firmware nadal startuje z 10 dBm. Ustaw i potwierdź dopuszczalny poziom przed pomiarem.
- 20 dBm nie oznacza automatycznie zgodności instalacji RF. 22 dBm jest dostępne w panelu wyłącznie po świadomym uruchomieniu opcji `--rf-lab-22` dla zweryfikowanego zgodnego stanowiska lub stanowiska ekranowanego.
- T-Beam: maksymalnie trzy kolejne transakcje ustawienia mocy; ponowienia po błędzie, nie ciągła transmisja. Brak ACK nie potwierdza ani nie wyklucza ustawienia mocy.
- Po zakończeniu transakcji można mierzyć nawet bez potwierdzenia mocy. W CSV `balloon_tx_dbm` jest puste, gdy moc nieznana; wartości zadane i ostatnie potwierdzenie są oddzielne. Potwierdzenie oznacza programowy setpoint, nie kalibrację RF. Po restarcie gondoli wartość może się zmienić, więc sprawdź ją ponownie.
- Tryb single: jeden POKE (jak v1). Tryb retry: do trzech prób tego samego POKE w odstępach około 1,5 s, zakończenie około 4,5–5 s lub wcześniej po PONG. Odstęp serii min. 5 s; rzeczywisty czas zależy od obsługi radia i USB.
- CSV zapisuje tryb, liczby TX, czas całego okna widziany przez przeglądarkę oraz RTT ostatniej transmisji. Wskaźnik całego okna nie jest PDR pojedynczego pakietu; raportuj także sukces przed ponowieniem. RSSI/SNR tylko dla udanej odpowiedzi.
- RX Boost Helteka jest odczytywany z firmware, RX Boost gondoli deklaruje operator na podstawie wgranego buildu i lokalnego logu.
- Próbki i markery nadal trafiają do logu panelu. Surowe komunikaty RANGE_TX pozwalają odtworzyć retransmisje. Wczytanie logu lub JSON odtwarza tabelę.

## SD

Przy otwarciu nowego pliku logger zapisuje marker, flush, seek i porównuje odczyt. Na USB gondoli szukaj `SD log: ... self-test PASS` oraz kolejnych `SD log: flush OK` (co 30 s). PASS oznacza test ścieżki zapisu/odczytu, nie niezawodność przez cały lot. Przy awarii zachowany fragment może powtórzyć się na początku kolejnego pliku; flush może zawieść po wcześniejszym udanym write. Bufor jest skończony, licznik dropped pokazuje odrzucone linie. Na razie status SD nie jest przesyłany radiowo.

Opcjonalne `LOCAL_SAMPLE` co około 2 s zawierają najnowszy GPS i BME280 (flagi valid/fix); nie są osobnymi transmisjami LoRa. BME280 jest odczytywany co 2 s, próbki mogą zawierać ten sam odczyt.

## Co pozostaje do weryfikacji

- Kompilacja obu wariantów ESP32-S3, test panelu z fizycznymi płytkami, test SD przez minimum przewidywany czas misji i próba kontrolowana przy odłączeniu zasilania.
- SF7/BW125/CR4/5, telemetria co 10 s i STATE co 30 s pozostają bez zmian, aby dało się porównać wyniki.
- Continuous RX wymaga oddzielenia rozpoczęcia odbioru od oczekiwania na IRQ: lora-phy 3.0.1 wywołuje do_rx przy każdym rx(). Nie wystarczy zmienić RxMode. Następny etap: jeden właściciel radia i harmonogram, kontrola kolizji, ciągły nasłuch, liczniki IRQ, osobny wariant SF9.
- Nie wykonywać nieograniczonych transmisji. Uwzględnić zajętość kanału i ograniczenia RF przed kolejnymi testami.
- Nie używać do lotu; nie scalać bez kompilacji i testów sprzętowych.
