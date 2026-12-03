use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::Result;

use crate::config::PopupConfig;
use crate::ui;

const COPIED_FLASH_SECS: f32 = 1.5;

/// The user's answer to a [`show_conflict`] prompt.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ConflictChoice {
    /// Do nothing — closing the window any other way (Escape, the X
    /// button) counts as this too.
    Cancel,
    /// Terminate the other session (see `session_lock::terminate_process`)
    /// and proceed with whatever the caller was trying to do.
    StopAndContinue,
}

/// A small blocking dialog for the mutual-exclusion rules between Live
/// Region Translate, Live Clipboard Translate, and one-shot `capture` (see
/// `session_lock.rs`) — blocks the calling process until the user answers,
/// same as every other popup in this module. `can_force_stop` controls
/// whether the "Stop it and continue" button shows at all — the caller
/// only knows the other session's PID (needed to actually stop it) via a
/// racy, best-effort read (`SessionLock::holder_pid`), so a prompt with no
/// usable PID just offers Cancel.
pub fn show_conflict(title: &str, message: &str, can_force_stop: bool) -> Result<ConflictChoice> {
    let choice = Rc::new(RefCell::new(ConflictChoice::Cancel));
    let app = ConflictApp {
        title: title.to_string(),
        message: message.to_string(),
        can_force_stop,
        choice: choice.clone(),
    };
    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([480.0, 230.0])
            .with_always_on_top()
            .with_icon(crate::icon::egui_icon(128))
            .with_title(title),
        ..Default::default()
    };
    eframe::run_native(
        "ocr-translate-conflict",
        native_options,
        Box::new(|cc| {
            ui::setup(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| anyhow::anyhow!("conflict prompt window failed: {e}"))?;
    let result = *choice.borrow();
    Ok(result)
}

pub fn show_result(
    original: &str,
    translated: &str,
    provider: &str,
    cfg: &PopupConfig,
) -> Result<()> {
    let app = PopupApp {
        original: original.to_string(),
        translated: translated.to_string(),
        provider: provider.to_string(),
        font_size: cfg.font_size,
        auto_close_secs: cfg.auto_close_secs,
        opened_at: Instant::now(),
        copied: None,
    };

    let (width, height) = crate::capture::clamp_to_screen(cfg.width, cfg.height);
    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([width, height])
            .with_always_on_top()
            .with_icon(crate::icon::egui_icon(128))
            .with_title("Translation"),
        ..Default::default()
    };

    eframe::run_native(
        "ocr-translate-popup",
        native_options,
        Box::new(|cc| {
            ui::setup(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| anyhow::anyhow!("popup window failed: {e}"))?;
    Ok(())
}

pub fn show_capture(cropped: image::DynamicImage, cfg: &crate::config::AppConfig) -> Result<()> {
    let stage = Arc::new(Mutex::new(CaptureStage::Recognizing));
    let worker_stage = Arc::clone(&stage);
    let worker_cfg = cfg.clone();

    std::thread::spawn(move || {
        tracing::info!("running OCR...");
        let text = match crate::ocr::recognize(&cropped, &worker_cfg.ocr) {
            Ok(text) if text.trim().is_empty() => {
                let msg = "no text detected in the selected region";
                tracing::error!("{msg}");
                *worker_stage.lock().expect("capture stage lock poisoned") = CaptureStage::Error {
                    original: None,
                    message: msg.to_string(),
                };
                return;
            }
            Ok(text) => text,
            Err(e) => {
                tracing::error!("{e:#}");
                *worker_stage.lock().expect("capture stage lock poisoned") = CaptureStage::Error {
                    original: None,
                    message: format!("{e:#}"),
                };
                return;
            }
        };

        tracing::info!("OCR text: {text}");
        *worker_stage.lock().expect("capture stage lock poisoned") = CaptureStage::Translating {
            original: text.clone(),
            active_provider: worker_cfg.active_provider.clone(),
        };

        tracing::info!(
            "translating (active provider: '{}')...",
            worker_cfg.active_provider
        );
        match crate::translate::translate_with_fallback(
            &worker_cfg,
            crate::translate::TranslateRequest {
                text: &text,
                source_lang: &worker_cfg.general.source_lang,
                target_lang: &worker_cfg.general.target_lang,
            },
        ) {
            Ok((provider_used, translated)) => {
                tracing::info!("translated via '{provider_used}'");
                if worker_cfg.history.enabled {
                    let entry = crate::history::HistoryEntry {
                        timestamp: chrono::Local::now().to_rfc3339(),
                        provider: provider_used.clone(),
                        source_lang: worker_cfg.general.source_lang.clone(),
                        target_lang: worker_cfg.general.target_lang.clone(),
                        original: text.clone(),
                        translated: translated.clone(),
                    };
                    if let Err(e) = crate::history::append(&entry, worker_cfg.history.max_entries) {
                        tracing::warn!("failed to record history: {e:#}");
                    }
                }
                *worker_stage.lock().expect("capture stage lock poisoned") = CaptureStage::Done {
                    original: text,
                    translated,
                    provider: provider_used,
                    finished_at: Instant::now(),
                };
            }
            Err(e) => {
                tracing::error!("{e:#}");
                *worker_stage.lock().expect("capture stage lock poisoned") = CaptureStage::Error {
                    original: Some(text),
                    message: format!("{e:#}"),
                };
            }
        }
    });

    let app = CapturePopupApp {
        stage,
        font_size: cfg.translate.font_size,
        auto_close_secs: cfg.translate.auto_close_secs,
        copied: None,
    };

    let (width, height) =
        crate::capture::clamp_to_screen(cfg.translate.width, cfg.translate.height);
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([width, height])
        .with_icon(crate::icon::egui_icon(128))
        .with_title("Translation");
    if cfg.translate.always_on_top {
        viewport = viewport.with_always_on_top();
    }
    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "ocr-translate-popup",
        native_options,
        Box::new(|cc| {
            ui::setup(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| anyhow::anyhow!("popup window failed: {e}"))?;
    Ok(())
}

pub fn show_error(message: &str) -> Result<()> {
    let app = ErrorApp {
        message: message.to_string(),
        copied_flash: None,
    };
    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([480.0, 240.0])
            .with_always_on_top()
            .with_icon(crate::icon::egui_icon(128))
            .with_title("ocr-translate: error"),
        ..Default::default()
    };
    eframe::run_native(
        "ocr-translate-error",
        native_options,
        Box::new(|cc| {
            ui::setup(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| anyhow::anyhow!("error window failed: {e}"))?;
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CopiedTarget {
    Translation,
    Original,
    Error,
}

fn is_copied_recently(copied: &mut Option<(CopiedTarget, Instant)>, target: CopiedTarget) -> bool {
    let Some((active_target, at)) = *copied else {
        return false;
    };
    if at.elapsed().as_secs_f32() >= COPIED_FLASH_SECS {
        *copied = None;
        return false;
    }
    active_target == target
}

fn has_active_copy_flash(copied: &Option<(CopiedTarget, Instant)>) -> bool {
    copied
        .as_ref()
        .is_some_and(|(_, at)| at.elapsed().as_secs_f32() < COPIED_FLASH_SECS)
}

fn paint_countdown_bar(
    ctx: &egui::Context,
    header_rect: egui::Rect,
    layer_id: egui::LayerId,
    elapsed_secs: f32,
    auto_close_secs: u64,
) {
    let frac = (1.0 - elapsed_secs / auto_close_secs as f32).clamp(0.0, 1.0);
    let bar_rect = egui::Rect::from_min_max(
        egui::pos2(header_rect.left(), header_rect.bottom() - 2.0),
        egui::pos2(
            header_rect.left() + header_rect.width() * frac,
            header_rect.bottom(),
        ),
    );
    ctx.layer_painter(layer_id)
        .rect_filled(bar_rect, 0.0, ui::ACCENT);
}

fn render_original_pane(ui: &mut egui::Ui, original: &str, font_size: f32) {
    ui::section_label(ui, "ORIGINAL");
    ui.add_space(4.0);
    let orig_max_h = (ui.available_height() * 0.30).max(60.0);
    let orig_size = (font_size * 0.9).max(12.0);
    ui::inset_frame().show(ui, |ui| {
        egui::ScrollArea::vertical()
            .id_source("original")
            .max_height(orig_max_h)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(original)
                            .size(orig_size)
                            .color(ui::TEXT_SECONDARY),
                    )
                    .wrap(),
                );
            });
    });
}

fn render_reading_panes(ui: &mut egui::Ui, original: &str, translated: &str, font_size: f32) {
    render_original_pane(ui, original, font_size);
    ui.add_space(12.0);
    ui::section_label(ui, "TRANSLATED");
    ui.add_space(4.0);
    ui::accent_card_frame().show(ui, |ui| {
        egui::ScrollArea::vertical()
            .id_source("translated")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(translated)
                            .size(font_size)
                            .color(ui::TEXT_PRIMARY),
                    )
                    .wrap(),
                );
            });
    });
}

#[derive(Clone)]
enum CaptureStage {
    Recognizing,
    Translating {
        original: String,
        active_provider: String,
    },
    Done {
        original: String,
        translated: String,
        provider: String,
        finished_at: Instant,
    },
    Error {
        original: Option<String>,
        message: String,
    },
}

struct CapturePopupApp {
    stage: Arc<Mutex<CaptureStage>>,
    font_size: f32,
    auto_close_secs: u64,
    copied: Option<(CopiedTarget, Instant)>,
}

impl eframe::App for CapturePopupApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }

        let stage = self
            .stage
            .lock()
            .expect("capture stage lock poisoned")
            .clone();

        if let CaptureStage::Done { finished_at, .. } = &stage {
            if self.auto_close_secs > 0
                && finished_at.elapsed().as_secs_f32() >= self.auto_close_secs as f32
            {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
        }

        let header_resp = egui::TopBottomPanel::top("capture_header")
            .frame(ui::header_panel_frame())
            .show_separator_line(false)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Translation")
                            .size(16.0)
                            .strong()
                            .color(ui::TEXT_PRIMARY),
                    );
                    match &stage {
                        CaptureStage::Recognizing => {
                            ui::status_dot_pill(ui, "Recognizing text...", ui::CYAN);
                        }
                        CaptureStage::Translating {
                            active_provider, ..
                        } => {
                            ui::status_dot_pill(
                                ui,
                                &format!("Translating via {active_provider}..."),
                                ui::WARNING,
                            );
                        }
                        CaptureStage::Done { provider, .. } => {
                            ui::badge(
                                ui,
                                &format!("via {provider}"),
                                ui::ACCENT_HOVER,
                                ui::ACCENT_SOFT,
                            );
                        }
                        CaptureStage::Error { .. } => {
                            ui::status_dot_pill(ui, "Error", ui::DANGER);
                        }
                    }

                    if let CaptureStage::Done { finished_at, .. } = &stage {
                        if self.auto_close_secs > 0 {
                            let elapsed_secs = finished_at.elapsed().as_secs_f32();
                            let remaining =
                                (self.auto_close_secs as f32 - elapsed_secs).ceil().max(0.0) as u64;
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        egui::RichText::new(format!("{remaining}s"))
                                            .size(12.0)
                                            .color(ui::TEXT_MUTED),
                                    );
                                },
                            );
                        }
                    }
                });
            });

        if let CaptureStage::Done { finished_at, .. } = &stage {
            if self.auto_close_secs > 0 {
                paint_countdown_bar(
                    ctx,
                    header_resp.response.rect,
                    header_resp.response.layer_id,
                    finished_at.elapsed().as_secs_f32(),
                    self.auto_close_secs,
                );
            }
        }

        egui::TopBottomPanel::bottom("capture_footer")
            .frame(ui::footer_panel_frame())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    match &stage {
                        CaptureStage::Done {
                            original,
                            translated,
                            ..
                        } => {
                            let copied_translation =
                                is_copied_recently(&mut self.copied, CopiedTarget::Translation);
                            if ui::copy_button(ui, copied_translation, "Copy translation").clicked()
                            {
                                ctx.copy_text(translated.clone());
                                self.copied = Some((CopiedTarget::Translation, Instant::now()));
                            }

                            let copied_original =
                                is_copied_recently(&mut self.copied, CopiedTarget::Original);
                            let orig_resp = if copied_original {
                                ui::copy_button(ui, true, "Copy original")
                            } else {
                                ui::secondary_button(ui, "Copy original")
                            };
                            if orig_resp.clicked() {
                                ctx.copy_text(original.clone());
                                self.copied = Some((CopiedTarget::Original, Instant::now()));
                            }
                        }
                        CaptureStage::Error { message, .. } => {
                            let copied_error =
                                is_copied_recently(&mut self.copied, CopiedTarget::Error);
                            if ui::copy_button(ui, copied_error, "Copy error").clicked() {
                                ctx.copy_text(message.clone());
                                self.copied = Some((CopiedTarget::Error, Instant::now()));
                            }
                        }
                        CaptureStage::Recognizing | CaptureStage::Translating { .. } => {}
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
            .show(ctx, |ui| match &stage {
                CaptureStage::Recognizing => {
                    ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
                        ui.add_space((ui.available_height() * 0.35).max(16.0));
                        ui::card_frame().show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label(
                                    egui::RichText::new("Recognizing text...")
                                        .color(ui::TEXT_SECONDARY),
                                );
                            });
                        });
                    });
                }
                CaptureStage::Translating {
                    original,
                    active_provider,
                } => {
                    render_original_pane(ui, original, self.font_size);
                    ui.add_space(12.0);
                    ui::section_label(ui, "TRANSLATED");
                    ui.add_space(4.0);
                    ui::accent_card_frame().show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(
                                egui::RichText::new(format!(
                                    "Translating via {active_provider}..."
                                ))
                                .color(ui::TEXT_SECONDARY),
                            );
                        });
                    });
                }
                CaptureStage::Done {
                    original,
                    translated,
                    ..
                } => {
                    render_reading_panes(ui, original, translated, self.font_size);
                }
                CaptureStage::Error { original, message } => {
                    if let Some(orig) = original {
                        render_original_pane(ui, orig, self.font_size);
                        ui.add_space(12.0);
                    }
                    egui::ScrollArea::vertical()
                        .id_source("capture_error_message")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui::error_banner(ui, message);
                        });
                }
            });

        let needs_fast_repaint = matches!(
            stage,
            CaptureStage::Recognizing | CaptureStage::Translating { .. }
        ) || (matches!(stage, CaptureStage::Done { .. })
            && self.auto_close_secs > 0)
            || has_active_copy_flash(&self.copied);
        if needs_fast_repaint {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }
}

