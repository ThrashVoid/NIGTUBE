//! Native vector icon set. Icons are drawn on a 1x1 grid and scale with their rect; the
//! stroke weight scales too so 16, 18 and 20 px icons share the same optical weight.
use crate::theme::{color, radius, size};
use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2};
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Icon {
    Home, Search, Download, Lyrics, Audio, Expand, Close, Back, Forward, Refresh, Shuffle, Repeat, RepeatOne,
    Play, Pause, Previous, Next, Volume, VolumeLow, Muted, Appearance, More, Music, ChevronUp, ChevronDown, Queue, Library, Check, Collapse, Folder, Grip, SignOut,
    Heart, HeartFilled, Plus, Moon, MiniPlayer, Keyboard, Update, Trash,
}
pub fn paint(p: &egui::Painter, r: Rect, icon: Icon, color: Color32) {
    let at = |x: f32, y: f32| Pos2::new(r.left() + x * r.width(), r.top() + y * r.height());
    let w = (r.width() / 11.).clamp(1.25, 2.2);
    let stroke = Stroke::new(w, color);
    let line = |a: (f32, f32), b: (f32, f32)| {
        p.line_segment([at(a.0, a.1), at(b.0, b.1)], stroke);
    };
    let poly = |pts: &[(f32, f32)]| {
        p.add(egui::Shape::line(pts.iter().map(|&(x, y)| at(x, y)).collect(), stroke));
    };
    let fill = |pts: &[(f32, f32)]| {
        p.add(egui::Shape::convex_polygon(pts.iter().map(|&(x, y)| at(x, y)).collect(), color, Stroke::NONE));
    };
    let arc = |cx: f32, cy: f32, rad: f32, a0: f32, a1: f32| {
        let n = 20;
        p.add(egui::Shape::line((0..=n).map(|i| { let a = a0 + (a1 - a0) * i as f32 / n as f32; at(cx + a.cos() * rad, cy + a.sin() * rad) }).collect(), stroke));
    };
    match icon {
        Icon::Shuffle => {
            poly(&[(0.1, 0.27), (0.3, 0.27), (0.66, 0.73), (0.88, 0.73)]);
            poly(&[(0.1, 0.73), (0.3, 0.73), (0.66, 0.27), (0.88, 0.27)]);
            poly(&[(0.74, 0.14), (0.88, 0.27), (0.74, 0.4)]);
            poly(&[(0.74, 0.6), (0.88, 0.73), (0.74, 0.86)]);
        }
        Icon::Repeat | Icon::RepeatOne => {
            poly(&[(0.14, 0.52), (0.14, 0.3), (0.84, 0.3)]);
            poly(&[(0.72, 0.17), (0.86, 0.3), (0.72, 0.43)]);
            poly(&[(0.86, 0.48), (0.86, 0.7), (0.16, 0.7)]);
            poly(&[(0.28, 0.57), (0.14, 0.7), (0.28, 0.83)]);
            if icon == Icon::RepeatOne {
                p.circle_filled(at(0.5, 0.5), r.width() * 0.16, color);
                p.text(at(0.5, 0.5), egui::Align2::CENTER_CENTER, "1", egui::FontId::new(r.width() * 0.26, crate::theme::strong()), color::CANVAS());
            }
        }
        Icon::Back => poly(&[(0.62, 0.18), (0.3, 0.5), (0.62, 0.82)]),
        Icon::Forward => poly(&[(0.38, 0.18), (0.7, 0.5), (0.38, 0.82)]),
        Icon::ChevronUp => poly(&[(0.22, 0.62), (0.5, 0.34), (0.78, 0.62)]),
        Icon::ChevronDown => poly(&[(0.22, 0.38), (0.5, 0.66), (0.78, 0.38)]),
        Icon::Grip => {
            for x in [0.36, 0.64] {
                for y in [0.24, 0.5, 0.76] {
                    p.circle_filled(at(x, y), r.width() * 0.075, color);
                }
            }
        }
        Icon::SignOut => {
            poly(&[(0.5, 0.16), (0.18, 0.16), (0.18, 0.84), (0.5, 0.84)]);
            line((0.38, 0.5), (0.86, 0.5));
            poly(&[(0.68, 0.32), (0.86, 0.5), (0.68, 0.68)]);
        }
        Icon::Refresh => {
            arc(0.5, 0.5, 0.33, -0.9, 4.3);
            poly(&[(0.82, 0.12), (0.8, 0.34), (0.58, 0.32)]);
        }
        Icon::Home => {
            poly(&[(0.1, 0.47), (0.5, 0.13), (0.9, 0.47)]);
            poly(&[(0.22, 0.38), (0.22, 0.87), (0.78, 0.87), (0.78, 0.38)]);
            poly(&[(0.41, 0.87), (0.41, 0.62), (0.59, 0.62), (0.59, 0.87)]);
        }
        Icon::Search => {
            p.circle_stroke(at(0.44, 0.44), r.width() * 0.29, stroke);
            line((0.66, 0.66), (0.88, 0.88));
        }
        Icon::Queue => {
            for y in [0.22, 0.44] {
                line((0.12, y), (0.88, y));
            }
            line((0.12, 0.66), (0.5, 0.66));
            line((0.12, 0.86), (0.5, 0.86));
            fill(&[(0.64, 0.6), (0.64, 0.92), (0.92, 0.76)]);
        }
        Icon::Library => {
            line((0.16, 0.14), (0.16, 0.86));
            line((0.36, 0.14), (0.36, 0.86));
            poly(&[(0.54, 0.2), (0.72, 0.14), (0.9, 0.82), (0.72, 0.88), (0.54, 0.2)]);
        }
        Icon::Download => {
            line((0.5, 0.12), (0.5, 0.64));
            poly(&[(0.28, 0.44), (0.5, 0.66), (0.72, 0.44)]);
            poly(&[(0.16, 0.7), (0.16, 0.86), (0.84, 0.86), (0.84, 0.7)]);
        }
        Icon::Folder => {
            poly(&[(0.1, 0.8), (0.1, 0.2), (0.38, 0.2), (0.48, 0.32), (0.9, 0.32), (0.9, 0.8), (0.1, 0.8)]);
        }
        Icon::Lyrics => {
            // A speech bubble with text lines.
            poly(&[(0.14, 0.18), (0.86, 0.18), (0.86, 0.68), (0.46, 0.68), (0.26, 0.86), (0.28, 0.68), (0.14, 0.68), (0.14, 0.18)]);
            line((0.3, 0.36), (0.7, 0.36));
            line((0.3, 0.51), (0.58, 0.51));
        }
        Icon::Audio => {
            for (x, y) in [(0.22, 0.34), (0.5, 0.66), (0.78, 0.42)] {
                line((x, 0.12), (x, y - 0.11));
                line((x, y + 0.11), (x, 0.88));
                p.circle_stroke(at(x, y), r.width() * 0.105, stroke);
            }
        }
        Icon::Expand => {
            poly(&[(0.58, 0.14), (0.86, 0.14), (0.86, 0.42)]);
            line((0.86, 0.14), (0.58, 0.42));
            poly(&[(0.14, 0.58), (0.14, 0.86), (0.42, 0.86)]);
            line((0.14, 0.86), (0.42, 0.58));
        }
        Icon::Collapse => {
            poly(&[(0.6, 0.12), (0.6, 0.4), (0.88, 0.4)]);
            line((0.6, 0.4), (0.88, 0.12));
            poly(&[(0.12, 0.6), (0.4, 0.6), (0.4, 0.88)]);
            line((0.4, 0.6), (0.12, 0.88));
        }
        Icon::Close => {
            line((0.24, 0.24), (0.76, 0.76));
            line((0.76, 0.24), (0.24, 0.76));
        }
        Icon::Check => poly(&[(0.18, 0.52), (0.4, 0.74), (0.82, 0.28)]),
        Icon::Play => fill(&[(0.26, 0.14), (0.26, 0.86), (0.86, 0.5)]),
        Icon::Pause => {
            p.rect_filled(Rect::from_min_max(at(0.24, 0.16), at(0.42, 0.84)), r.width() * 0.05, color);
            p.rect_filled(Rect::from_min_max(at(0.58, 0.16), at(0.76, 0.84)), r.width() * 0.05, color);
        }
        Icon::Previous => {
            fill(&[(0.84, 0.16), (0.84, 0.84), (0.3, 0.5)]);
            p.rect_filled(Rect::from_min_max(at(0.14, 0.16), at(0.26, 0.84)), r.width() * 0.04, color);
        }
        Icon::Next => {
            fill(&[(0.16, 0.16), (0.16, 0.84), (0.7, 0.5)]);
            p.rect_filled(Rect::from_min_max(at(0.74, 0.16), at(0.86, 0.84)), r.width() * 0.04, color);
        }
        Icon::Volume | Icon::VolumeLow | Icon::Muted => {
            fill(&[(0.1, 0.37), (0.28, 0.37), (0.28, 0.63), (0.1, 0.63)]);
            fill(&[(0.26, 0.37), (0.5, 0.14), (0.5, 0.86), (0.26, 0.63)]);
            match icon {
                Icon::Muted => {
                    line((0.64, 0.38), (0.88, 0.62));
                    line((0.88, 0.38), (0.64, 0.62));
                }
                Icon::VolumeLow => arc(0.5, 0.5, 0.18, -0.9, 0.9),
                _ => {
                    arc(0.5, 0.5, 0.18, -0.9, 0.9);
                    arc(0.5, 0.5, 0.36, -0.95, 0.95);
                }
            }
        }
        Icon::Appearance => {
            p.circle_stroke(at(0.5, 0.5), r.width() * 0.36, stroke);
            let n = 16;
            let mut pts: Vec<Pos2> = (0..=n).map(|i| { let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * i as f32 / n as f32; at(0.5 + a.cos() * 0.36, 0.5 + a.sin() * 0.36) }).collect();
            pts.push(at(0.5, 0.5));
            // Right half filled, drawn as a fan of triangles.
            for i in 0..n {
                p.add(egui::Shape::convex_polygon(vec![at(0.5, 0.5), pts[i], pts[i + 1]], color, Stroke::NONE));
            }
        }
        Icon::More => {
            for x in [0.2, 0.5, 0.8] {
                p.circle_filled(at(x, 0.5), r.width() * 0.075, color);
            }
        }
        Icon::Heart | Icon::HeartFilled => {
            // Two lobes and a point, as one outline (or a filled shape).
            let n = 14;
            let mut pts = Vec::new();
            for i in 0..=n {
                let a = std::f32::consts::PI * (1. - i as f32 / n as f32) + 0.1 * (i as f32 / n as f32);
                pts.push((0.31 + a.cos() * 0.2, 0.36 - a.sin() * 0.2));
            }
            for i in 0..=n {
                let a = std::f32::consts::PI - 0.1 - (std::f32::consts::PI - 0.1) * i as f32 / n as f32;
                pts.push((0.69 + a.cos() * 0.2, 0.36 - a.sin() * 0.2));
            }
            pts.push((0.5, 0.86));
            pts.push(pts[0]);
            if icon == Icon::HeartFilled {
                let centre = at(0.5, 0.5);
                let ring: Vec<Pos2> = pts.iter().map(|&(x, y)| at(x, y)).collect();
                for w in ring.windows(2) {
                    p.add(egui::Shape::convex_polygon(vec![centre, w[0], w[1]], color, Stroke::NONE));
                }
            }
            poly(&pts);
        }
        Icon::Plus => {
            line((0.5, 0.18), (0.5, 0.82));
            line((0.18, 0.5), (0.82, 0.5));
        }
        Icon::Moon => {
            // Crescent: an outer arc, closed by a curve bowing toward its centre.
            let (cx, cy, rad) = (0.48, 0.52, 0.34);
            let (a0, a1) = (-0.25_f32, 4.93_f32);
            let n = 24;
            let mut pts: Vec<(f32, f32)> = (0..=n).map(|i| { let a = a0 + (a1 - a0) * i as f32 / n as f32; (cx + a.cos() * rad, cy + a.sin() * rad) }).collect();
            let (b, e, c) = (pts[n], pts[0], (0.5, 0.48));
            for i in 1..=12 {
                let t = i as f32 / 12.;
                let u = 1. - t;
                pts.push((u * u * b.0 + 2. * u * t * c.0 + t * t * e.0, u * u * b.1 + 2. * u * t * c.1 + t * t * e.1));
            }
            poly(&pts);
        }
        Icon::MiniPlayer => {
            poly(&[(0.12, 0.2), (0.88, 0.2), (0.88, 0.8), (0.12, 0.8), (0.12, 0.2)]);
            fill(&[(0.5, 0.5), (0.8, 0.5), (0.8, 0.72), (0.5, 0.72)]);
        }
        Icon::Keyboard => {
            poly(&[(0.08, 0.26), (0.92, 0.26), (0.92, 0.74), (0.08, 0.74), (0.08, 0.26)]);
            for x in [0.24, 0.42, 0.6, 0.78] {
                p.circle_filled(at(x, 0.42), r.width() * 0.045, color);
            }
            line((0.3, 0.6), (0.7, 0.6));
        }
        Icon::Update => {
            line((0.5, 0.14), (0.5, 0.64));
            poly(&[(0.28, 0.42), (0.5, 0.64), (0.72, 0.42)]);
            poly(&[(0.16, 0.66), (0.16, 0.86), (0.84, 0.86), (0.84, 0.66)]);
        }
        Icon::Trash => {
            line((0.16, 0.26), (0.84, 0.26));
            poly(&[(0.38, 0.26), (0.38, 0.14), (0.62, 0.14), (0.62, 0.26)]);
            poly(&[(0.24, 0.26), (0.3, 0.86), (0.7, 0.86), (0.76, 0.26)]);
        }
        Icon::Music => {
            poly(&[(0.38, 0.74), (0.38, 0.2), (0.84, 0.12), (0.84, 0.66)]);
            p.circle_filled(at(0.28, 0.76), r.width() * 0.12, color);
            p.circle_filled(at(0.74, 0.68), r.width() * 0.12, color);
        }
    }
}

