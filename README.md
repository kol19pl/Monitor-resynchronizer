# Monitor Resynchronizer

Program w Rust, który rozwiązuje problem synchronizacji monitora z kartą graficzną po restarcie systemu.

## Opis problemu
Po restarcie systemu monitor źle synchronizuje się z częstotliwością karty graficznej. Problem znika po restarcie monitora.

## Rozwiązanie
Program uruchamia się przy starcie systemu i wyłącza/włącza monitor, co rozwiązuje problem synchronizacji.

## Jak działa
- Wyłącza monitor (domyślnie na 5 sekund, czas konfigurowalny w UI)
- Następnie włącza monitor
- Opcjonalnie uruchamia się przy logowaniu użytkownika (autostart przez rejestr: `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`)
- Opcjonalny globalny skrót klawiszowy (F1-F12) do ręcznego uruchomienia resyncu

## Wymagania
- Windows
- Rust (do kompilacji)

## Instalacja
1. Skompiluj program: `cargo build --release`
2. Uruchom `monitor_resync.exe` i włącz opcję "Autostart z systemem" — program doda się do autostartu przez rejestr Windows.

Alternatywnie możesz ręcznie skopiować `target/release/monitor_resync.exe` do folderu autostartu: `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Startup`.

## Ustawienia
Ustawienia zapisywane są w `%APPDATA%\monitor_resync\settings.json`.

## Tryb diagnostyczny
`monitor_resync.exe --test` generuje raport o monitorach w `%APPDATA%\monitor_resync_test.txt`.

## Kod źródłowy
Program używa Windows API do kontrolowania zasilania monitora.