struct PopupApp {
    original: String,
    translated: String,
    provider: String,
    font_size: f32,
    auto_close_secs: u64,
    opened_at: Instant,
    copied: Option<(CopiedTarget, Instant)>,
}

impl eframe::App for PopupApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let elapsed_secs = self.opened_at.elapsed().as_secs_f32();
        if self.auto_close_secs > 0 && elapsed_secs >= self.auto_close_secs as f32 {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }

        let header_resp = egui::TopBottomPanel::top("popup_header")
            .frame(ui::header_panel_frame())
            .show_separator_line(false)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Translation")
                            .size(16.0)
                            .strong()
                            .color(ui::TEXT_PRIMARY),
                    );
                    ui::badge(
                        ui,
                        &format!("via {}", self.provider),
                        ui::ACCENT_HOVER,
                        ui::ACCENT_SOFT,
                    );

                    if self.auto_close_secs > 0 {
                        let remaining =
                            (self.auto_close_secs as f32 - elapsed_secs).ceil().max(0.0) as u64;
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                egui::RichText::new(format!("{remaining}s"))
                                    .size(12.0)
                                    .color(ui::TEXT_MUTED),
                            );
                        });
                    }
                });
            });

        if self.auto_close_secs > 0 {
            paint_countdown_bar(
                ctx,
                header_resp.response.rect,
                header_resp.response.layer_id,
                elapsed_secs,
                self.auto_close_secs,
            );
        }

        egui::TopBottomPanel::bottom("popup_footer")
            .frame(ui::footer_panel_frame())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let copied_translation =
                        is_copied_recently(&mut self.copied, CopiedTarget::Translation);
                    if ui::copy_button(ui, copied_translation, "Copy translation").clicked() {
                        ctx.copy_text(self.translated.clone());
                        self.copied = Some((CopiedTarget::Translation, Instant::now()));
                    }

                    let copied_original =
                        is_copied_recently(&mut self.copied, CopiedTarget::Original);
                    let orig_resp = if copied_original {
                        ui::copy_button(ui, true, "Copy original")
                    } else {
                        ui::secondary_button(ui, "Copy original")
                    };
                    if orig_resp.clicked() {
                        ctx.copy_text(self.original.clone());
                        self.copied = Some((CopiedTarget::Original, Instant::now()));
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
                render_reading_panes(ui, &self.original, &self.translated, self.font_size);
            });

        let repaint_ms = if self.auto_close_secs > 0 { 100 } else { 200 };
        ctx.request_repaint_after(Duration::from_millis(repaint_ms));
    }
}