/// A square icon button with the standard hit target.
pub fn button(ui: &mut egui::Ui, icon: Icon, label: &str) -> egui::Response {
    toggle(ui, icon, label, false)
}

/// Icon button with a persistent selected state (tinted with the artwork accent).
pub fn toggle(ui: &mut egui::Ui, icon: Icon, label: &str, selected: bool) -> egui::Response {
    sized(ui, icon, label, selected, size::HIT, size::ICON)
}

pub fn sized(ui: &mut egui::Ui, icon: Icon, label: &str, selected: bool, hit: f32, icon_size: f32) -> egui::Response {
    let (r, response) = ui.allocate_exact_size(Vec2::splat(hit), egui::Sense::click());
    let enabled = ui.is_enabled() && response.enabled();
    // Selected toggles get a solid fill as well as the accent tint, so "on" never relies on colour alone.
    crate::buttons::surface(ui, r, &response, selected, radius::M);
    let hover = ui.ctx().animate_bool_with_time(response.id.with("icon-hover"), enabled && (response.hovered() || response.has_focus()), ui.style().animation_time);
    let tint = if !enabled {
        color::TEXT_DISABLED()
    } else if selected {
        crate::theme::accent(ui.ctx())
    } else {
        lerp(color::TEXT_2(), color::TEXT(), hover)
    };
    let down = if response.is_pointer_button_down_on() { 0.5 } else { 0. };
    paint(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(icon_size - down)), icon, tint);
    if selected && enabled {
        ui.painter().circle_filled(Pos2::new(r.center().x, r.bottom() - 4.), 2., tint);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    let response = if enabled { response.on_hover_cursor(egui::CursorIcon::PointingHand) } else { response };
    response.on_hover_text(label)
}

pub fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0., 1.);
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()), m(a.a(), b.a()))
}
