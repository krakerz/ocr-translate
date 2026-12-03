use std::collections::HashSet;

use anyhow::Result;

use crate::config::{AppConfig, CaptureBackend, ProviderConfig, ProviderKind, ProviderMode};
use crate::ui;

/// Opens the Settings window (`ocr-translate configure`, tray "Settings..."):
/// an editable form over every `AppConfig` field, so a user never has to
/// hand-edit `config.yaml`/`config.conf` for day-to-day tweaks (providers,
/// languages, window sizes, ...). Like every other window-showing subcommand
/// in this project (`capture`, `watch-clipboard`, ...), this runs in its own
/// process rather than the long-running tray daemon — see the process-model
/// note in `daemon.rs::run` for why. `config_path` is the `--config` the
/// daemon/tray itself was started with, if any, so Save writes back to the
/// same file the user actually pointed at rather than always the default
/// per-user location.
pub fn run(cfg: &AppConfig, config_path: Option<&std::path::Path>) -> Result<()> {
    let app = SettingsApp::new(cfg, config_path.map(|p| p.to_path_buf()));

    let (width, height) = crate::capture::clamp_to_screen(860.0, 640.0);
    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([width, height])
            .with_min_inner_size([640.0, 480.0])
            .with_always_on_top()
            .with_icon(crate::icon::egui_icon(128))
            .with_title("ocr-translate: Settings"),
        ..Default::default()
    };
    eframe::run_native(
        "ocr-translate-settings",
        native_options,
        Box::new(|cc| {
            crate::ui::setup(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| anyhow::anyhow!("settings window failed: {e}"))?;
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SettingsTab {
    General,
    Providers,
    Ocr,
    Capture,
    Prompt,
    Windows,
    HistoryAndLive,
}

impl SettingsTab {
    const ALL: [(Self, &'static str); 7] = [
        (Self::General, "General"),
        (Self::Providers, "Providers"),
        (Self::Ocr, "OCR"),
        (Self::Capture, "Capture"),
        (Self::Prompt, "Prompt"),
        (Self::Windows, "Windows"),
        (Self::HistoryAndLive, "History & Live"),
    ];
}

/// A single provider entry as edited in the form. Kept as a `Vec` (not the
/// `HashMap` `AppConfig` itself uses) so entries have a stable on-screen
/// order and the provider's key/name is itself an editable text field (a
/// `HashMap`'s keys can't be edited in place) — rebuilt into a `HashMap` only
/// when saving.
struct ProviderRow {
    name: String,
    cfg: ProviderConfig,
}

/// A save/discard confirmation flash shown next to the Save button, same
/// pattern as `popup::PopupApp`'s "Copied!" flash.
enum SaveStatus {
    Saved(std::time::Instant),
    Error(String),
}

struct SettingsApp {
    config_path: Option<std::path::PathBuf>,
    active_tab: SettingsTab,
    revealed_api_keys: HashSet<usize>,

    // general
    target_lang: String,
    source_lang: String,
    log_level: String,

    // providers
    active_provider: String,
    fallback_providers: String,
    providers: Vec<ProviderRow>,

    // ocr
    ocr_languages: String,
    ocr_tessdata_dir: String,
    ocr_psm_enabled: bool,
    ocr_psm: i32,
    ocr_preprocess: bool,

    // capture
    capture_backend: CaptureBackend,
    capture_external_command: String,
    capture_external_timeout_secs: u64,

    // prompt
    prompt_system: String,
    prompt_template: String,

    // windows
    popup_width: f32,
    popup_height: f32,
    popup_always_on_top: bool,
    translate_width: f32,
    translate_height: f32,
    translate_font_size: f32,
    translate_always_on_top: bool,
    translate_auto_close_secs: u64,
    history_popup_width: f32,
    history_popup_height: f32,
    history_popup_font_size: f32,
    history_popup_always_on_top: bool,
    history_popup_auto_close_secs: u64,

    // history
    history_enabled: bool,
    history_max_entries: usize,
    history_tray_menu_entries: usize,

    // live translate / live region
    live_translate_show_source: bool,
    live_translate_poll_interval_ms: u64,
    region_translate_show_source: bool,
    region_translate_poll_interval_ms: u64,
    region_translate_capture_delay_secs: u64,

    status: Option<SaveStatus>,
}

impl SettingsApp {
    fn new(cfg: &AppConfig, config_path: Option<std::path::PathBuf>) -> Self {
        let mut providers: Vec<ProviderRow> = cfg
            .providers
            .iter()
            .map(|(name, p)| ProviderRow {
                name: name.clone(),
                cfg: p.clone(),
            })
            .collect();
        providers.sort_by(|a, b| a.name.cmp(&b.name));

        Self {
            config_path,
            active_tab: SettingsTab::General,
            revealed_api_keys: HashSet::new(),

            target_lang: cfg.general.target_lang.clone(),
            source_lang: cfg.general.source_lang.clone(),
            log_level: cfg.general.log_level.clone(),

            active_provider: cfg.active_provider.clone(),
            fallback_providers: cfg.fallback_providers.join(", "),
            providers,

            ocr_languages: cfg.ocr.languages.clone(),
            ocr_tessdata_dir: cfg.ocr.tessdata_dir.clone().unwrap_or_default(),
            ocr_psm_enabled: cfg.ocr.psm.is_some(),
            ocr_psm: cfg.ocr.psm.unwrap_or(6),
            ocr_preprocess: cfg.ocr.preprocess,

            capture_backend: cfg.capture.backend,
            capture_external_command: cfg.capture.external_command.clone(),
            capture_external_timeout_secs: cfg.capture.external_timeout_secs,

            prompt_system: cfg.prompt.system.clone(),
            prompt_template: cfg.prompt.template.clone(),

            popup_width: cfg.popup.width,
            popup_height: cfg.popup.height,
            popup_always_on_top: cfg.popup.always_on_top,
            translate_width: cfg.translate.width,
            translate_height: cfg.translate.height,
            translate_font_size: cfg.translate.font_size,
            translate_always_on_top: cfg.translate.always_on_top,
            translate_auto_close_secs: cfg.translate.auto_close_secs,
            history_popup_width: cfg.history_popup.width,
            history_popup_height: cfg.history_popup.height,
            history_popup_font_size: cfg.history_popup.font_size,
            history_popup_always_on_top: cfg.history_popup.always_on_top,
            history_popup_auto_close_secs: cfg.history_popup.auto_close_secs,

            history_enabled: cfg.history.enabled,
            history_max_entries: cfg.history.max_entries,
            history_tray_menu_entries: cfg.history.tray_menu_entries,

            live_translate_show_source: cfg.live_translate.show_source_by_default,
            live_translate_poll_interval_ms: cfg.live_translate.poll_interval_ms,
            region_translate_show_source: cfg.region_translate.show_source_by_default,
            region_translate_poll_interval_ms: cfg.region_translate.poll_interval_ms,
            region_translate_capture_delay_secs: cfg.region_translate.capture_delay_secs,

            status: None,
        }
    }

    /// Rebuilds a full `AppConfig` from the form fields and writes it to
    /// disk. Duplicate provider names collapse to whichever entry appears
    /// last in the list (matches `HashMap::insert`'s own overwrite
    /// semantics, so this isn't a new rule the user has to learn).
    fn save(&mut self) {
        let mut providers = std::collections::HashMap::new();
        for row in &self.providers {
            let key = row.name.trim();
            if key.is_empty() {
                continue;
            }
            providers.insert(key.to_string(), row.cfg.clone());
        }

        let cfg = AppConfig {
            general: crate::config::GeneralConfig {
                target_lang: self.target_lang.trim().to_string(),
                source_lang: self.source_lang.trim().to_string(),
                log_level: self.log_level.trim().to_string(),
            },
            ocr: crate::config::OcrConfig {
                languages: self.ocr_languages.trim().to_string(),
                tessdata_dir: non_empty(&self.ocr_tessdata_dir),
                psm: self.ocr_psm_enabled.then_some(self.ocr_psm),
                preprocess: self.ocr_preprocess,
            },
            capture: crate::config::CaptureConfig {
                backend: self.capture_backend,
                external_command: self.capture_external_command.clone(),
                external_timeout_secs: self.capture_external_timeout_secs,
            },
            popup: crate::config::CaptureWindowConfig {
                width: self.popup_width,
                height: self.popup_height,
                always_on_top: self.popup_always_on_top,
            },
            translate: crate::config::PopupConfig {
                width: self.translate_width,
                height: self.translate_height,
                font_size: self.translate_font_size,
                always_on_top: self.translate_always_on_top,
                auto_close_secs: self.translate_auto_close_secs,
            },
            history_popup: crate::config::PopupConfig {
                width: self.history_popup_width,
                height: self.history_popup_height,
                font_size: self.history_popup_font_size,
                always_on_top: self.history_popup_always_on_top,
                auto_close_secs: self.history_popup_auto_close_secs,
            },
            history: crate::config::HistoryConfig {
                enabled: self.history_enabled,
                max_entries: self.history_max_entries,
                tray_menu_entries: self.history_tray_menu_entries,
            },
            live_translate: crate::config::LiveTranslateConfig {
                show_source_by_default: self.live_translate_show_source,
                poll_interval_ms: self.live_translate_poll_interval_ms,
            },
            region_translate: crate::config::RegionTranslateConfig {
                show_source_by_default: self.region_translate_show_source,
                poll_interval_ms: self.region_translate_poll_interval_ms,
                capture_delay_secs: self.region_translate_capture_delay_secs,
            },
            prompt: crate::config::PromptConfig {
                system: self.prompt_system.clone(),
                template: self.prompt_template.clone(),
            },
            active_provider: self.active_provider.trim().to_string(),
            fallback_providers: self
                .fallback_providers
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect(),
            providers,
        };

        let result = crate::config::save_target_path(self.config_path.as_deref())
            .and_then(|path| crate::config::save(&cfg, &path).map(|_| path));
        self.status = Some(match result {
            Ok(_) => SaveStatus::Saved(std::time::Instant::now()),
            Err(e) => SaveStatus::Error(format!("{e:#}")),
        });
    }

    fn draw_sidebar(&mut self, ctx: &egui::Context) {
        let frame = egui::Frame::none()
            .fill(ui::BG_SIDEBAR)
            .inner_margin(egui::Margin::same(12.0));

        egui::SidePanel::left("settings_nav")
            .resizable(false)
            .exact_width(180.0)
            .frame(frame)
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new("ocr-translate")
                        .size(15.0)
                        .color(ui::TEXT_PRIMARY)
                        .strong(),
                );
                ui.label(
                    egui::RichText::new("Settings")
                        .size(12.0)
                        .color(ui::TEXT_MUTED),
                );
                ui.add_space(8.0);
                let (sep_rect, _) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), 1.0),
                    egui::Sense::hover(),
                );
                ui.painter().rect_filled(sep_rect, 0.0, ui::BORDER_SUBTLE);
                ui.add_space(10.0);

                for (tab, label) in SettingsTab::ALL {
                    let active = self.active_tab == tab;
                    if nav_button(ui, label, active).clicked() {
                        self.active_tab = tab;
                    }
                    ui.add_space(2.0);
                }
            });
    }

    fn draw_footer(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::bottom("settings_bottom")
            .frame(ui::footer_panel_frame())
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Changes apply on next capture / tray refresh")
                            .size(12.0)
                            .color(ui::TEXT_MUTED),
                    );
                    match &self.status {
                        Some(SaveStatus::Saved(t)) if t.elapsed().as_secs_f32() < 2.5 => {
                            ui::badge(ui, "Saved!", ui::SUCCESS, ui::SUCCESS_SOFT);
                        }
                        Some(SaveStatus::Error(e)) => {
                            ui.label(egui::RichText::new(e).size(12.0).color(ui::DANGER));
                        }
                        _ => {}
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui::primary_button(ui, "Save Changes").clicked() {
                            self.save();
                        }
                        if ui::secondary_button(ui, "Close").clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    });
                });
            });
    }

    fn draw_general_tab(&mut self, ui: &mut egui::Ui) {
        tab_header(
            ui,
            "General",
            "Default translation languages and diagnostic logging level.",
        );
        card_section(ui, "Languages & Logging", |ui| {
            settings_grid("general_grid").show(ui, |ui| {
                ui.label("Target language");
                stretchy_text_edit(ui, &mut self.target_lang);
                ui.end_row();

                ui.label("Source language");
                stretchy_text_edit(ui, &mut self.source_lang);
                ui.end_row();

                ui.label("Log level");
                egui::ComboBox::from_id_source("log_level")
                    .selected_text(&self.log_level)
                    .show_ui(ui, |ui| {
                        for lvl in ["trace", "debug", "info", "warn", "error"] {
                            ui.selectable_value(&mut self.log_level, lvl.to_string(), lvl);
                        }
                    });
                ui.end_row();
            });
        });
    }

    fn draw_providers_tab(&mut self, ui: &mut egui::Ui) {
        tab_header(
            ui,
            "Providers",
            "Configure translation backends, routing order, and credentials.",
        );

        let mut provider_names: Vec<String> = self
            .providers
            .iter()
            .map(|p| p.name.trim().to_string())
            .filter(|n| !n.is_empty())
            .collect();
        let active_trimmed = self.active_provider.trim().to_string();
        if !active_trimmed.is_empty() && !provider_names.contains(&active_trimmed) {
            provider_names.push(active_trimmed);
        }

        card_section(ui, "Provider Routing", |ui| {
            settings_grid("providers_top_grid").show(ui, |ui| {
                ui.label("Active provider");
                let selected = if self.active_provider.trim().is_empty() {
                    "(none)"
                } else {
                    self.active_provider.as_str()
                };
                egui::ComboBox::from_id_source("active_provider")
                    .selected_text(selected)
                    .show_ui(ui, |ui| {
                        for name in &provider_names {
                            ui.selectable_value(
                                &mut self.active_provider,
                                name.clone(),
                                name.as_str(),
                            );
                        }
                    });
                ui.end_row();

                ui.label("Fallback providers");
                stretchy_text_edit(ui, &mut self.fallback_providers);
                ui.end_row();
            });
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new(
                    "Comma-separated provider names, tried in order if the active one fails.",
                )
                .size(12.0)
                .color(ui::TEXT_MUTED),
            );
        });
        ui.add_space(10.0);

        let mut remove_index = None;
        for (i, row) in self.providers.iter_mut().enumerate() {
            let is_active =
                !row.name.trim().is_empty() && row.name.trim() == self.active_provider.trim();
            let is_revealed = self.revealed_api_keys.contains(&i);
            let mut toggle_reveal = false;

            ui.push_id(i, |ui| {
                ui::card_frame().show(ui, |ui| {
                    ui.set_min_width(ui.available_width());

                    // Header row stays outside `egui::Grid` so right-to-left
                    // button sizing doesn't confuse Grid's column tracking.
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui::ghost_danger_button(ui, "Remove").clicked() {
                                remove_index = Some(i);
                            }
                            if is_active {
                                ui::badge(ui, "Active", ui::SUCCESS, ui::SUCCESS_SOFT);
                            } else if ui::secondary_button(ui, "Set Active").clicked() {
                                let trimmed = row.name.trim();
                                if !trimmed.is_empty() {
                                    self.active_provider = trimmed.to_string();
                                }
                            }
                            ui.add(
                                egui::TextEdit::singleline(&mut row.name)
                                    .desired_width(f32::INFINITY),
                            );
                        });
                    });
                    ui.add_space(8.0);

                    settings_grid("provider_grid").show(ui, |ui| {
                        ui.label("Kind");
                        egui::ComboBox::from_id_source("kind")
                            .selected_text(provider_kind_label(row.cfg.kind))
                            .show_ui(ui, |ui| {
                                for kind in [
                                    ProviderKind::OpenAiCompatible,
                                    ProviderKind::GoogleTranslate,
                                    ProviderKind::BingTranslate,
                                    ProviderKind::DeepLTranslate,
                                ] {
                                    ui.selectable_value(
                                        &mut row.cfg.kind,
                                        kind,
                                        provider_kind_label(kind),
                                    );
                                }
                            });
                        ui.end_row();

                        match row.cfg.kind {
                            ProviderKind::OpenAiCompatible => {
                                optional_text_row(ui, "Base URL", &mut row.cfg.base_url);
                                optional_text_row(ui, "Model", &mut row.cfg.model);
                                if api_key_row(ui, &mut row.cfg.api_key, is_revealed) {
                                    toggle_reveal = true;
                                }
                                optional_text_row(ui, "API key env var", &mut row.cfg.api_key_env);
                                timeout_row(ui, &mut row.cfg.timeout_secs);
                            }
                            ProviderKind::GoogleTranslate | ProviderKind::DeepLTranslate => {
                                mode_row(ui, &mut row.cfg.mode);
                                match row.cfg.mode {
                                    ProviderMode::Private => {
                                        if api_key_row(ui, &mut row.cfg.api_key, is_revealed) {
                                            toggle_reveal = true;
                                        }
                                        optional_text_row(
                                            ui,
                                            "API key env var",
                                            &mut row.cfg.api_key_env,
                                        );
                                        optional_text_row(
                                            ui,
                                            "Base URL (optional)",
                                            &mut row.cfg.base_url,
                                        );
                                        timeout_row(ui, &mut row.cfg.timeout_secs);
                                    }
                                    ProviderMode::Public => {
                                        timeout_row(ui, &mut row.cfg.timeout_secs);
                                        free_endpoint_note_row(ui);
                                    }
                                }
                            }
                            ProviderKind::BingTranslate => {
                                mode_row(ui, &mut row.cfg.mode);
                                match row.cfg.mode {
                                    ProviderMode::Private => {
                                        if api_key_row(ui, &mut row.cfg.api_key, is_revealed) {
                                            toggle_reveal = true;
                                        }
                                        optional_text_row(
                                            ui,
                                            "API key env var",
                                            &mut row.cfg.api_key_env,
                                        );
                                        optional_text_row(
                                            ui,
                                            "Region (Azure)",
                                            &mut row.cfg.region,
                                        );
                                        optional_text_row(
                                            ui,
                                            "Base URL (optional)",
                                            &mut row.cfg.base_url,
                                        );
                                        timeout_row(ui, &mut row.cfg.timeout_secs);
                                    }
                                    ProviderMode::Public => {
                                        timeout_row(ui, &mut row.cfg.timeout_secs);
                                        free_endpoint_note_row(ui);
                                    }
                                }
                            }
                        }
                    });
                });
            });
            ui.add_space(8.0);

            if toggle_reveal {
                if is_revealed {
                    self.revealed_api_keys.remove(&i);
                } else {
                    self.revealed_api_keys.insert(i);
                }
            }
        }

        if let Some(i) = remove_index {
            self.providers.remove(i);
            self.revealed_api_keys = self
                .revealed_api_keys
                .iter()
                .filter_map(|&idx| match idx.cmp(&i) {
                    std::cmp::Ordering::Less => Some(idx),
                    std::cmp::Ordering::Equal => None,
                    std::cmp::Ordering::Greater => Some(idx - 1),
                })
                .collect();
        }

        if ui::secondary_button(ui, "+ Add provider").clicked() {
            self.providers.push(ProviderRow {
                name: format!("provider{}", self.providers.len() + 1),
                cfg: ProviderConfig::default(),
            });
        }
    }

    fn draw_ocr_tab(&mut self, ui: &mut egui::Ui) {
        tab_header(
            ui,
            "OCR",
            "Tesseract recognition languages, data directory, and preprocessing.",
        );
        card_section(ui, "Tesseract OCR", |ui| {
            settings_grid("ocr_grid").show(ui, |ui| {
                ui.label("Languages");
                stretchy_text_edit(ui, &mut self.ocr_languages);
                ui.end_row();

                ui.label("Tessdata directory");
                stretchy_text_edit(ui, &mut self.ocr_tessdata_dir);
                ui.end_row();

                ui.label("Page segmentation mode");
                ui.horizontal(|ui| {
                    ui::toggle_switch(ui, &mut self.ocr_psm_enabled);
                    ui.add_enabled(
                        self.ocr_psm_enabled,
                        egui::DragValue::new(&mut self.ocr_psm).range(0..=13),
                    );
                    ui.label(
                        egui::RichText::new("e.g. 6 = horizontal block, 5 = vertical text")
                            .size(12.0)
                            .color(ui::TEXT_MUTED),
                    );
                });
                ui.end_row();

                ui.label("Preprocess (grayscale + contrast)");
                ui::toggle_switch(ui, &mut self.ocr_preprocess);
                ui.end_row();
            });
        });
    }

    fn draw_capture_tab(&mut self, ui: &mut egui::Ui) {
        tab_header(
            ui,
            "Capture",
            "Select how screen regions are captured before OCR.",
        );
        card_section(ui, "Screen Capture", |ui| {
            settings_grid("capture_grid").show(ui, |ui| {
                ui.label("Backend");
                egui::ComboBox::from_id_source("capture_backend")
                    .selected_text(match self.capture_backend {
                        CaptureBackend::BuiltIn => "built_in",
                        CaptureBackend::External => "external",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut self.capture_backend,
                            CaptureBackend::BuiltIn,
                            "built_in",
                        );
                        ui.selectable_value(
                            &mut self.capture_backend,
                            CaptureBackend::External,
                            "external",
                        );
                    });
                ui.end_row();

                if self.capture_backend == CaptureBackend::External {
                    ui.label("External command");
                    stretchy_text_edit(ui, &mut self.capture_external_command);
                    ui.end_row();

                    ui.label("External timeout (s)");
                    ui.add(egui::DragValue::new(
                        &mut self.capture_external_timeout_secs,
                    ));
                    ui.end_row();
                } else {
                    ui.label("");
                    ui.label(
                        egui::RichText::new("Using built-in screen capture.")
                            .size(12.0)
                            .color(ui::TEXT_MUTED),
                    );
                    ui.end_row();
                }
            });
        });
    }

    fn draw_prompt_tab(&mut self, ui: &mut egui::Ui) {
        tab_header(
            ui,
            "Prompt",
            "Customize the system and user prompt sent to LLM providers.",
        );
        card_section(ui, "LLM Prompt", |ui| {
            ui.label("System prompt");
            let system_rows = auto_rows(&self.prompt_system);
            ui.add(
                egui::TextEdit::multiline(&mut self.prompt_system)
                    .desired_rows(system_rows)
                    .desired_width(f32::INFINITY),
            );
            ui.add_space(10.0);

            ui.label("User template");
            let template_rows = auto_rows(&self.prompt_template);
            ui.add(
                egui::TextEdit::multiline(&mut self.prompt_template)
                    .desired_rows(template_rows)
                    .desired_width(f32::INFINITY),
            );
            ui.add_space(4.0);
            ui.label(
                egui::RichText::new("Placeholders: {source_lang}, {target_lang}, {text}")
                    .size(12.0)
                    .color(ui::TEXT_MUTED),
            );
        });
    }

    fn draw_windows_tab(&mut self, ui: &mut egui::Ui) {
        tab_header(
            ui,
            "Windows",
            "Dimensions, typography, and auto-close behavior for popup windows.",
        );

        card_section(ui, "Crop Selector Window", |ui| {
            settings_grid("popup_grid").show(ui, |ui| {
                ui.label("Width");
                ui.add(egui::DragValue::new(&mut self.popup_width));
                ui.end_row();

                ui.label("Height");
                ui.add(egui::DragValue::new(&mut self.popup_height));
                ui.end_row();

                ui.label("Always on top");
                ui::toggle_switch(ui, &mut self.popup_always_on_top);
                ui.end_row();
            });
        });
        ui.add_space(10.0);

        card_section(ui, "Translation & Live Windows", |ui| {
            settings_grid("translate_grid").show(ui, |ui| {
                ui.label("Width");
                ui.add(egui::DragValue::new(&mut self.translate_width));
                ui.end_row();

                ui.label("Height");
                ui.add(egui::DragValue::new(&mut self.translate_height));
                ui.end_row();

                ui.label("Font size");
                ui.add(egui::DragValue::new(&mut self.translate_font_size));
                ui.end_row();

                ui.label("Always on top");
                ui::toggle_switch(ui, &mut self.translate_always_on_top);
                ui.end_row();

                ui.label("Auto-close after (seconds, 0 = never)");
                ui.add(egui::DragValue::new(&mut self.translate_auto_close_secs));
                ui.end_row();
            });
        });
        ui.add_space(10.0);

        card_section(ui, "History Popup Window", |ui| {
            settings_grid("history_popup_grid").show(ui, |ui| {
                ui.label("Width");
                ui.add(egui::DragValue::new(&mut self.history_popup_width));
                ui.end_row();

                ui.label("Height");
                ui.add(egui::DragValue::new(&mut self.history_popup_height));
                ui.end_row();

                ui.label("Font size");
                ui.add(egui::DragValue::new(&mut self.history_popup_font_size));
                ui.end_row();

                ui.label("Always on top");
                ui::toggle_switch(ui, &mut self.history_popup_always_on_top);
                ui.end_row();

                ui.label("Auto-close after (seconds, 0 = never)");
                ui.add(egui::DragValue::new(
                    &mut self.history_popup_auto_close_secs,
                ));
                ui.end_row();
            });
        });
    }

    fn draw_history_and_live_tab(&mut self, ui: &mut egui::Ui) {
        tab_header(
            ui,
            "History & Live",
            "Translation history retention and live clipboard/region polling.",
        );

        card_section(ui, "History", |ui| {
            settings_grid("history_grid").show(ui, |ui| {
                ui.label("Enabled");
                ui::toggle_switch(ui, &mut self.history_enabled);
                ui.end_row();

                ui.label("Max entries");
                ui.add(egui::DragValue::new(&mut self.history_max_entries));
                ui.end_row();

                ui.label("Tray menu entries");
                ui.add(egui::DragValue::new(&mut self.history_tray_menu_entries));
                ui.end_row();
            });
        });
        ui.add_space(10.0);

        card_section(ui, "Live Clipboard Translate", |ui| {
            settings_grid("live_translate_grid").show(ui, |ui| {
                ui.label("Show source by default");
                ui::toggle_switch(ui, &mut self.live_translate_show_source);
                ui.end_row();

                ui.label("Poll interval (ms)");
                ui.add(egui::DragValue::new(
                    &mut self.live_translate_poll_interval_ms,
                ));
                ui.end_row();
            });
        });
        ui.add_space(10.0);

        card_section(ui, "Live Region Translate", |ui| {
            settings_grid("region_translate_grid").show(ui, |ui| {
                ui.label("Show source by default");
                ui::toggle_switch(ui, &mut self.region_translate_show_source);
                ui.end_row();

                ui.label("Poll interval (ms)");
                ui.add(egui::DragValue::new(
                    &mut self.region_translate_poll_interval_ms,
                ));
                ui.end_row();

                ui.label("Capture delay (s)");
                ui.add(egui::DragValue::new(
                    &mut self.region_translate_capture_delay_secs,
                ));
                ui.end_row();
            });
        });
    }
}

