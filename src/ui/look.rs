//! The two designs of the window. Afterglow floats a dock over a backdrop lit by the cover;
//! Mosaic fills the window with covers, under a pill of glass.
use crate::buttons::{self, Glide};
use crate::theme::{self, color, font, radius, space, Type};
use eframe::egui::{self, Color32, Pos2, Rect, Vec2};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Look { #[default] Afterglow, Mosaic }

impl Look {
    pub const ALL: [Self; 2] = [Self::Afterglow, Self::Mosaic];
    pub fn key(self) -> &'static str { match self { Self::Afterglow => "afterglow", Self::Mosaic => "mosaic" } }
    pub fn from_key(key: &str) -> Self { Self::ALL.into_iter().find(|l| l.key() == key).unwrap_or_default() }
    pub fn name(self) -> &'static str { match self { Self::Afterglow => "Afterglow", Self::Mosaic => "Mosaic" } }
    pub fn about(self) -> &'static str {
        match self {
            Self::Afterglow => "A floating glass dock, in the light of the album cover.",
            Self::Mosaic => "A wall of covers around the song that plays.",
        }
    }
    pub fn other(self) -> Self { match self { Self::Afterglow => Self::Mosaic, Self::Mosaic => Self::Afterglow } }
}

/// The two designs side by side, each drawn small. Gives the one that was clicked.
pub fn picker(ui: &mut egui::Ui, now: Look) -> Option<Look> {
    let mut picked = None;
    let gap = space::L;
    let width = ((ui.available_width() - gap) * 0.5).max(220.);
    let picture = width * 0.56;
    // In a small window the line about it takes two.
    let long = |l: Look| ui.painter().layout_no_wrap(l.about().to_owned(), font(Type::Label), color::TEXT_2).size().x > width - 40.;
    let two = Look::ALL.into_iter().any(long);
    let (row, _) = ui.allocate_exact_size(Vec2::new(2. * width + gap, picture + 78. + if two { 18. } else { 0. }), egui::Sense::hover());
    let card = |i: usize| Rect::from_min_size(row.min + Vec2::new(i as f32 * (width + gap), 0.), Vec2::new(width, row.height()));
    let chosen = Look::ALL.iter().position(|l| *l == now).unwrap_or(0);
    let accent = theme::accent(ui.ctx());
    for (i, look) in Look::ALL.into_iter().enumerate() {
        let r = card(i);
        let response = ui.interact(r, ui.id().with(("look", i)), egui::Sense::click());
        response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, look == now, look.name()));
        let hover = ui.ctx().animate_bool_with_time(response.id, response.hovered(), ui.style().animation_time);
        let p = ui.painter();
        p.rect_filled(r, radius::XL, Color32::from_white_alpha((14. + 8. * hover) as u8));
        let view = Rect::from_min_size(r.min, Vec2::new(width, picture)).shrink(10.);
        draw(p, view, look, accent);
        let x = r.left() + 20.;
        theme::paint_line(p, Pos2::new(x, view.bottom() + 16.), egui::Align2::LEFT_TOP, look.name(), font(Type::Headline), color::TEXT, width - 40.);
        p.galley(Pos2::new(x, view.bottom() + 40.), p.layout(look.about().to_owned(), font(Type::Label), color::TEXT_2, width - 40.), color::TEXT_2);
        buttons::focus_ring(ui, &response, r, radius::XL);
        if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { picked = Some(look); }
    }
    // The frame of the chosen one slides over to the other.
    let frame = Glide::to(ui.ctx(), ui.id().with("look-frame"), chosen as u64, card(chosen).translate(-row.min.to_vec2()));
    ui.painter().rect_stroke(frame.rect.translate(row.min.to_vec2()), radius::XL, egui::Stroke::new(2_f32, accent), egui::StrokeKind::Inside);
    picked
}

