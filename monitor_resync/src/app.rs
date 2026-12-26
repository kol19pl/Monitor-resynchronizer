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
                    monitor::send_monitor_power_off(self.settings.monitor_index);
                    self.status = Status::TurningOn;
                    self.resync_start = Some(Instant::now());
                }
            }
            Status::TurningOn => {
                if elapsed >= Duration::from_millis(500) {
                    monitor::send_monitor_power_on(self.settings.monitor_index);
                    self.status = Status::Done;
                    self.resync_start = Some(Instant::now());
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

    fn apply_hotkey_input(&mut self) {
        let input = self.hotkey_input.trim().to_uppercase();
        if input.is_empty() {
            self.settings.hotkey = None;
            self.hotkey_thread.unregister();
            self.hotkey_error = false;
            return;
        }
        let vk = match input.as_str() {
            "F1" => 0x70, "F2" => 0x71, "F3" => 0x72, "F4" => 0x73,
            "F5" => 0x74, "F6" => 0x75, "F7" => 0x76, "F8" => 0x77,
            "F9" => 0x78, "F10" => 0x79, "F11" => 0x7A, "F12" => 0x7B,
            _ => {
                self.hotkey_error = true;
                return;
            }
        };
        self.hotkey_error = false;
        let hk = Hotkey { vk, modifiers: 0 };
        self.settings.hotkey = Some(hk.clone());
        self.hotkey_thread.register(&hk);
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_hotkey();
        self.tick_resync(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let lang = self.settings.language;
        egui::CentralPanel::default().show(ui, |ui| {
            ui.heading(t("title", lang));
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                ui.label(t("language", lang));
                ui.radio_value(&mut self.settings.language, Lang::Pl, t("pl", lang));
                ui.radio_value(&mut self.settings.language, Lang::En, t("en", lang));
            });
            ui.add_space(8.0);
            ui.separator();
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                ui.label(t("duration", lang));
                let mut dur = self.settings.off_duration_secs as f32;
                ui.add(egui::Slider::new(&mut dur, 1.0..=60.0).suffix("s"));
                self.settings.off_duration_secs = dur as u64;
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
                            ui.selectable_value(&mut self.settings.monitor_index, i, item);
                        }
                    });
            });
            ui.add_space(4.0);

            let prev_autostart = self.settings.autostart;
            ui.checkbox(&mut self.settings.autostart, t("autostart", lang));
            if self.settings.autostart != prev_autostart {
                let _ = autostart::sync(self.settings.autostart);
            }
            ui.add_space(4.0);

            ui.checkbox(&mut self.settings.run_on_start, t("run_on_start", lang));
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