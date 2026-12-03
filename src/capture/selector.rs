use std::sync::{Arc, Mutex};

use anyhow::Result;
use image::DynamicImage;

use crate::config::CaptureWindowConfig;

/// Shows the captured screenshot in a borderless window and lets the user
/// scroll to zoom, right-drag to pan, and left-drag a rectangle to crop.
/// Returns `None` if the user cancels (Esc).
///
/// Rationale: neither X11 nor Wayland offer one portable API for a live
/// click-through region overlay on the real desktop, so instead we grab the
/// whole screen first and let the user crop the still image in-app — this
/// works identically on every compositor. Zoom makes it practical to select
/// small text precisely, which a 1:1 view can't on a high-resolution monitor.
/// A previously-selected region, drawn as a static labeled outline while
/// picking a new one (or in [`show_regions`]'s read-only preview) — the
/// name is drawn *inside* the box (not floating above it), so a labeled box
/// stays visually self-contained even near the edge of the image.
type SelectionResult = Arc<Mutex<Option<((u32, u32), (u32, u32))>>>;

#[derive(Clone)]
pub struct ExistingRegion {
    pub rect: (u32, u32, u32, u32),
    pub name: String,
}

pub fn select_crop(
    image: &DynamicImage,
    cfg: &CaptureWindowConfig,
) -> Result<Option<DynamicImage>> {
    let Some((x0, y0, w, h)) = select_region_rect(image, cfg, &[])? else {
        return Ok(None);
    };
    Ok(Some(image.crop_imm(x0, y0, w, h)))
}

