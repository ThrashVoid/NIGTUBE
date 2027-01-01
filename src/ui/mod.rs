//! Drawing code for the desktop UI. State handling stays in `main.rs`; these modules only
//! lay out and paint, then call the existing `SkewPlay` actions (play, search, download …).
#[cfg(feature = "desktop")]
pub mod spotify;
#[cfg(feature = "desktop")]
pub mod files;
#[cfg(feature = "desktop")]
pub mod find;
#[cfg(feature = "desktop")]
pub mod foryou;
#[cfg(feature = "desktop")]
pub mod stats;
#[cfg(feature = "desktop")]
pub mod releases;
#[cfg(feature = "desktop")]
pub mod visual;
#[cfg(feature = "desktop")]
pub mod transfer;
#[cfg(feature = "desktop")]
pub mod smart;
#[cfg(feature = "desktop")]
pub mod songedit;
#[cfg(feature = "desktop")]
pub mod headphones;
#[cfg(feature = "desktop")]
pub mod lights;
#[cfg(feature = "desktop")]
pub mod anywhere;
#[cfg(feature = "desktop")]
pub mod practice;
#[cfg(feature = "desktop")]
pub mod resting;
#[cfg(feature = "desktop")]
pub mod together;
#[cfg(feature = "desktop")]
pub mod tapsync;
pub mod float_lyrics;
pub mod full;
pub mod home;
pub mod keys;
#[cfg(feature = "desktop")]
pub mod cards;
pub mod kinetic;
mod solid;
mod words_wall;
pub mod library;
pub mod look;
pub mod lists;
pub mod mini;
pub mod overlays;
#[cfg(feature = "desktop")]
pub mod remote;
#[cfg(feature = "desktop")]
pub mod services;
#[cfg(feature = "desktop")]
pub mod places;
pub mod rows;
pub(crate) mod equalizer;
pub mod settings;
pub mod shell;
pub mod thread_lyrics;
pub mod wall;

use crate::buttons::Tip;
use crate::buttons;
use crate::icons::{self, Icon};
use crate::theme::{color, radius, size, space, text, Type};
use crate::SkewPlay;
use eframe::egui::{self, Align, Color32, Layout, Rect, Vec2};

/// Inner margins for the fixed window regions.
pub(crate) mod margins {
    use eframe::egui::Margin;
    pub const NOW: Margin = Margin { left: 20, right: 20, top: 12, bottom: 16 };
}

impl SkewPlay {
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

    /// Problems, on top of the page they concern. They go when dismissed or solved.
    fn problems(&mut self, ui: &mut egui::Ui) {
        if !self.error.is_empty() {
            let message = self.error.clone();
            if banner(ui, &message, true) { self.error.clear(); }
        }
        if !self.snapshot.error.is_empty() {
            let message = self.snapshot.error.clone();
            if banner(ui, &message, true) {
                self.snapshot.error.clear();
                #[cfg(feature = "desktop")] crate::native::clear_error();
            }
        }
        // A sound-device problem comes back every second until it is fixed, so dismissing
        // it hides that message rather than clearing it.
        if !self.snapshot.audio.error.is_empty() && self.snapshot.audio.error != self.hidden_audio_error {
            let message = self.snapshot.audio.error.clone();
            if banner(ui, &message, true) { self.hidden_audio_error = message; }
        }
    }

