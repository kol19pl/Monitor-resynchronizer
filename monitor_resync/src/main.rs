#![windows_subsystem = "windows"]

mod app;
mod autostart;
mod hotkey;
mod i18n;
mod monitor;
mod settings;

fn main() -> eframe::Result {
    // Tryb diagnostyczny: monitor_resync.exe --test
    if std::env::args().any(|a| a == "--test") {
        let report = monitor::debug_report();
        let appdata = std::env::var("APPDATA").unwrap_or_else(|_| ".".to_string());
        let path = std::path::Path::new(&appdata).join("monitor_resync_test.txt");
        if let Err(e) = std::fs::write(&path, &report) {
            eprintln!("Nie udało się zapisać raportu do {}: {}", path.display(), e);
        }
        return Ok(());
    }

    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([420.0, 380.0])
            .with_resizable(false),
        ..Default::default()
    };
    eframe::run_native(
        "Monitor Resync",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}