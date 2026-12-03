use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::Result;

use crate::config::AppConfig;
use crate::translate::{self, TranslateRequest};
use crate::ui;

const COPIED_FLASH_SECS: f32 = 1.5;

#[derive(Clone)]
enum Status {
    WaitingForClipboard,
    Translating,
    Done { provider: String },
    Error(String),
}

#[derive(Default)]
struct LiveState {
    source: String,
    translated: String,
    status: Option<Status>,
}

/// Watches the clipboard for text changes and shows a live-updating
/// translation popup: copy something, see it translated within
/// `poll_interval_ms`; copy something else, it updates in place. Deliberately
/// never touches `history` — this is meant for quick, disposable lookups,
/// not a record of what you've translated.
///
/// Runs as its own process (spawned by the daemon, like `capture` and
/// `show-history`) for the same reason those do: this opens an eframe/winit
/// window, which can't safely share a process with the tray's GTK main loop.
pub fn run(cfg: &AppConfig) -> Result<()> {
    // Live Region Translate holds an active screen-capture session that
    // this never touches (it only reads clipboard text) — but the reverse
    // still matters: if Live Region Translate is active, don't also start
    // this. See session_lock.rs.
    let mut region_lock = crate::session_lock::SessionLock::open("region")?;
    let Some(_) = crate::session_lock::resolve_conflict(
        &mut region_lock,
        "Live Clipboard Translate",
        "Live Region Translate",
    )?
    else {
        tracing::info!("cancelled: Live Region Translate is active");
        return Ok(());
    };

    // Held for this whole session (until the window closes) — lets
    // `capture` coexist freely (the one allowed combination) while still
    // preventing a second Live Clipboard Translate instance from starting.
    let mut clipboard_lock = crate::session_lock::SessionLock::open("clipboard")?;
    let Some(_clipboard_guard) = crate::session_lock::resolve_conflict(
        &mut clipboard_lock,
        "another Live Clipboard Translate session",
        "Live Clipboard Translate",
    )?
    else {
        tracing::info!("cancelled: Live Clipboard Translate is already running");
        return Ok(());
    };

    let state = Arc::new(Mutex::new(LiveState::default()));
    spawn_watcher(cfg.clone(), state.clone());

    let app = LiveTranslateApp {
        state,
        show_source: cfg.live_translate.show_source_by_default,
        font_size: cfg.translate.font_size,
        copied_flash: None,
    };

    let (width, height) =
        crate::capture::clamp_to_screen(cfg.translate.width, cfg.translate.height);
    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([width, height])
            .with_always_on_top()
            .with_icon(crate::icon::egui_icon(128))
            .with_title("Live Clipboard Translate"),
        ..Default::default()
    };

    eframe::run_native(
        "ocr-translate-live",
        native_options,
        Box::new(|cc| {
            ui::setup(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| anyhow::anyhow!("live translate window failed: {e}"))?;
    Ok(())
}

fn spawn_watcher(cfg: AppConfig, state: Arc<Mutex<LiveState>>) {
    std::thread::spawn(move || {
        let mut clipboard = match arboard::Clipboard::new() {
            Ok(c) => c,
            Err(e) => {
                state.lock().unwrap().status =
                    Some(Status::Error(format!("failed to open the clipboard: {e}")));
                return;
            }
        };

        let poll_interval = Duration::from_millis(cfg.live_translate.poll_interval_ms.max(50));
        let mut last_seen: Option<String> = None;

        loop {
            if let Ok(text) = clipboard.get_text() {
                let trimmed = text.trim();
                if !trimmed.is_empty() && last_seen.as_deref() != Some(text.as_str()) {
                    last_seen = Some(text.clone());
                    {
                        let mut s = state.lock().unwrap();
                        s.source = text.clone();
                        s.status = Some(Status::Translating);
                    }
                    translate_and_store(&cfg, &text, &state);
                }
            }
            std::thread::sleep(poll_interval);
        }
    });
}

fn translate_and_store(cfg: &AppConfig, text: &str, state: &Arc<Mutex<LiveState>>) {
    let result = translate::translate_with_fallback(
        cfg,
        TranslateRequest {
            text,
            source_lang: &cfg.general.source_lang,
            target_lang: &cfg.general.target_lang,
        },
    );
    let mut s = state.lock().unwrap();
    match result {
        Ok((provider, translated)) => {
            s.translated = translated;
            s.status = Some(Status::Done { provider });
        }
        Err(e) => {
            s.status = Some(Status::Error(format!("{e:#}")));
        }
    }
}

struct LiveTranslateApp {
    state: Arc<Mutex<LiveState>>,
    show_source: bool,
    font_size: f32,
    copied_flash: Option<Instant>,
}

impl eframe::App for LiveTranslateApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }

        let (source, translated, status) = {
            let s = self.state.lock().unwrap();
            let status = s.status.clone().unwrap_or(Status::WaitingForClipboard);
            (s.source.clone(), s.translated.clone(), status)
        };

        let copied_recently = match self.copied_flash {
            Some(at) if at.elapsed().as_secs_f32() < COPIED_FLASH_SECS => true,
            Some(_) => {
                self.copied_flash = None;
                false
            }
            None => false,
        };

        egui::TopBottomPanel::top("live_header")
            .frame(ui::header_panel_frame())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Live Clipboard")
                            .size(16.0)
                            .strong()
                            .color(ui::TEXT_PRIMARY),
                    );
                    let (pill_text, pill_color) = match &status {
                        Status::WaitingForClipboard => {
                            ("Waiting for clipboard".to_string(), ui::TEXT_MUTED)
                        }
                        Status::Translating => ("Translating...".to_string(), ui::WARNING),
                        Status::Done { provider } => {
                            (format!("Up to date · {provider}"), ui::SUCCESS)
                        }
                        Status::Error(_) => ("Error".to_string(), ui::DANGER),
                    };
                    ui::status_dot_pill(ui, &pill_text, pill_color);

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui::labeled_toggle(ui, &mut self.show_source, "Show source");
                    });
                });
            });

        egui::TopBottomPanel::bottom("live_footer")
            .frame(ui::footer_panel_frame())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let copy_resp = ui
                        .add_enabled_ui(!translated.is_empty(), |ui| {
                            ui::copy_button(ui, copied_recently, "Copy translation")
                        })
                        .inner;
                    if copy_resp.clicked() {
                        ctx.copy_text(translated.clone());
                        self.copied_flash = Some(Instant::now());
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui::secondary_button(ui, "Close").clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        ui.label(egui::RichText::new("Esc").size(11.5).color(ui::TEXT_MUTED));
                    });
                });
            });

        egui::CentralPanel::default()
            .frame(ui::central_panel_frame())
            .show(ctx, |ui| {
                if let Status::Error(ref err) = status {
                    ui::error_banner(ui, err);
                    ui.add_space(12.0);
                }

                if source.is_empty() && translated.is_empty() && !matches!(status, Status::Error(_))
                {
                    ui.centered_and_justified(|ui| {
                        ui::card_frame().show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(
                                    "Copy any text to your clipboard — translations appear here automatically.",
                                )
                                .color(ui::TEXT_SECONDARY),
                            );
                        });
                    });
                    return;
                }

                if self.show_source {
                    ui::section_label(ui, "SOURCE");
                    ui.add_space(4.0);
                    let src_max_h = (ui.available_height() * 0.30).max(60.0);
                    let src_size = (self.font_size * 0.9).max(12.0);
                    ui::inset_frame().show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_source("live_source")
                            .max_height(src_max_h)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(&source)
                                            .size(src_size)
                                            .color(ui::TEXT_SECONDARY),
                                    )
                                    .wrap(),
                                );
                            });
                    });
                    ui.add_space(12.0);
                }

                ui::section_label(ui, "TRANSLATED");
                ui.add_space(4.0);
                ui::accent_card_frame().show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .id_source("live_translated")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.add(
                                egui::Label::new(
                                    egui::RichText::new(&translated)
                                        .size(self.font_size)
                                        .color(ui::TEXT_PRIMARY),
                                )
                                .wrap(),
                            );
                        });
                });
            });

        ctx.request_repaint_after(Duration::from_millis(200));
    }
}