/// Same interactive zoom/pan/select UI as [`select_crop`], but returns the
/// chosen rectangle (in `image`'s pixel space) instead of the cropped image
/// itself — used by the live-region-translate feature, which needs to keep
/// re-cropping the same rectangle out of subsequent ScreenCast frames rather
/// than a single still image. `existing` regions (already-watched, when
/// adding another one to a running Live Region Translate session) are drawn
/// as static labeled outlines so the user can see where those are while
/// picking a new one — purely visual, doesn't block selecting an
/// overlapping area.
pub fn select_region_rect(
    image: &DynamicImage,
    cfg: &CaptureWindowConfig,
    existing: &[ExistingRegion],
) -> Result<Option<(u32, u32, u32, u32)>> {
    let rgba = image.to_rgba8();
    let (width, height) = (rgba.width(), rgba.height());
    let color_image =
        egui::ColorImage::from_rgba_unmultiplied([width as usize, height as usize], rgba.as_raw());

    let result: SelectionResult = Arc::new(Mutex::new(None));
    let base_scale = fit_scale(width, height, cfg.width, cfg.height);
    let app = SelectorApp {
        color_image: Some(color_image),
        texture: None,
        image_size: (width, height),
        base_scale,
        zoom: 1.0,
        pan: egui::Vec2::ZERO,
        drag_start: None,
        drag_current: None,
        existing: existing.to_vec(),
        interactive: true,
        result: result.clone(),
    };

    let (init_w, init_h) =
        crate::capture::clamp_to_screen(width as f32 * base_scale, height as f32 * base_scale);
    let mut viewport = egui::ViewportBuilder::default()
        .with_decorations(false)
        .with_inner_size([init_w, init_h])
        .with_icon(crate::icon::egui_icon(128))
        .with_title("ocr-translate: scroll to zoom, drag to select");
    if cfg.always_on_top {
        viewport = viewport.with_always_on_top();
    }
    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "ocr-translate-selector",
        native_options,
        Box::new(|cc| {
            crate::ui::setup(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| anyhow::anyhow!("crop selector window failed: {e}"))?;

    let Some(((x0, y0), (x1, y1))) = result.lock().unwrap().take() else {
        return Ok(None);
    };
    if x1 <= x0 || y1 <= y0 {
        return Ok(None);
    }
    Ok(Some((x0, y0, x1 - x0, y1 - y0)))
}

/// Read-only preview of every currently-watched region, labeled, against a
/// live frame — used by Live Region Translate's "Show Regions" button/CLI
/// command (`region-show`) so the user can see what's being watched without
/// risking accidentally adding or changing anything. Same zoom/pan window
/// as [`select_region_rect`] with drag-select disabled (`interactive:
/// false`); closes on Esc or any click.
pub fn show_regions(
    image: &DynamicImage,
    cfg: &CaptureWindowConfig,
    regions: &[ExistingRegion],
) -> Result<()> {
    let rgba = image.to_rgba8();
    let (width, height) = (rgba.width(), rgba.height());
    let color_image =
        egui::ColorImage::from_rgba_unmultiplied([width as usize, height as usize], rgba.as_raw());

    let result: SelectionResult = Arc::new(Mutex::new(None));
    let base_scale = fit_scale(width, height, cfg.width, cfg.height);
    let app = SelectorApp {
        color_image: Some(color_image),
        texture: None,
        image_size: (width, height),
        base_scale,
        zoom: 1.0,
        pan: egui::Vec2::ZERO,
        drag_start: None,
        drag_current: None,
        existing: regions.to_vec(),
        interactive: false,
        result,
    };

    let (init_w, init_h) =
        crate::capture::clamp_to_screen(width as f32 * base_scale, height as f32 * base_scale);
    let mut viewport = egui::ViewportBuilder::default()
        .with_decorations(false)
        .with_inner_size([init_w, init_h])
        .with_icon(crate::icon::egui_icon(128))
        .with_title("ocr-translate: current regions (scroll: zoom · click/Esc: close)");
    if cfg.always_on_top {
        viewport = viewport.with_always_on_top();
    }
    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "ocr-translate-show-regions",
        native_options,
        Box::new(|cc| {
            crate::ui::setup(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| anyhow::anyhow!("show-regions window failed: {e}"))?;
    Ok(())
}

/// Large screenshots (multi-monitor, 4K) shouldn't force an oversized native
/// window; scale the *initial* display down to fit within `max_w`x`max_h`
/// (`popup.width`/`height`), while zoom/pan let the user get back to 1:1 (or
/// closer) for precise selection.
fn fit_scale(width: u32, height: u32, max_w: f32, max_h: f32) -> f32 {
    let (w, h) = (width as f32, height as f32);
    (max_w / w).min(max_h / h).min(1.0)
}

struct SelectorApp {
    color_image: Option<egui::ColorImage>,
    texture: Option<egui::TextureHandle>,
    image_size: (u32, u32),
    /// Scale that fits the whole image in the initial window size.
    base_scale: f32,
    /// User-adjustable multiplier on top of `base_scale`, via scroll.
    zoom: f32,
    /// Screen-space offset of the image's top-left corner from the panel's
    /// top-left corner, via right-drag.
    pan: egui::Vec2,
    drag_start: Option<egui::Pos2>,
    drag_current: Option<egui::Pos2>,
    /// Already-selected regions (image pixel space) to draw as static
    /// labeled outlines, e.g. when adding another region to a running Live
    /// Region Translate session, or in the read-only [`show_regions`]
    /// preview — purely visual, never interactive themselves.
    existing: Vec<ExistingRegion>,
    /// `false` for the read-only [`show_regions`] preview — disables drag
    /// selection entirely (zoom/pan still work), since that window has
    /// nothing to select, only regions to look at.
    interactive: bool,
    result: SelectionResult,
}

impl SelectorApp {
    fn effective_scale(&self) -> f32 {
        self.base_scale * self.zoom
    }

    fn screen_to_image(&self, panel_origin: egui::Pos2, p: egui::Pos2) -> egui::Pos2 {
        let image_origin = panel_origin + self.pan;
        ((p - image_origin) / self.effective_scale()).to_pos2()
    }
}

impl eframe::App for SelectorApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.texture.is_none() {
            if let Some(img) = self.color_image.take() {
                self.texture =
                    Some(ctx.load_texture("screenshot", img, egui::TextureOptions::LINEAR));
            }
        }

        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            *self.result.lock().unwrap() = None;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(egui::Color32::from_gray(20)))
            .show(ctx, |ui| {
                let Some(texture) = &self.texture else { return };
                let panel_rect = ui.available_rect_before_wrap();
                let response = ui.allocate_rect(panel_rect, egui::Sense::click_and_drag());

                // Scroll to zoom, keeping the point under the cursor fixed.
                if response.hovered() {
                    let scroll_y = ctx.input(|i| i.smooth_scroll_delta.y);
                    if scroll_y.abs() > f32::EPSILON {
                        if let Some(pointer) = ctx.input(|i| i.pointer.hover_pos()) {
                            let old_scale = self.effective_scale();
                            let image_pt_under_cursor =
                                (pointer - (panel_rect.min + self.pan)) / old_scale;
                            self.zoom = (self.zoom * (1.0 + scroll_y * 0.001)).clamp(0.1, 12.0);
                            let new_scale = self.effective_scale();
                            self.pan = pointer - panel_rect.min - image_pt_under_cursor * new_scale;
                        }
                    }
                }

                let pointer = ctx.input(|i| i.pointer.clone());

                // Right-drag pans.
                if pointer.secondary_down() {
                    self.pan += pointer.delta();
                }

                if !self.interactive {
                    // Read-only preview (`show_regions`): nothing to
                    // select, any click just closes the window.
                    if pointer.primary_clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        return;
                    }
                } else if pointer.primary_pressed() {
                    // Left-drag selects the crop rectangle.
                    self.drag_start = pointer.interact_pos();
                    self.drag_current = self.drag_start;
                } else if pointer.primary_down() {
                    if let Some(pos) = pointer.interact_pos() {
                        self.drag_current = Some(pos);
                    }
                } else if pointer.primary_released() {
                    if let (Some(start), Some(current)) = (self.drag_start, self.drag_current) {
                        let selection = egui::Rect::from_two_pos(start, current);
                        if selection.width() > 3.0 && selection.height() > 3.0 {
                            let (w, h) = self.image_size;
                            let p0 = self.screen_to_image(panel_rect.min, selection.min);
                            let p1 = self.screen_to_image(panel_rect.min, selection.max);
                            let x0 = p0.x.clamp(0.0, w as f32) as u32;
                            let y0 = p0.y.clamp(0.0, h as f32) as u32;
                            let x1 = p1.x.clamp(0.0, w as f32) as u32;
                            let y1 = p1.y.clamp(0.0, h as f32) as u32;
                            *self.result.lock().unwrap() = Some(((x0, y0), (x1, y1)));
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            return;
                        }
                    }
                    self.drag_start = None;
                    self.drag_current = None;
                }

                let scale = self.effective_scale();
                let image_origin = panel_rect.min + self.pan;
                let image_rect = egui::Rect::from_min_size(
                    image_origin,
                    egui::vec2(
                        self.image_size.0 as f32 * scale,
                        self.image_size.1 as f32 * scale,
                    ),
                );
                ui.painter().image(
                    texture.id(),
                    image_rect,
                    egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );

                for region in &self.existing {
                    let (x, y, w, h) = region.rect;
                    let min = image_origin + egui::vec2(x as f32, y as f32) * scale;
                    let size = egui::vec2(w as f32, h as f32) * scale;
                    let rect = egui::Rect::from_min_size(min, size);
                    ui.painter().rect(
                        rect,
                        0.0,
                        crate::ui::CYAN_SOFT,
                        egui::Stroke::new(2.0_f32, crate::ui::CYAN),
                    );
                    // Name drawn *inside* the box (top-left corner, clipped
                    // to the box), not floating above it — stays readable
                    // even for a region near the top edge of the image.
                    let label_galley = ui.painter().layout_no_wrap(
                        region.name.clone(),
                        egui::FontId::proportional(12.5),
                        crate::ui::CYAN,
                    );
                    let pad = egui::vec2(6.0, 2.0);
                    let pill_rect = egui::Rect::from_min_size(
                        rect.min + egui::vec2(4.0, 4.0),
                        label_galley.size() + pad * 2.0,
                    );
                    let clipped_painter = ui.painter().with_clip_rect(rect);
                    clipped_painter.rect_filled(
                        pill_rect,
                        egui::Rounding::same(4.0),
                        egui::Color32::from_rgba_unmultiplied(15, 17, 23, 215),
                    );
                    clipped_painter.galley(pill_rect.min + pad, label_galley, crate::ui::CYAN);
                }

                if self.interactive && self.drag_start.is_none() {
                    if let Some(pos) = pointer.hover_pos() {
                        if panel_rect.contains(pos) {
                            let guide_stroke = egui::Stroke::new(
                                1.0_f32,
                                egui::Color32::from_rgba_unmultiplied(255, 255, 255, 55),
                            );
                            ui.painter().line_segment(
                                [
                                    egui::pos2(pos.x, panel_rect.min.y),
                                    egui::pos2(pos.x, panel_rect.max.y),
                                ],
                                guide_stroke,
                            );
                            ui.painter().line_segment(
                                [
                                    egui::pos2(panel_rect.min.x, pos.y),
                                    egui::pos2(panel_rect.max.x, pos.y),
                                ],
                                guide_stroke,
                            );
                        }
                    }
                }

                if self.interactive {
                    if let (Some(start), Some(current)) = (self.drag_start, self.drag_current) {
                        let selection = egui::Rect::from_two_pos(start, current).intersect(panel_rect);
                        let dim = egui::Color32::from_rgba_unmultiplied(10, 12, 18, 145);
                        if selection.min.y > panel_rect.min.y {
                            ui.painter().rect_filled(
                                egui::Rect::from_min_max(
                                    panel_rect.min,
                                    egui::pos2(panel_rect.max.x, selection.min.y),
                                ),
                                0.0,
                                dim,
                            );
                        }
                        if selection.max.y < panel_rect.max.y {
                            ui.painter().rect_filled(
                                egui::Rect::from_min_max(
                                    egui::pos2(panel_rect.min.x, selection.max.y),
                                    panel_rect.max,
                                ),
                                0.0,
                                dim,
                            );
                        }
                        if selection.min.x > panel_rect.min.x {
                            ui.painter().rect_filled(
                                egui::Rect::from_min_max(
                                    egui::pos2(panel_rect.min.x, selection.min.y),
                                    egui::pos2(selection.min.x, selection.max.y),
                                ),
                                0.0,
                                dim,
                            );
                        }
                        if selection.max.x < panel_rect.max.x {
                            ui.painter().rect_filled(
                                egui::Rect::from_min_max(
                                    egui::pos2(selection.max.x, selection.min.y),
                                    egui::pos2(panel_rect.max.x, selection.max.y),
                                ),
                                0.0,
                                dim,
                            );
                        }

                        ui.painter().rect_stroke(
                            selection,
                            0.0,
                            egui::Stroke::new(2.0_f32, crate::ui::ACCENT_HOVER),
                        );

                        let arm = 10.0_f32
                            .min(selection.width() * 0.5)
                            .min(selection.height() * 0.5);
                        if arm > 0.0 {
                            let corner_stroke = egui::Stroke::new(2.5_f32, egui::Color32::WHITE);
                            let min = selection.min;
                            let max = selection.max;
                            for (a, b, c) in [
                                (
                                    egui::pos2(min.x, min.y + arm),
                                    min,
                                    egui::pos2(min.x + arm, min.y),
                                ),
                                (
                                    egui::pos2(max.x - arm, min.y),
                                    egui::pos2(max.x, min.y),
                                    egui::pos2(max.x, min.y + arm),
                                ),
                                (
                                    egui::pos2(min.x, max.y - arm),
                                    egui::pos2(min.x, max.y),
                                    egui::pos2(min.x + arm, max.y),
                                ),
                                (
                                    egui::pos2(max.x - arm, max.y),
                                    max,
                                    egui::pos2(max.x, max.y - arm),
                                ),
                            ] {
                                ui.painter().line_segment([a, b], corner_stroke);
                                ui.painter().line_segment([b, c], corner_stroke);
                            }
                        }

                        let (img_w, img_h) = self.image_size;
                        let p0 = self.screen_to_image(panel_rect.min, selection.min);
                        let p1 = self.screen_to_image(panel_rect.min, selection.max);
                        let px_w = (p1.x.clamp(0.0, img_w as f32) - p0.x.clamp(0.0, img_w as f32))
                            .round() as u32;
                        let px_h = (p1.y.clamp(0.0, img_h as f32) - p0.y.clamp(0.0, img_h as f32))
                            .round() as u32;
                        let dim_text = format!("{px_w} × {px_h} px");
                        let dim_galley = ui.painter().layout_no_wrap(
                            dim_text,
                            egui::FontId::monospace(12.0),
                            egui::Color32::WHITE,
                        );
                        let pill_pad = egui::vec2(8.0, 4.0);
                        let pill_size = dim_galley.size() + pill_pad * 2.0;
                        let below_y = selection.max.y + 6.0;
                        let pill_y = if below_y + pill_size.y <= panel_rect.max.y - 4.0 {
                            below_y
                        } else {
                            (selection.min.y - 6.0 - pill_size.y).max(panel_rect.min.y + 4.0)
                        };
                        let max_x = (panel_rect.max.x - pill_size.x - 4.0).max(panel_rect.min.x + 4.0);
                        let pill_x = (selection.center().x - pill_size.x * 0.5)
                            .clamp(panel_rect.min.x + 4.0, max_x);
                        let pill_rect =
                            egui::Rect::from_min_size(egui::pos2(pill_x, pill_y), pill_size);
                        ui.painter().rect(
                            pill_rect,
                            egui::Rounding::same(6.0),
                            egui::Color32::from_rgba_unmultiplied(15, 17, 23, 225),
                            egui::Stroke::new(1.0_f32, crate::ui::BORDER_SUBTLE),
                        );
                        ui.painter().galley(
                            pill_rect.min + pill_pad,
                            dim_galley,
                            egui::Color32::WHITE,
                        );
                    }
                }

                let pct = (self.zoom * 100.0).round() as u32;
                let hint = if self.interactive {
                    format!(
                        "Zoom {pct}%  ·  Scroll: zoom  ·  Right-drag: pan  ·  Left-drag: select  ·  Esc: cancel"
                    )
                } else {
                    format!(
                        "Zoom {pct}%  ·  Scroll: zoom  ·  Right-drag: pan  ·  Click / Esc: close"
                    )
                };
                let hud_galley = ui.painter().layout_no_wrap(
                    hint,
                    egui::FontId::proportional(13.0),
                    crate::ui::TEXT_PRIMARY,
                );
                let hud_pad = egui::vec2(12.0, 6.0);
                let hud_size = hud_galley.size() + hud_pad * 2.0;
                let hud_x = (panel_rect.center().x - hud_size.x * 0.5).max(panel_rect.min.x + 8.0);
                let hud_rect = egui::Rect::from_min_size(
                    egui::pos2(hud_x, panel_rect.min.y + 12.0),
                    hud_size,
                );
                ui.painter().rect(
                    hud_rect,
                    egui::Rounding::same(8.0),
                    egui::Color32::from_rgba_unmultiplied(15, 17, 23, 220),
                    egui::Stroke::new(1.0_f32, crate::ui::BORDER_SUBTLE),
                );
                ui.painter().galley(
                    hud_rect.min + hud_pad,
                    hud_galley,
                    crate::ui::TEXT_PRIMARY,
                );
            });
    }
}