fn draw(p: &egui::Painter, r: Rect, look: Look, accent: Color32) {
    let tone = |t: f32| theme::mix(theme::mix(color::FIELD, accent, 0.24), accent, t);
    p.rect_filled(r, radius::M, tone(0.));
    let w = r.width();
    match look {
        Look::Afterglow => {
            let at = |x: f32, y: f32, s: f32| Rect::from_min_size(r.min + Vec2::new(x, y) * w, Vec2::splat(s * w));
            p.rect_filled(at(0.06, 0.07, 0.24), radius::S, tone(0.75));
            for i in 0..4 { p.rect_filled(at(0.34 + i as f32 * 0.155, 0.07, 0.135), radius::XS, tone(0.22 + 0.1 * (i * 3 % 4) as f32)); }
            for i in 0..2 { p.rect_filled(Rect::from_min_size(r.min + Vec2::new(0.34 + i as f32 * 0.31, 0.25) * w, Vec2::new(0.29, 0.06) * w), radius::XS, tone(0.14)); }
            let dock = Rect::from_center_size(Pos2::new(r.center().x, r.bottom() - 0.075 * w), Vec2::new(0.68, 0.085) * w);
            p.rect_filled(dock, dock.height() * 0.5, theme::mix(tone(0.12), Color32::WHITE, 0.14));
            for i in 0..5 {
                let c = Pos2::new(dock.left() + (0.045 + i as f32 * 0.062) * w, dock.center().y);
                if i == 0 { p.circle_filled(c, 0.03 * w, Color32::WHITE); } else { p.circle_filled(c, 0.011 * w, Color32::from_white_alpha(170)); }
            }
            p.rect_filled(Rect::from_center_size(Pos2::new(dock.left() + 0.42 * w, dock.center().y), Vec2::splat(0.055 * w)), radius::XS, tone(0.75));
            p.circle_filled(Pos2::new(dock.right() - 0.12 * w, dock.center().y), 0.028 * w, Color32::WHITE);
        }
        Look::Mosaic => {
            let columns = 8;
            let side = w / columns as f32;
            let clip = p.with_clip_rect(r);
            for row in 0..=(r.height() / side) as usize {
                for c in 0..columns {
                    if (1..3).contains(&row) && (3..5).contains(&c) { continue; }
                    let cell = Rect::from_min_size(r.min + Vec2::new(c as f32, row as f32) * side, Vec2::splat(side + 0.5));
                    let end = r.height() - (row as f32) * side <= side;
                    let bend = |edge: bool| if edge { radius::M as u8 } else { 0 };
                    let cell = cell.intersect(r);
                    let round = egui::CornerRadius { nw: bend(row == 0 && c == 0), ne: bend(row == 0 && c + 1 == columns), sw: bend(end && c == 0), se: bend(end && c + 1 == columns) };
                    clip.rect_filled(cell, round, tone(0.08 + 0.11 * ((row * 5 + c * 3) % 7) as f32));
                }
            }
            let big = Rect::from_min_size(r.min + Vec2::new(3., 1.) * side, Vec2::splat(2. * side + 0.5));
            clip.rect_filled(big, 0., tone(0.9));
            clip.circle_filled(big.left_bottom() + Vec2::new(0.45, -0.4) * side, side * 0.22, Color32::WHITE);
            let pill = Rect::from_center_size(Pos2::new(r.center().x, r.top() + 0.06 * w), Vec2::new(0.56, 0.062) * w);
            clip.rect_filled(pill, pill.height() * 0.5, Color32::from_rgb(24, 24, 27));
            clip.rect_filled(Rect::from_min_size(pill.min + Vec2::splat(0.01 * w), Vec2::new(0.13, 0.042) * w), 0.021 * w, Color32::WHITE);
            for i in 0..3 { clip.rect_filled(Rect::from_center_size(Pos2::new(pill.left() + (0.2 + 0.1 * i as f32) * w, pill.center().y), Vec2::new(0.05, 0.01) * w), 2., Color32::from_white_alpha(150)); }
        }
    }
}