    /// The page. It fills the window and scrolls under what floats over it.
    pub(crate) fn main_panel(&mut self, ctx: &egui::Context, shell: &shell::Shell) {
        // A page that opens comes up into its place.
        let key = (self.nav.view.page.clone(), self.nav.view.id, self.look);
        let id = egui::Id::new("page-shown");
        let time = ctx.input(|i| i.time);
        let since = match ctx.data(|d| d.get_temp::<((String, u64, look::Look), f64)>(id)) {
            Some((old, at)) if old == key => at,
            old => { let at = if old.is_some() { time } else { time - 9. }; ctx.data_mut(|d| d.insert_temp(id, (key, at))); at }
        };
        let long = ctx.style().animation_time as f64 * 3.2;
        let t = if long <= 0. { 1. } else { ((time - since) / long).clamp(0., 1.) as f32 };
        if t < 1. { ctx.request_repaint(); }
        let shown = 1. - (1. - t).powi(3);
        let page = shell.page;
        if self.has_wall() {
            Self::region(ctx, "main", page, egui::Margin::ZERO, |ui| {
                ui.set_opacity(shown);
                self.wall(ui, page);
            });
            let trouble = !self.error.is_empty() || !self.snapshot.error.is_empty() || (!self.snapshot.audio.error.is_empty() && self.snapshot.audio.error != self.hidden_audio_error);
            if trouble {
                let at = Rect::from_min_size(egui::Pos2::new(page.center().x - 300., shell.head.bottom() + space::M), Vec2::new(600., 130.));
                egui::Area::new(egui::Id::new("wall-problems")).order(egui::Order::Foreground).fixed_pos(at.min).show(ctx, |ui| {
                    ui.set_width(at.width());
                    egui::Frame::NONE.fill(crate::theme::raised()).corner_radius(radius::L).show(ui, |ui| self.problems(ui));
                });
            }
            return;
        }
        Self::region(ctx, "main", page.translate(Vec2::new(0., 14. * (1. - shown))), egui::Margin::ZERO, |ui| {
            ui.set_opacity(shown);
            ui.spacing_mut().item_spacing.y = space::S;
            let name = self.nav.view.page.clone();
            let side = shell.side as i8;
            let top = (shell.head.bottom() - page.top() + if page.height() < 640. { 18. } else { 30. }) as i8;
            // Where a page starts and the dock begins, for what stays in place while the page scrolls.
            ctx.data_mut(|d| { d.insert_temp(egui::Id::new("page-top"), page.top() + top as f32); d.insert_temp(egui::Id::new("page-low"), shell.dock.top() - 12.); });
            // Each history entry keeps its own scroll position.
            crate::main_scroll(ui, page, &format!("{name}-{}{}", self.nav.view.id, if name == "settings" { settings::at(ctx).to_string() } else { String::new() }), |ui| {
                egui::Frame::NONE.inner_margin(egui::Margin { left: side, right: side, top, bottom: 126 }).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let from = ui.cursor().top();
                    self.problems(ui);
                    // What stays in place stands under them too.
                    let moved = ui.cursor().top() - from;
                    if moved > 0. { ctx.data_mut(|d| d.insert_temp(egui::Id::new("page-top"), page.top() + top as f32 + moved)); }
                    match name.as_str() {
                        "downloads" => self.downloads(ui),
                        "settings" => self.settings_page(ui),
                        "home" => self.home_page(ui),
                        "search" => self.search_page(ui),
                        "library" => self.library_page(ui),
                        #[cfg(feature = "desktop")]
                        "files" => self.files_page(ui),
                        #[cfg(feature = "desktop")]
                        "stats" => self.stats_page(ui),
                        #[cfg(feature = "desktop")]
                        "spotify" => self.spotify_page(ui),
                        #[cfg(feature = "desktop")]
                        "releases" => self.releases_page(ui),
                        #[cfg(feature = "desktop")]
                        "smart" => self.smart_page(ui),
                        #[cfg(feature = "desktop")]
                        "smart-list" => self.smart_list_page(ui),
                        _ => self.collection_page(ui),
                    }
                    // The last of it comes to rest clear of the dock.
                    ui.add_space(space::XXL);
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
        if crate::script::needs(caption) { crate::script::label(ui, caption, &crate::theme::font(Type::Label), crate::theme::default_color(Type::Label), egui::Sense::hover()); } else { ui.label(text(caption, Type::Label)); }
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
        .outer_margin(egui::Margin { left: 0, right: 0, top: 0, bottom: 8 })
        .show(ui, |ui| {
            ui.horizontal_top(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::new(18., size::HIT), egui::Sense::hover());
                ui.painter().circle_stroke(r.center(), 8., egui::Stroke::new(1.6_f32, color::DANGER));
                ui.painter().line_segment([r.center() + Vec2::new(0., -4.), r.center() + Vec2::new(0., 1.5)], egui::Stroke::new(1.6_f32, color::DANGER));
                ui.painter().circle_filled(r.center() + Vec2::new(0., 4.5), 1., color::DANGER);
                // The whole message, wrapped; only a very long one is cut, with the rest on hover.
                let width = (ui.available_width() - if dismissible { 90. } else { 0. }).max(80.);
                let mut job = egui::text::LayoutJob::simple(message.to_owned(), crate::theme::font(Type::Label), color::TEXT, width);
                job.wrap.max_rows = 5;
                let galley = ui.painter().layout_job(job);
                let (at, response) = ui.allocate_exact_size(Vec2::new(width, galley.size().y.max(size::HIT)), egui::Sense::hover());
                ui.painter().galley(at.min + Vec2::new(0., (at.height() - galley.size().y) * 0.5), galley.clone(), color::TEXT);
                if galley.elided { response.tip(message); }
                if dismissible {
                    ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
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
    // The minimum card grows with the column so very wide windows get fewer, larger cards
    // instead of many small ones.
    let card_min = (width * 0.155).clamp(crate::theme::size::CARD_MIN, 236.);
    let columns = ((width + gutter) / (card_min + gutter)).floor().clamp(2., 8.) as usize;
    let card = (width - gutter * (columns - 1) as f32) / columns as f32;
    (columns, card)
}

/// Rows of a fixed-stride list (starting at the cursor) that intersect the visible clip rect.
/// Callers reserve `start * stride` before and [`rows_after`] after, so the scroll extent is unchanged.
pub(crate) fn visible_rows(ui: &egui::Ui, count: usize, stride: f32) -> std::ops::Range<usize> {
    let top = ui.cursor().top();
    let clip = ui.clip_rect();
    let first = (((clip.top() - top) / stride).floor().max(0.) as usize).min(count);
    let last = ((((clip.bottom() - top) / stride).ceil().max(0.) as usize) + 1).clamp(first, count);
    first..last
}

/// Space to reserve after the last laid-out row: the skipped rows, minus the trailing item
/// spacing egui does not count after the final widget. Skip `add_space` when this is zero:
/// even an empty space would extend the list by that spacing.
pub(crate) fn rows_after(count: usize, end: usize, stride: f32, gap: f32) -> f32 {
    if end < count { (count - end) as f32 * stride - gap } else { 0. }
}

/// Small leading icon in a circle; used by empty states and dialogs.
pub(crate) fn badge_icon(ui: &mut egui::Ui, icon: Icon, diameter: f32) {
    let (r, _) = ui.allocate_exact_size(Vec2::splat(diameter), egui::Sense::hover());
    ui.painter().circle_filled(r.center(), diameter * 0.5, color::SPOT);
    ui.painter().circle_stroke(r.center(), diameter * 0.5 - 0.5, egui::Stroke::new(1_f32, color::STROKE));
    icons::paint(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(diameter * 0.4)), icon, color::TEXT_2);
}

#[cfg(test)]
mod tests {
    use eframe::egui;
    #[test]
    fn visible_rows_cover_the_viewport_and_keep_the_scroll_extent() {
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::new(800., 600.));
        let mut extents = Vec::new();
        for offset in [0_f32, 130., 2000., 5100.] {
            let mut seen = 0..0;
            let mut height = 0.;
            for _ in 0..2 {
                let _ = ctx.run(egui::RawInput { screen_rect: Some(screen), ..Default::default() }, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let out = egui::ScrollArea::vertical().vertical_scroll_offset(offset).show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 8.;
                            let stride = 58.;
                            let rows = super::visible_rows(ui, 100, stride);
                            ui.add_space(rows.start as f32 * stride);
                            for _ in rows.clone() { ui.allocate_exact_size(egui::Vec2::new(100., 50.), egui::Sense::hover()); }
                            seen = rows.clone();
                            let after = super::rows_after(100, rows.end, stride, 8.);
                            if after > 0. { ui.add_space(after); }
                        });
                        height = out.content_size.y;
                    });
                });
            }
            let first_visible = (offset / 58.).floor() as usize;
            assert!(seen.start <= first_visible.min(99) && seen.end >= (((offset + 500.) / 58.) as usize).min(100), "{offset}: {seen:?}");
            assert!(seen.len() <= 14, "only the visible rows are laid out: {seen:?}");
            extents.push(height);
        }
        assert!(extents.windows(2).all(|w| (w[0] - w[1]).abs() < 0.5), "scroll extent must not depend on the offset: {extents:?}");
        assert!((extents[0] - (100. * 58. - 8.)).abs() < 0.5, "rows keep their full height: {extents:?}");
    }
    #[test]
    fn grid_fills_width_with_comfortable_cards() {
        for width in [700., 834., 1292., 1800.] {
            let (columns, card) = super::grid(width);
            let used = card * columns as f32 + super::space::GUTTER * (columns - 1) as f32;
            assert!((used - width).abs() < 0.5);
            assert!(card >= crate::theme::size::CARD_MIN && card < 2. * crate::theme::size::CARD_MIN);
        }
    }
}

/// Start resolving a song's stream once the pointer has rested on it briefly,
/// so clicking it plays sooner. Ignores collections and fleeting hovers.
pub(crate) fn hover_hint(ui: &egui::Ui, hovered: bool, track: &crate::model::Track) {
    #[cfg(feature = "desktop")]
    {
        if !hovered || track.id.starts_with("browse:") { return; }
        let key = egui::Id::new("hover-hint");
        let now = ui.input(|i| i.time);
        let (id, since, sent): (String, f64, bool) = ui.ctx().data(|d| d.get_temp(key)).unwrap_or_default();
        if id != track.id {
            ui.ctx().data_mut(|d| d.insert_temp(key, (track.id.clone(), now, false)));
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
        } else if !sent {
            if now - since >= 0.22 {
                crate::native::hint(&track.id);
                ui.ctx().data_mut(|d| d.insert_temp(key, (id, since, true)));
            } else {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
            }
        }
    }
    #[cfg(not(feature = "desktop"))]
    { let _ = (ui, hovered, track); }
}
