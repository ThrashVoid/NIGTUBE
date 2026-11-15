use eframe::egui::{self, Color32, Pos2, Rect, Stroke, Vec2};
#[derive(Clone, Copy)]
pub enum Icon { Home, Search, Playlist, Download, Lyrics, Audio, Expand, Close, Back, Forward, Refresh, Shuffle, Repeat, RepeatOne }
pub fn paint(p: &egui::Painter, r: Rect, icon: Icon, color: Color32) {
    let at = |x: f32, y: f32| Pos2::new(r.left() + x * r.width(), r.top() + y * r.height());
    let stroke = Stroke::new(1.6_f32, color);
    let line = |a: (f32,f32), b: (f32,f32)| { p.line_segment([at(a.0,a.1), at(b.0,b.1)], stroke); };
    match icon {
        Icon::Shuffle => { p.add(egui::Shape::line(vec![at(0.12,0.25),at(0.32,0.25),at(0.68,0.75),at(0.88,0.75)],stroke));p.add(egui::Shape::line(vec![at(0.12,0.75),at(0.32,0.75),at(0.68,0.25),at(0.88,0.25)],stroke));line((0.7,0.12),(0.88,0.25));line((0.88,0.25),(0.7,0.4));line((0.7,0.6),(0.88,0.75));line((0.88,0.75),(0.7,0.88)); }
        Icon::Repeat | Icon::RepeatOne => {p.add(egui::Shape::line(vec![at(0.18,0.45),at(0.18,0.24),at(0.8,0.24),at(0.8,0.48)],stroke));p.add(egui::Shape::line(vec![at(0.8,0.55),at(0.8,0.77),at(0.18,0.77),at(0.18,0.55)],stroke));line((0.65,0.36),(0.8,0.5));line((0.8,0.5),(0.94,0.36));line((0.04,0.65),(0.18,0.5));line((0.18,0.5),(0.32,0.65));if matches!(icon,Icon::RepeatOne){line((0.5,0.42),(0.5,0.62));}}
        Icon::Back => { line((0.64,0.18),(0.32,0.5)); line((0.32,0.5),(0.64,0.82)); }
        Icon::Forward => { line((0.36,0.18),(0.68,0.5)); line((0.68,0.5),(0.36,0.82)); }
        Icon::Refresh => {
            let points = (0..=24).map(|i| {
                let angle = -0.65 + i as f32 / 24. * 5.0;
                at(0.5 + angle.cos()*0.34, 0.5 + angle.sin()*0.34)
            }).collect();
            p.add(egui::Shape::line(points, stroke));
            line((0.77,0.13),(0.77,0.4)); line((0.77,0.4),(0.5,0.36));
        }
        Icon::Home => { p.add(egui::Shape::line(vec![at(0.12,0.46),at(0.5,0.14),at(0.88,0.46)],stroke)); p.add(egui::Shape::line(vec![at(0.23,0.4),at(0.23,0.86),at(0.77,0.86),at(0.77,0.4)],stroke)); line((0.43,0.86),(0.43,0.59)); line((0.43,0.59),(0.59,0.59)); line((0.59,0.59),(0.59,0.86)); }
        Icon::Search => { p.circle_stroke(at(0.43,0.42),r.width()*0.28,stroke); line((0.65,0.65),(0.9,0.9)); }
        Icon::Playlist => { for y in [0.25,0.5,0.75] { line((0.18,y),(0.25,y)); line((0.4,y),(0.85,y)); } }
        Icon::Download => { line((0.5,0.12),(0.5,0.66)); line((0.27,0.45),(0.5,0.68)); line((0.5,0.68),(0.73,0.45)); p.add(egui::Shape::line(vec![at(0.18,0.72),at(0.18,0.88),at(0.82,0.88),at(0.82,0.72)],stroke)); }
        Icon::Lyrics => { for (y,end) in [(0.22,0.84),(0.42,0.66),(0.62,0.84),(0.82,0.54)] { line((0.16,y),(end,y)); } }
        Icon::Audio => { for (x,y) in [(0.25,0.35),(0.5,0.68),(0.75,0.44)] { line((x,0.12),(x,y-0.12)); line((x,y+0.12),(x,0.88)); p.circle_stroke(at(x,y),r.width()*0.1,stroke); } }
        Icon::Expand => { for (x,y,dx,dy) in [(0.16,0.16,1.,1.),(0.84,0.16,-1.,1.),(0.16,0.84,1.,-1.),(0.84,0.84,-1.,-1.)] { line((x,y),(x+dx*0.22,y)); line((x,y),(x,y+dy*0.22)); } }
        Icon::Close => { line((0.24,0.24),(0.76,0.76)); line((0.76,0.24),(0.24,0.76)); }
    }
}
pub fn button(ui: &mut egui::Ui, icon: Icon, label: &str) -> egui::Response {
    toggle(ui,icon,label,false)
}
pub fn toggle(ui: &mut egui::Ui, icon: Icon, label: &str, selected: bool) -> egui::Response {
    let (r, response) = ui.allocate_exact_size(Vec2::splat(32.), egui::Sense::click());
    let enabled=ui.is_enabled()&&response.enabled();
    crate::buttons::surface(ui,r,&response,selected,9.);
    let down=response.is_pointer_button_down_on();
    paint(ui.painter(),r.shrink(if down{8.}else{7.}),icon,if selected&&enabled{crate::GREEN}else{Color32::from_gray(if !enabled{75}else if response.hovered()||response.has_focus(){250}else{175})});
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    let response=if enabled{response.on_hover_cursor(egui::CursorIcon::PointingHand)}else{response};
    response.on_hover_text(label)
}
