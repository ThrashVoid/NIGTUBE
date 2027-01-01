//! What Settings is built from: groups of rows, each with its words at the left and its control at
//! the right. While a setting is searched for, only the rows that say so are there.
use crate::buttons::{self, Kind, Tip};
use crate::theme::{self, color, font, radius, size, space, text, Type};
use eframe::egui::{self, Align, Align2, Color32, Layout, Pos2, Rect, Vec2};

/// How wide the words of a row get, and a group as a whole.
const WORDS: f32 = 480.;
pub(crate) const WIDE: f32 = 780.;
const PAD: f32 = 18.;
/// How wide the lists to choose from are.
const SELECT: f32 = 210.;

#[derive(Clone, Default)]
struct Page { asked: String, whole: bool, rows: usize, all: usize }
fn page<R>(ui: &egui::Ui, with: impl FnOnce(&mut Page) -> R) -> R { ui.ctx().data_mut(|d| with(d.get_temp_mut_or_default::<Page>(egui::Id::new("settings-rows")))) }

/// Starts a page whose rows have to hold `asked`, or all of them when it is empty.
pub(crate) fn begin(ui: &egui::Ui, asked: &str) { let asked = asked.trim().to_lowercase(); page(ui, |p| *p = Page { asked, ..Default::default() }); }
/// How many rows there have been since.
pub(crate) fn count(ui: &egui::Ui) -> usize { page(ui, |p| p.all) }

/// Whether every word asked for is in `words`.
fn says(asked: &str, words: &[&str]) -> bool {
    let all = words.join(" ").to_lowercase();
    asked.split_whitespace().all(|w| all.contains(w))
}
/// Counts a row in, if it is to be shown: whether it is the first of its group.
fn enter(ui: &egui::Ui, words: &[&str]) -> Option<bool> {
    page(ui, |p| {
        if !p.whole && !says(&p.asked, words) { return None; }
        p.rows += 1;
        p.all += 1;
        Some(p.rows == 1)
    })
}

/// Rows that belong together, on one pane with their name over it. Without any, nothing is there.
pub(crate) fn group(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) { part(ui, title, true, add) }
/// The same without the pane, for pictures to choose from.
pub(crate) fn bare(ui: &mut egui::Ui, title: &str, words: &str, add: impl FnOnce(&mut egui::Ui)) {
    part(ui, title, false, |ui| if enter(ui, &[title, words]).is_some() { add(ui) });
}
fn part(ui: &mut egui::Ui, title: &str, pane: bool, add: impl FnOnce(&mut egui::Ui)) {
    let head = if title.is_empty() { 0. } else { 30. };
    let wide = ui.available_width().min(WIDE);
    let at = ui.cursor().min;
    let inner = Rect::from_min_size(at + Vec2::new(0., head), Vec2::new(wide, f32::INFINITY));
    let under = ui.painter().add(egui::Shape::Noop);
    page(ui, |p| { p.rows = 0; p.whole = !p.asked.is_empty() && says(&p.asked, &[title]) });
    let mut child = ui.new_child(egui::UiBuilder::new().id_salt(("settings-group", title)).max_rect(inner).layout(Layout::top_down(Align::Min)));
    child.spacing_mut().item_spacing.y = 0.;
    add(&mut child);
    if page(ui, |p| { p.whole = false; p.rows }) == 0 { return; }
    let body = Rect::from_min_size(inner.min, Vec2::new(wide, child.min_rect().height()));
    if pane { ui.painter().set(under, egui::epaint::RectShape::filled(body, radius::XL, theme::group())); }
    if head > 0. { ui.painter().text(at + Vec2::new(if pane { 2. } else { 0. }, 0.), Align2::LEFT_TOP, title, font(Type::Headline), color::TEXT); }
    ui.allocate_rect(Rect::from_min_max(at, body.max), egui::Sense::hover());
    ui.add_space(space::XL);
}
fn line(ui: &egui::Ui, r: Rect, first: bool) {
    if !first { ui.painter().hline((r.left() + PAD)..=(r.right() - PAD), r.top(), egui::Stroke::new(1_f32, Color32::from_white_alpha(13))); }
}