fn nav_button(ui: &mut egui::Ui, label: &str, active: bool) -> egui::Response {
    let desired_size = egui::vec2(ui.available_width(), 32.0);
    let (rect, response) = ui.allocate_exact_size(desired_size, egui::Sense::click());

    if ui.is_rect_visible(rect) {
        let bg = if active {
            ui::ACCENT_SOFT
        } else if response.hovered() {
            ui::BG_HOVER
        } else {
            egui::Color32::TRANSPARENT
        };
        ui.painter()
            .rect_filled(rect, egui::Rounding::same(6.0), bg);

        if active {
            let bar = egui::Rect::from_min_size(
                egui::pos2(rect.left(), rect.top() + 5.0),
                egui::vec2(3.0, rect.height() - 10.0),
            );
            ui.painter()
                .rect_filled(bar, egui::Rounding::same(1.5), ui::ACCENT);
        }

        let text_color = if active || response.hovered() {
            ui::TEXT_PRIMARY
        } else {
            ui::TEXT_SECONDARY
        };
        let mut text = egui::RichText::new(label).size(13.5).color(text_color);
        if active {
            text = text.strong();
        }
        let text_rect = rect.shrink2(egui::vec2(12.0, 0.0));
        ui.allocate_ui_at_rect(text_rect, |ui| {
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.add(egui::Label::new(text).selectable(false));
            });
        });
    }

    response
}