struct ErrorApp {
    message: String,
    copied_flash: Option<Instant>,
}

impl eframe::App for ErrorApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }

        let copied_recently = match self.copied_flash {
            Some(at) if at.elapsed().as_secs_f32() < COPIED_FLASH_SECS => true,
            Some(_) => {
                self.copied_flash = None;
                false
            }
            None => false,
        };

        egui::TopBottomPanel::top("error_header")
            .frame(ui::header_panel_frame())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    paint_alert_icon(ui, ui::DANGER);
                    ui.label(
                        egui::RichText::new("ocr-translate failed")
                            .size(16.0)
                            .strong()
                            .color(ui::DANGER),
                    );
                });
            });

        egui::TopBottomPanel::bottom("error_footer")
            .frame(ui::footer_panel_frame())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui::copy_button(ui, copied_recently, "Copy error").clicked() {
                        ctx.copy_text(self.message.clone());
                        self.copied_flash = Some(Instant::now());
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui::secondary_button(ui, "Close").clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    });
                });
            });

        egui::CentralPanel::default()
            .frame(ui::central_panel_frame())
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .id_source("error_message")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui::error_banner(ui, &self.message);
                    });
            });

        if copied_recently {
            ctx.request_repaint_after(Duration::from_millis(200));
        }
    }
}

