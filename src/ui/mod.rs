//! Drawing code for the desktop UI. State handling stays in `main.rs`; these modules only
//! lay out and paint, then call the existing `Nigtube` actions (play, search, download …).
pub mod full;
pub mod home;
pub mod lists;
pub mod overlays;
pub mod shell;

use crate::buttons;
use crate::icons::{self, Icon};
use crate::theme::{color, radius, space, text, Type};
use crate::Nigtube;
use eframe::egui::{self, Align, Color32, Layout, Rect, Vec2};

/// Inner margins for the fixed window regions.
pub(crate) mod margins {
    use eframe::egui::Margin;
    pub const DEFAULT: Margin = Margin::same(24);
    pub const PLAYER: Margin = Margin::symmetric(14, 8);
    pub const TOOLBAR: Margin = Margin::symmetric(10, 8);
    pub const SIDEBAR: Margin = Margin { left: 16, right: 16, top: 12, bottom: 8 };
    pub const NOW: Margin = Margin { left: 20, right: 24, top: 12, bottom: 8 };
}

impl Nigtube {
    /// A fixed-position, clipped region of the window.
    pub(crate) fn region(ctx: &egui::Context, id: &str, rect: Rect, margin: egui::Margin, content: impl FnOnce(&mut egui::Ui)) {
        egui::Area::new(egui::Id::new(id))
            .fixed_pos(rect.min)
            .order(egui::Order::Middle)
            .constrain(false)
            .sense(egui::Sense::hover())
            .show(ctx, |ui| {
                ui.set_min_size(rect.size());
                ui.set_max_size(rect.size());
                ui.set_clip_rect(rect);
                egui::Frame::NONE.inner_margin(margin).show(ui, |ui| {
                    ui.set_width(rect.width() - margin.sum().x);
                    ui.set_height(rect.height() - margin.sum().y);
                    content(ui);
                });
            });
    }

    pub(crate) fn main_panel(&mut self, ctx: &egui::Context, rect: Rect) {
        Self::region(ctx, "main", rect, margins::DEFAULT, |ui| {
            ui.spacing_mut().item_spacing.y = space::S;
            if !self.error.is_empty() {
                let message = self.error.clone();
                if banner(ui, &message, true) { self.error.clear(); }
            }
            if !self.snapshot.error.is_empty() {
                let message = self.snapshot.error.clone();
                banner(ui, &message, false);
            }
            let page = self.page.clone();
            crate::main_scroll(ui, rect, &page, |ui| {
                egui::Frame::NONE.inner_margin(egui::Margin { left: 8, right: 16, top: 0, bottom: 32 }).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    match page.as_str() {
                        "downloads" => self.downloads(ui),
                        "lyrics" => self.lyrics_view(ui),
                        "home" => self.home_page(ui),
                        "search" => self.search_page(ui),
                        "library" => self.playlists_page(ui),
                        _ => self.collection_page(ui),
                    }
                });
            });
        });
    }
}

/// Page title with an optional caption underneath.
pub(crate) fn page_header(ui: &mut egui::Ui, title: &str, caption: Option<&str>, busy: bool) {
    ui.horizontal(|ui| {
        ui.label(text(title, Type::Display));
        if busy {
            ui.add_space(space::S);
            ui.add(egui::Spinner::new().size(16.).color(color::TEXT_3));
        }
    });
    if let Some(caption) = caption {
        ui.add_space(space::XXS);
        ui.label(text(caption, Type::Label));
    }
    ui.add_space(space::XL);
}

/// Inline error/notice banner. Returns true when dismissed.
pub(crate) fn banner(ui: &mut egui::Ui, message: &str, dismissible: bool) -> bool {
    let mut dismissed = false;
    egui::Frame::NONE
        .fill(Color32::from_rgba_unmultiplied(255, 110, 110, 22))
        .stroke(egui::Stroke::new(1_f32, Color32::from_rgba_unmultiplied(255, 130, 130, 50)))
        .corner_radius(radius::L)
        .inner_margin(egui::Margin::symmetric(14, 8))
        .outer_margin(egui::Margin { left: 8, right: 16, top: 0, bottom: 8 })
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(18.), egui::Sense::hover());
                ui.painter().circle_stroke(r.center(), 8., egui::Stroke::new(1.6_f32, color::DANGER));
                ui.painter().line_segment([r.center() + Vec2::new(0., -4.), r.center() + Vec2::new(0., 1.5)], egui::Stroke::new(1.6_f32, color::DANGER));
                ui.painter().circle_filled(r.center() + Vec2::new(0., 4.5), 1., color::DANGER);
                let width = ui.available_width() - if dismissible { 90. } else { 0. };
                ui.add_sized([width.max(80.), 22.], egui::Label::new(text(message, Type::Label).color(color::TEXT)).truncate().halign(Align::Min));
                if dismissible {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if buttons::link(ui, "Dismiss").clicked() { dismissed = true; }
                    });
                }
            });
        });
    dismissed
}

/// Number of grid columns and card width for a given content width.
pub(crate) fn grid(width: f32) -> (usize, f32) {
    let gutter = space::GUTTER;
    let columns = ((width + gutter) / (crate::theme::size::CARD_MIN + gutter)).floor().clamp(2., 8.) as usize;
    let card = (width - gutter * (columns - 1) as f32) / columns as f32;
    (columns, card)
}

/// Small leading icon in a circle; used by empty states and dialogs.
pub(crate) fn badge_icon(ui: &mut egui::Ui, icon: Icon, diameter: f32) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(diameter), egui::Sense::hover());
    ui.painter().circle_filled(r.center(), diameter * 0.5, color::SURFACE_STRONG);
    ui.painter().circle_stroke(r.center(), diameter * 0.5 - 0.5, egui::Stroke::new(1_f32, color::STROKE));
    icons::paint(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(diameter * 0.4)), icon, color::TEXT_2);
}

#[allow(dead_code)]
pub(crate) fn divider(ui: &mut egui::Ui) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.), egui::Sense::hover());
    ui.painter().hline(r.x_range(), r.center().y, egui::Stroke::new(1_f32, color::STROKE));
}

#[cfg(test)]
mod tests {
    #[test]
    fn grid_fills_width_with_comfortable_cards() {
        for width in [700., 834., 1292.] {
            let (columns, card) = super::grid(width);
            let used = card * columns as f32 + super::space::GUTTER * (columns - 1) as f32;
            assert!((used - width).abs() < 0.5);
            assert!(card >= crate::theme::size::CARD_MIN && card < 2. * crate::theme::size::CARD_MIN);
        }
    }
}
