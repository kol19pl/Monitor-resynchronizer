use crate::autostart;
use crate::hotkey::HotkeyThread;
use crate::i18n::t;
use crate::monitor::{self, MonitorInfo};
use crate::settings::{Hotkey, Lang, Settings};
use eframe::egui;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

#[derive(PartialEq, Clone, Copy)]
pub enum Status {
    Idle,
    Running,
    TurningOn,
    Done,
}

pub struct App {
    pub settings: Settings,
    pub monitors: Vec<MonitorInfo>,
    pub status: Status,
    pub hotkey_thread: HotkeyThread,
    pub hotkey_rx: Receiver<()>,
    pub resync_start: Option<Instant>,
    pub last_saved: Option<Instant>,
    pub hotkey_input: String,
    pub hotkey_error: bool,
    /// Czas, po którym zmianę ustawień należy automatycznie zapisać (debounce).
    save_pending_at: Option<Instant>,
}

impl App {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let settings = Settings::load();
        let monitors = monitor::list_monitors();
        let (mut hotkey_thread, hotkey_rx) = HotkeyThread::new();
        if let Some(ref hk) = settings.hotkey {
            hotkey_thread.register(hk);
            hotkey_thread.start();
        }
        let run_on_start = settings.run_on_start;
        let mut settings = settings;
        // Ujednolić ustawienie z faktycznym stanem rejestru (np. po ręcznym usunięciu wpisu).
        if settings.autostart != autostart::is_enabled() {
            settings.autostart = autostart::is_enabled();
        }
        // Walidacja wczytanego skrótu: tylko F1-F12 (0x70-0x7B),
        // żeby uniknąć underflow przy formatowaniu etykiety.
        if settings
            .hotkey
            .as_ref()
            .map_or(false, |hk| !(0x70..=0x7B).contains(&hk.vk))
        {
            settings.hotkey = None;
        }
        let hotkey_input = settings
            .hotkey
            .as_ref()
            .map(|hk| format!("F{}", hk.vk - 0x6F))
            .unwrap_or_default();
        let mut app = Self {
            settings,
            monitors,
            status: Status::Idle,
            hotkey_thread,
            hotkey_rx,
            resync_start: None,
            last_saved: None,
            hotkey_input,
            hotkey_error: false,
            save_pending_at: None,
        };
        if run_on_start {
            app.trigger_resync();
        }
        app
    }

    fn trigger_resync(&mut self) {
        if self.status != Status::Idle {
            return;
        }
        self.status = Status::Running;
        self.resync_start = Some(Instant::now());
    }

    fn tick_resync(&mut self, ctx: &egui::Context) {
        let start = match self.resync_start {
            Some(s) => s,
            None => return,
        };
        let elapsed = start.elapsed();
        let off_dur = Duration::from_secs(self.settings.off_duration_secs);

        match self.status {
            Status::Running => {
                if elapsed >= off_dur {
                    // Wyłączenie przez DDC/CI może zająć chwilę (I2C) —
                    // wykonuj w wątku roboczym, żeby nie zamrażać UI.
                    self.status = Status::TurningOn;
                    self.resync_start = Some(Instant::now());
                    let idx = self.settings.monitor_index;
                    std::thread::spawn(move || {
                        monitor::send_monitor_power_off(idx);
                    });
                }
            }
            Status::TurningOn => {
                if elapsed >= Duration::from_millis(500) {
                    // Włączanie z ponownymi próbami — może trwać do ~2 s.
                    self.status = Status::Done;
                    self.resync_start = Some(Instant::now());
                    let idx = self.settings.monitor_index;
                    std::thread::spawn(move || {
                        monitor::send_monitor_power_on(idx);
                    });
                }
            }
            Status::Done => {
                if elapsed >= Duration::from_millis(1500) {
                    self.status = Status::Idle;
                    self.resync_start = None;
                }
            }
            _ => {}
        }
        ctx.request_repaint();
    }

    fn poll_hotkey(&mut self) {
        loop {
            match self.hotkey_rx.try_recv() {
                Ok(_) => self.trigger_resync(),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => break,
            }
        }
    }

    /// Zaznacza, że ustawienia zmieniły się — zapis wykonuje się
    /// automatycznie (z opóźnieniem debouncującym ~0,8 s), nie trzeba klikać "Zapisz".
    fn schedule_save(&mut self) {
        self.save_pending_at = Some(Instant::now() + Duration::from_millis(800));
    }

    fn flush_pending_save(&mut self) {
        if let Some(at) = self.save_pending_at {
            if Instant::now() >= at {
                self.save_pending_at = None;
                if self.settings.save().is_ok() {
                    self.last_saved = Some(Instant::now());
                }
            }
        }
    }

    fn apply_hotkey_input(&mut self) {
        let input = self.hotkey_input.trim().to_uppercase();
        if input.is_empty() {
            self.settings.hotkey = None;
            self.hotkey_thread.unregister();
            self.hotkey_error = false;
            let _ = self.settings.save();
            return;
        }
        // F1-F12 to kolejno 0x70-0x7B.
        let vk = match input.strip_prefix('F').and_then(|n| n.parse::<u32>().ok()) {
            Some(n @ 1..=12) => 0x6F + n,
            _ => {
                self.hotkey_error = true;
                return;
            }
        };
        self.hotkey_error = false;
        let hk = Hotkey { vk, modifiers: 0 };
        self.settings.hotkey = Some(hk.clone());
        self.hotkey_thread.register(&hk);
        let _ = self.settings.save();
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_hotkey();
        self.tick_resync(ctx);
        self.flush_pending_save();
        if self.save_pending_at.is_some() || self.last_saved.map_or(false, |s| s.elapsed() < Duration::from_secs(2)) {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let lang = self.settings.language;
        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading(t("title", lang));
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                ui.label(t("language", lang));
                let prev_lang = self.settings.language;
                ui.radio_value(&mut self.settings.language, Lang::Pl, t("pl", lang));
                ui.radio_value(&mut self.settings.language, Lang::En, t("en", lang));
                if self.settings.language != prev_lang {
                    self.schedule_save();
                }
            });
            ui.add_space(8.0);
            ui.separator();
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                ui.label(t("duration", lang));
                let mut dur = self.settings.off_duration_secs as f32;
                ui.add(egui::Slider::new(&mut dur, 1.0..=60.0).suffix("s"));
                let new_secs = dur as u64;
                if new_secs != self.settings.off_duration_secs {
                    self.settings.off_duration_secs = new_secs;
                    self.schedule_save();
                }
            });
            ui.add_space(4.0);

            ui.horizontal(|ui| {
                ui.label(t("monitor", lang));
                let primary_word = t("primary", lang);
                let mut items: Vec<String> = vec![t("all_monitors", lang).to_string()];
                for m in self.monitors.iter() {
                    items.push(m.label(primary_word));
                }
                let idx = self.settings.monitor_index.min(items.len() - 1);
                egui::ComboBox::from_id_salt("monitor_sel")
                    .selected_text(items[idx].clone())
                    .show_ui(ui, |ui| {
                        for (i, item) in items.iter().enumerate() {
                            if ui.selectable_value(&mut self.settings.monitor_index, i, item).clicked() {
                                // Lista monitorów могла się zmienić (podłączę/odłączę)
                                // — odśwież, żeby etykiety odpowiadały faktycznym monitorom.
                                self.monitors = monitor::list_monitors();
                                self.schedule_save();
                            }
                        }
                    });
            });
            ui.add_space(4.0);

            let prev_autostart = self.settings.autostart;
            ui.checkbox(&mut self.settings.autostart, t("autostart", lang));
            if self.settings.autostart != prev_autostart {
                let _ = autostart::sync(self.settings.autostart);
                self.schedule_save();
            }
            ui.add_space(4.0);

            let prev_run_on_start = self.settings.run_on_start;
            ui.checkbox(&mut self.settings.run_on_start, t("run_on_start", lang));
            if self.settings.run_on_start != prev_run_on_start {
                self.schedule_save();
            }
            ui.add_space(4.0);

            ui.horizontal(|ui| {
                ui.label(t("hotkey", lang));
                ui.text_edit_singleline(&mut self.hotkey_input);
                if ui.button("OK").clicked() {
                    self.apply_hotkey_input();
                }
            });
            if self.hotkey_error {
                ui.colored_label(egui::Color32::RED, t("hotkey_invalid", lang));
            }
            ui.add_space(8.0);
            ui.separator();
            ui.add_space(8.0);

            if ui.button(t("run", lang)).clicked() {
                self.trigger_resync();
            }
            ui.add_space(4.0);

            let status_text = match self.status {
                Status::Idle => t("status_idle", lang),
                Status::Running => t("status_running", lang),
                Status::TurningOn => t("status_on", lang),
                Status::Done => t("status_done", lang),
            };
            ui.colored_label(
                match self.status {
                    Status::Idle => egui::Color32::GRAY,
                    Status::Running => egui::Color32::YELLOW,
                    Status::TurningOn => egui::Color32::LIGHT_BLUE,
                    Status::Done => egui::Color32::GREEN,
                },
                status_text,
            );
            ui.add_space(8.0);

            if ui.button(t("save", lang)).clicked() {
                if self.settings.save().is_ok() {
                    self.last_saved = Some(Instant::now());
                }
            }
            if let Some(saved) = self.last_saved {
                if saved.elapsed() < Duration::from_secs(2) {
                    ui.colored_label(egui::Color32::GREEN, t("saved", lang));
                }
            }
        });
    }
}