/// Anything else inside a group. `words` are what a search finds it by.
pub(crate) fn block(ui: &mut egui::Ui, words: &str, add: impl FnOnce(&mut egui::Ui)) {
    let Some(first) = enter(ui, &[words]) else { return };
    let at = ui.cursor().min;
    let wide = ui.available_width();
    egui::Frame::NONE.inner_margin(egui::Margin::symmetric(PAD as i8, 14)).show(ui, |ui| { ui.set_width(wide - 2. * PAD); ui.spacing_mut().item_spacing.y = space::S; add(ui); });
    line(ui, Rect::from_min_size(at, Vec2::new(wide, 1.)), first);
}
/// A small explanation.
pub(crate) fn note(ui: &mut egui::Ui, words: &str) { ui.add(egui::Label::new(text(words, Type::Caption)).wrap()); }
/// What went wrong, with a sign so that it isn't told by its colour alone.
pub(crate) fn problem(ui: &mut egui::Ui, words: &str) { ui.add(egui::Label::new(text(format!("⚠  {words}"), Type::Caption).color(color::DANGER)).wrap()); }

/// One setting: its name, what it does, and more for who wants to know.
#[derive(Clone, Copy)]
pub(crate) struct Row<'a> { name: &'a str, about: &'a str, more: &'a str, tone: Color32 }
impl<'a> Row<'a> {
    pub fn new(name: &'a str, about: &'a str) -> Self { Self { name, about, more: "", tone: color::TEXT_3 } }
    pub fn more(self, more: &'a str) -> Self { Self { more, ..self } }
    pub fn tone(self, tone: Color32) -> Self { Self { tone, ..self } }

    /// Draws the row and gives the place for its control, `control` wide.
    fn lay(&self, ui: &mut egui::Ui, control: f32, sense: egui::Sense) -> Option<(Rect, egui::Response)> {
        let first = enter(ui, &[self.name, self.about, self.more])?;
        let wide = ui.available_width();
        let room = (wide - 2. * PAD - control - if control > 0. { space::XL } else { 0. }).clamp(80., WORDS.max(wide - 2. * PAD - control - 80.));
        let name = ui.painter().layout(self.name.to_owned(), font(Type::Body), color::TEXT, room - 24.);
        let about = (!self.about.is_empty()).then(|| ui.painter().layout(self.about.to_owned(), font(Type::Caption), self.tone, room.min(WORDS)));
        let tall = name.size().y + about.as_ref().map_or(0., |a| a.size().y + 3.);
        let (r, response) = ui.allocate_exact_size(Vec2::new(wide, (tall + 26.).max(56.)), sense);
        line(ui, r, first);
        if sense.senses_click() {
            let hover = ui.ctx().animate_bool_with_time(response.id.with("row"), response.hovered(), ui.style().animation_time);
            if hover > 0.01 { ui.painter().rect_filled(r.shrink(4.), radius::L, Color32::from_white_alpha((9. * hover) as u8)); }
        }
        let at = Pos2::new(r.left() + PAD, r.center().y - tall * 0.5);
        let end = at + Vec2::new(name.size().x, name.size().y * 0.5);
        let low = at.y + name.size().y + 3.;
        ui.painter().galley(at, name, color::TEXT);
        if let Some(about) = about { ui.painter().galley(Pos2::new(at.x, low), about, self.tone); }
        if !self.more.is_empty() {
            let c = end + Vec2::new(16., 0.);
            let sign = ui.interact(Rect::from_center_size(c, Vec2::splat(24.)), response.id.with("more"), egui::Sense::hover());
            let tone = if sign.hovered() { color::TEXT } else { color::TEXT_3 };
            ui.painter().circle_stroke(c, 7., egui::Stroke::new(1.2_f32, tone));
            ui.painter().circle_filled(c - Vec2::new(0., 3.), 0.95, tone);
            ui.painter().line_segment([c - Vec2::new(0., 0.4), c + Vec2::new(0., 3.4)], egui::Stroke::new(1.3_f32, tone));
            sign.tip(self.more);
        }
        Some((Rect::from_min_max(Pos2::new(r.right() - PAD - control, r.top()), Pos2::new(r.right() - PAD, r.bottom())), response))
    }
    /// A row to press, with a place at its right end.
    pub fn press(self, ui: &mut egui::Ui, control: f32) -> Option<(Rect, egui::Response)> {
        let out = self.lay(ui, control, egui::Sense::click())?;
        buttons::focus_ring(ui, &out.1, out.1.rect.shrink(4.), radius::L);
        Some((out.0, out.1.on_hover_cursor(egui::CursorIcon::PointingHand)))
    }
    /// A control of one's own, laid out from the right.
    pub fn show(self, ui: &mut egui::Ui, control: f32, add: impl FnOnce(&mut egui::Ui)) {
        let Some((place, _)) = self.lay(ui, control, egui::Sense::hover()) else { return };
        let mut child = ui.new_child(egui::UiBuilder::new().id_salt(("row", self.name)).max_rect(place).layout(Layout::right_to_left(Align::Center)));
        child.spacing_mut().item_spacing.x = space::S;
        add(&mut child);
    }
    /// A switch, which the whole row works. True when it was turned.
    pub fn switch(self, ui: &mut egui::Ui, on: &mut bool) -> bool {
        let Some((place, response)) = self.lay(ui, 34., egui::Sense::click()) else { return false };
        buttons::switch_in(ui, &response, place, on, self.name)
    }
    /// A list to choose from, which shows what is chosen.
    pub fn select(self, ui: &mut egui::Ui, chosen: &str, options: impl FnOnce(&mut egui::Ui)) {
        self.show(ui, SELECT, |ui| { buttons::select(ui, SELECT, chosen, self.name, options); });
    }
    /// A slider with its value. True while it is moved.
    pub fn slider(self, ui: &mut egui::Ui, value: &mut f32, range: std::ops::RangeInclusive<f32>, suffix: &str) -> bool {
        let mut changed = false;
        self.show(ui, 284., |ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::new(60., 20.), egui::Sense::hover());
            ui.painter().text(r.right_center(), Align2::RIGHT_CENTER, format!("{value:.0}{suffix}"), font(Type::Label), color::TEXT_2);
            let (from, to) = (*range.start(), *range.end());
            let bar = buttons::bar_slider(ui, egui::Id::new(("row-slider", self.name)), value, range, 212., self.name);
            // Here its handle is always there, so that at nothing it still reads as a slider.
            let part = ((*value - from) / (to - from)).clamp(0., 1.);
            ui.painter().circle_filled(Pos2::new(bar.rect.left() + 7. + part * (bar.rect.width() - 14.), bar.rect.center().y), 6., color::TEXT);
            changed = bar.changed();
        });
        changed
    }
    /// A button. True when it was pressed.
    pub fn button(self, ui: &mut egui::Ui, label: &str, kind: Kind) -> bool {
        let mut pressed = false;
        let wide = buttons::pill_width(ui, false, label, size::HIT);
        self.show(ui, wide, |ui| pressed = buttons::pill(ui, None, label, kind, Vec2::new(wide, size::HIT)).clicked());
        pressed
    }
    /// Only the words.
    pub fn words(self, ui: &mut egui::Ui) { self.show(ui, 0., |_| {}); }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_search_needs_all_its_words_in_any_order() {
        assert!(says("", &["Glow"]) && says("lyrics lock", &["Lyrics on the lock screen", ""]) && says("moth", &["Smooth mixing"]));
        assert!(!says("lock sound", &["Lyrics on the lock screen"]));
    }
    #[test]
    fn a_group_without_a_match_leaves_no_gap() {
        let ctx = egui::Context::default();
        let high = |asked: &str| {
            let mut out = (0., 0);
            let _ = ctx.run(Default::default(), |ctx| { egui::CentralPanel::default().show(ctx, |ui| {
                begin(ui, asked);
                let top = ui.cursor().top();
                group(ui, "Lyrics", |ui| { Row::new("Glow", "Light").switch(ui, &mut false); Row::new("Style", "").button(ui, "Open", Kind::Secondary); });
                out = (ui.cursor().top() - top, count(ui));
            }); });
            out
        };
        crate::theme::install_fonts(&ctx, crate::ui::look::Look::Afterglow);
        assert_eq!(high("spotify"), (0., 0));
        assert!(high("glow").0 > 60. && high("glow").1 == 1 && high("").1 == 2 && high("lyrics").1 == 2);
    }
}
