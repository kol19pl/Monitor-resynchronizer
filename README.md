# Monitor Resynchronizer

Program w Rust, który rozwiązuje problem synchronizacji monitora z kartą graficzną po restarcie systemu.

## Opis problemu
Po restarcie systemu monitor źle synchronizuje się z częstotliwością karty graficznej. Problem znika po restarcie monitora.

## Rozwiązanie
Program uruchamia się przy starcie systemu i wyłącza/włącza monitor, co rozwiązuje problem synchronizacji.

## Jak działa
- Wyłącza monitor na 1 sekundę
- Następnie włącza monitor
- Uruchamia się automatycznie przy logowaniu użytkownika

## Wymagania
- Windows
- Rust (do kompilacji)

## Instalacja
1. Skompiluj program: `cargo build --release`
2. Skopiuj `target/release/monitor_resync.exe` do folderu autostartu: `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Startup`

Program jest już skonfigurowany do autostartu.

## Kod źródłowy
Program używa Windows API do kontrolowania zasilania monitora.