fn tab_header(ui: &mut egui::Ui, title: &str, description: &str) {
    ui.label(
        egui::RichText::new(title)
            .size(18.0)
            .color(ui::TEXT_PRIMARY)
            .strong(),
    );
    ui.label(
        egui::RichText::new(description)
            .size(13.0)
            .color(ui::TEXT_SECONDARY),
    );
    ui.add_space(12.0);
}

fn card_section(ui: &mut egui::Ui, title: &str, add_contents: impl FnOnce(&mut egui::Ui)) {
    ui::card_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui::section_label(ui, title);
        ui.add_space(8.0);
        add_contents(ui);
    });
}

fn settings_grid(id_source: &str) -> egui::Grid {
    egui::Grid::new(id_source)
        .num_columns(2)
        .spacing([16.0, 10.0])
}

fn optional_text_row(ui: &mut egui::Ui, label: &str, value: &mut Option<String>) {
    ui.label(label);
    let mut text = value.clone().unwrap_or_default();
    if stretchy_text_edit(ui, &mut text).changed() {
        *value = non_empty(&text);
    }
    ui.end_row();
}

/// Renders the API key field with a Show/Hide toggle button. Returns `true`
/// when the toggle button was clicked.
fn api_key_row(ui: &mut egui::Ui, value: &mut Option<String>, revealed: bool) -> bool {
    let mut toggled = false;
    ui.label("API key");
    ui.horizontal(|ui| {
        // Reserve a concrete width for the Show/Hide button up front so the
        // field stays in left-to-right layout and doesn't trip `egui::Grid`'s
        // right-to-left column-width bug.
        const TOGGLE_BTN_WIDTH: f32 = 58.0;
        let field_width =
            (ui.available_width() - TOGGLE_BTN_WIDTH - ui.spacing().item_spacing.x).max(40.0);
        let mut api_key = value.clone().unwrap_or_default();
        if ui
            .add_sized(
                [field_width, ui.spacing().interact_size.y],
                egui::TextEdit::singleline(&mut api_key).password(!revealed),
            )
            .changed()
        {
            *value = non_empty(&api_key);
        }
        let toggle_label = if revealed { "Hide" } else { "Show" };
        if ui::secondary_button(ui, toggle_label).clicked() {
            toggled = true;
        }
    });
    ui.end_row();
    toggled
}