struct ConflictApp {
    title: String,
    message: String,
    can_force_stop: bool,
    choice: Rc<RefCell<ConflictChoice>>,
}

impl eframe::App for ConflictApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }

        egui::TopBottomPanel::top("conflict_header")
            .frame(ui::header_panel_frame())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    paint_alert_icon(ui, ui::WARNING);
                    ui.label(
                        egui::RichText::new(&self.title)
                            .size(16.0)
                            .strong()
                            .color(ui::TEXT_PRIMARY),
                    );
                });
            });

        egui::TopBottomPanel::bottom("conflict_footer")
            .frame(ui::footer_panel_frame())
            .show(ctx, |ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if self.can_force_stop
                        && ui::danger_button(ui, "Stop it and continue").clicked()
                    {
                        *self.choice.borrow_mut() = ConflictChoice::StopAndContinue;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    if ui::secondary_button(ui, "Cancel").clicked() {
                        *self.choice.borrow_mut() = ConflictChoice::Cancel;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
            });

        egui::CentralPanel::default()
            .frame(ui::central_panel_frame())
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .id_source("conflict_message")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(&self.message).color(ui::TEXT_SECONDARY),
                            )
                            .wrap(),
                        );
                    });
            });
    }
}

fn paint_alert_icon(ui: &mut egui::Ui, color: egui::Color32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::hover());
    let bg = egui::Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 36);
    ui.painter()
        .circle(rect.center(), 9.0, bg, egui::Stroke::new(1.5_f32, color));
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        "!",
        egui::FontId::proportional(13.0),
        color,
    );
}