fn mode_row(ui: &mut egui::Ui, mode: &mut ProviderMode) {
    ui.label("Mode");
    egui::ComboBox::from_id_source("mode")
        .selected_text(match mode {
            ProviderMode::Public => "public",
            ProviderMode::Private => "private",
        })
        .show_ui(ui, |ui| {
            ui.selectable_value(mode, ProviderMode::Public, "public");
            ui.selectable_value(mode, ProviderMode::Private, "private");
        });
    ui.end_row();
}

fn timeout_row(ui: &mut egui::Ui, timeout_secs: &mut u64) {
    ui.label("Timeout (s)");
    ui.add(egui::DragValue::new(timeout_secs));
    ui.end_row();
}

fn free_endpoint_note_row(ui: &mut egui::Ui) {
    ui.label("");
    ui.label(
        egui::RichText::new("Free endpoint — no API key required")
            .size(12.0)
            .color(ui::TEXT_MUTED),
    );
    ui.end_row();
}

/// A single-line text edit that fills whatever width is available to it
/// (`ui.text_edit_singleline` uses egui's fixed default width instead, which
/// left a growing gap on the right as the window was resized wider — every
/// field in this form should track the window's actual width).
fn stretchy_text_edit(ui: &mut egui::Ui, text: &mut String) -> egui::Response {
    ui.add(egui::TextEdit::singleline(text).desired_width(f32::INFINITY))
}

/// Rows to give a multiline prompt box so it grows with its own content
/// instead of a fixed 3 rows clipping a longer prompt (or wasting space on a
/// short one) — counts actual newlines in the text, not wrapped display
/// lines (egui has no cheap way to query those before layout), clamped to a
/// sane range so one huge prompt can't blow up the whole window.
fn auto_rows(text: &str) -> usize {
    (text.lines().count() + 1).clamp(3, 12)
}

fn non_empty(s: &str) -> Option<String> {
    let trimmed = s.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

impl eframe::App for SettingsApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S)) {
            self.save();
        }

        self.draw_sidebar(ctx);
        self.draw_footer(ctx);

        egui::CentralPanel::default()
            .frame(ui::central_panel_frame())
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        match self.active_tab {
                            SettingsTab::General => self.draw_general_tab(ui),
                            SettingsTab::Providers => self.draw_providers_tab(ui),
                            SettingsTab::Ocr => self.draw_ocr_tab(ui),
                            SettingsTab::Capture => self.draw_capture_tab(ui),
                            SettingsTab::Prompt => self.draw_prompt_tab(ui),
                            SettingsTab::Windows => self.draw_windows_tab(ui),
                            SettingsTab::HistoryAndLive => self.draw_history_and_live_tab(ui),
                        }
                        ui.add_space(16.0);
                    });
            });
    }
}

fn provider_kind_label(kind: ProviderKind) -> &'static str {
    match kind {
        ProviderKind::OpenAiCompatible => "openai_compatible",
        ProviderKind::GoogleTranslate => "google_translate",
        ProviderKind::BingTranslate => "bing_translate",
        ProviderKind::DeepLTranslate => "deepl_translate",
    }
}
