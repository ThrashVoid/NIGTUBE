//! The window for listening together: opening a room or joining one, the code to invite friends
//! with, who is there, and what they may do.
use super::overlays::{dialog_frame, dialog_title};
use crate::buttons::{self, Kind, Tip};
use crate::icons::{self, Icon};
use crate::theme::{self, color, font, radius, size, space, text, Type};
use crate::together::{Code, How, Person, Room, Rules};
use crate::SkewPlay;
use eframe::egui::{self, Align, Align2, Color32, Layout, Pos2, Rect, Stroke, Vec2};
use std::time::{Duration, Instant};

const WIDTH: f32 = 400.;
const TALL: f32 = 44.;
/// How long a button says that something was copied.
const COPIED: Duration = Duration::from_secs(2);

/// What is sent to friends. Pasting all of it into "Join" works too.
fn invitation(code: &str) -> String { format!("Listen with me on SkewPlay! Open Listen together and paste this code: {code}\nGet SkewPlay: https://skewplay.vercel.app") }

impl SkewPlay {
    /// The way in, beside the account. While friends are there, it says how many listen.
    pub(crate) fn together_button(&mut self, ui: &mut egui::Ui) {
        let (inside, lost, people) = self.together.room.as_ref().map_or((false, false, 0), |j| (j.inside, j.lost, j.room.people().len()));
        let label = if !inside { "Listen together".to_owned() } else if lost { "Listening together: reconnecting…".into() } else if people < 2 { "Listening together: nobody has joined yet".into() } else { format!("Listening together: {people} people") };
        let button = icons::toggle(ui, Icon::Together, &label, inside);
        if inside {
            let badge = Rect::from_center_size(button.rect.right_top() + Vec2::new(-5., 7.), Vec2::new(if people > 9 { 22. } else { 16. }, 16.));
            ui.painter().rect_filled(badge, 8., if lost { color::DANGER } else { theme::accent(ui.ctx()) });
            ui.painter().text(badge.center(), Align2::CENTER_CENTER, if lost { "!".into() } else { people.max(1).to_string() }, font(Type::Overline), color::ON_PRIMARY);
        }
        if button.clicked() { self.together.open = true; }
    }

    pub(crate) fn together_dialog(&mut self, ctx: &egui::Context) {
        if !self.together.open || self.mini.is_some() { return; }
        let mut open = true;
        let modal = egui::Modal::new(egui::Id::new("together")).frame(dialog_frame(ctx)).backdrop_color(Color32::from_black_alpha(150)).show(ctx, |ui| {
            ui.set_width(WIDTH);
            match self.together.room.as_ref().map(|j| j.inside) {
                None => self.together_start(ui, &mut open),
                Some(false) => self.together_waiting(ui, &mut open),
                Some(true) => self.together_room(ui, &mut open),
            }
        });
        if !open || modal.should_close() { self.together.open = false; self.together.trouble.clear(); self.together.keep(); }
    }

    /// The song, with the sound going out from it to friends on both sides. `reach` from 0 to 1:
    /// how far it has come; by itself it moves while it is `live`.
    fn together_picture(&self, ui: &mut egui::Ui, live: bool) {
        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 104.), egui::Sense::hover());
        let (p, accent) = (ui.painter(), theme::accent(ui.ctx()));
        let time = if live && self.live { ui.ctx().request_repaint(); ui.input(|i| i.time) as f32 } else { 0.35 };
        let centre = r.center();
        for side in [-1., 1.] {
            let friend = centre + Vec2::new(side * 142., 0.);
            for i in 0..5 {
                // Dots between the song and the friend, lit one after another.
                let lit = ((time * 1.4 - i as f32 * 0.2).rem_euclid(1.6) / 1.6 * std::f32::consts::PI).sin().max(0.).powi(3);
                p.circle_filled(centre + Vec2::new(side * (56. + i as f32 * 12.), 0.), 2. + lit, theme::mix(color::CONTROL, accent, if live { lit } else { 0.9 - i as f32 * 0.16 }));
            }
            p.circle_filled(friend, 24., theme::mix(color::RAISED, accent, 0.22));
            p.circle_stroke(friend, 23.5, Stroke::new(1_f32, color::STROKE_STRONG));
            icons::paint(p, Rect::from_center_size(friend, Vec2::splat(22.)), Icon::Person, color::TEXT);
        }
        let cover = Rect::from_center_size(centre, Vec2::splat(80.));
        theme::art_shadow(p, cover, radius::L, 0.6);
        p.rect_filled(cover, radius::L, color::SKELETON);
        match self.snapshot.current.clone().or_else(|| self.featured()) {
            Some(t) => { Self::cover(&t, cover.size()).corner_radius(radius::L).paint_at(ui, cover); }
            None => icons::paint(ui.painter(), Rect::from_center_size(centre, Vec2::splat(28.)), Icon::Music, color::TEXT_2),
        }
    }

    fn together_start(&mut self, ui: &mut egui::Ui, open: &mut bool) {
        dialog_title(ui, "Listen together", "The same song at the same moment, wherever you each are", open);
        self.together_picture(ui, false);
        ui.add_space(space::XL);
        let mut name = self.together_name();
        ui.label(text("Your name, as friends see it", Type::Label));
        ui.add_space(space::XS);
        let edit = egui::TextEdit::singleline(&mut name).id(egui::Id::new("together-name")).char_limit(32).desired_width(WIDTH - 28.).margin(egui::Margin::symmetric(14, 11)).hint_text(text("A friend", Type::Body).color(color::TEXT_3));
        if buttons::field(ui, edit).changed() { self.together.kept().name = name; }
        ui.add_space(space::L);
        let mut go = None;
        if buttons::pill(ui, Some(Icon::Together), "Start a room", Kind::Primary, Vec2::new(WIDTH, TALL)).clicked() { go = Some(None); }
        ui.add_space(space::M);
        divider(ui, "or join a friend");
        ui.add_space(space::M);
        let code = Code::find(&self.together.code);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space::S;
            let button = buttons::pill_width(ui, false, "Join", TALL).max(84.);
            let edit = egui::TextEdit::singleline(&mut self.together.code).id(egui::Id::new("together-code")).desired_width(WIDTH - button - space::S - 28.).margin(egui::Margin { left: 14, right: 14, top: 13, bottom: 14 }).hint_text(text("Paste the code or the whole message", Type::Body).color(color::TEXT_3));
            let field = buttons::field(ui, edit);
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if field.changed() { self.together.trouble.clear(); }
            let join = ui.add_enabled_ui(code.is_some(), |ui| buttons::pill(ui, None, "Join", Kind::Secondary, Vec2::new(button, TALL))).inner.clicked();
            if join || enter { match &code { Some(c) => go = Some(Some(c.clone())), None if !self.together.code.trim().is_empty() => self.together.trouble = "That isn't a whole code. It has 12 letters and digits, like 2F7K-Q9MD-X4TB.".into(), None => {} } }
        });
        if !self.together.trouble.is_empty() {
            ui.add_space(space::S);
            ui.add(egui::Label::new(text(self.together.trouble.clone(), Type::Label).color(color::DANGER)).wrap());
        }
        ui.add_space(space::L);
        note(ui, "Everyone plays the music with their own SkewPlay, so no sound is sent. Friends see your name, the song and the queue, never your files or your address. The connection is encrypted and goes through iroh's public relays.");
        if let Some(code) = go { let ctx = ui.ctx().clone(); self.together_enter(&ctx, code); }
    }

    fn together_waiting(&mut self, ui: &mut egui::Ui, open: &mut bool) {
        let hosting = self.together.room.as_ref().is_some_and(|j| j.host);
        dialog_title(ui, if hosting { "Opening your room…" } else { "Joining your friends…" }, if hosting { "This takes a moment" } else { "Looking for the room with this code" }, open);
        self.together_picture(ui, true);
        ui.add_space(space::XL);
        if buttons::pill(ui, None, "Cancel", Kind::Secondary, Vec2::new(WIDTH, TALL)).clicked() { self.together_leave(false); }
    }

    fn together_room(&mut self, ui: &mut egui::Ui, open: &mut bool) {
        let Some(joined) = &self.together.room else { return };
        let (host, lost, people, me, rules) = (joined.host, joined.lost, joined.room.people(), joined.room.me(), joined.room.rules());
        let code = joined.room.shown_code().unwrap_or_default();
        let leader = people.iter().find(|p| p.host).map_or("Your friend", |p| p.name.as_str()).to_owned();
        let what = if host { "Everyone follows your player".to_owned() } else { format!("Everyone follows {leader}'s player") };
        dialog_title(ui, "Listening together", &what, open);
        if lost {
            let (r, _) = ui.allocate_exact_size(Vec2::new(WIDTH, 40.), egui::Sense::hover());
            ui.painter().rect_filled(r, radius::L, color::DANGER.gamma_multiply(0.16));
            ui.put(Rect::from_center_size(Pos2::new(r.left() + 24., r.center().y), Vec2::splat(16.)), egui::Spinner::new().size(16.).color(color::TEXT));
            theme::paint_line(ui.painter(), Pos2::new(r.left() + 44., r.center().y), Align2::LEFT_CENTER, "Connection lost. Getting you back in…", font(Type::BodyStrong), color::TEXT, r.width() - 56.);
            ui.add_space(space::M);
        }
        // The code, large enough to be read out to somebody.
        let (r, _) = ui.allocate_exact_size(Vec2::new(WIDTH, 116.), egui::Sense::hover());
        let accent = theme::accent(ui.ctx());
        ui.painter().rect_filled(r, radius::XL, theme::mix(color::RAISED, accent, 0.14));
        ui.painter().rect_stroke(r, radius::XL, Stroke::new(1_f32, theme::mix(color::RAISED, accent, 0.34)), egui::StrokeKind::Inside);
        let letters = Rect::from_center_size(Pos2::new(r.center().x, r.top() + 34.), Vec2::new(WIDTH - 32., 36.));
        let response = ui.interact(letters, egui::Id::new("together-letters"), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).tip("Copy the code");
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("Copy the code {code}")));
        buttons::focus_ring(ui, &response, letters, radius::M);
        spelled(ui.painter(), letters.center(), &code, icons::lerp(color::TEXT, Color32::WHITE, response.hovered() as u8 as f32));
        let copied = self.together.copied.is_some_and(|t| t.elapsed() < COPIED);
        if copied { ui.ctx().request_repaint_after(COPIED); }
        let (icon, label) = if copied { (Icon::Check, "Copied") } else { (Icon::Link, "Copy invitation") };
        let w = buttons::pill_width(ui, true, "Copy invitation", 38.);
        let place = Rect::from_center_size(Pos2::new(r.center().x, r.bottom() - 32.), Vec2::new(w, 38.));
        let copy = buttons::pill(&mut ui.new_child(egui::UiBuilder::new().id_salt("together-copy").max_rect(place).layout(Layout::left_to_right(Align::Center))), Some(icon), label, Kind::Primary, place.size()).clicked();
        if copy || response.clicked() { ui.ctx().copy_text(if copy { invitation(&code) } else { code.clone() }); self.together.copied = Some(Instant::now()); }
        ui.add_space(space::L);

        let mut remove = None;
        egui::ScrollArea::vertical().id_salt("together-people").max_height((ui.ctx().content_rect().height() - if host { 540. } else { 440. }).clamp(104., 260.)).auto_shrink([false, true]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.;
            for p in &people { if person_row(ui, p, p.id == me, host, accent) { remove = Some(p.id.clone()); } }
            if people.len() < 2 {
                let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 52.), egui::Sense::hover());
                ui.painter().circle_stroke(Pos2::new(r.left() + 20., r.center().y), 18., Stroke::new(1.5_f32, color::CONTROL));
                icons::paint(ui.painter(), Rect::from_center_size(Pos2::new(r.left() + 20., r.center().y), Vec2::splat(14.)), Icon::Plus, color::TEXT_3);
                theme::paint_line(ui.painter(), Pos2::new(r.left() + 52., r.center().y), Align2::LEFT_CENTER, "Send a friend the invitation to start", font(Type::Body), color::TEXT_2, r.width() - 60.);
            }
        });
        ui.add_space(space::S);
        divider(ui, "");
        ui.add_space(space::XS);
        if host {
            let mut new = rules;
            buttons::switch(ui, &mut new.shared, "Friends can change the music and the queue");
            buttons::switch(ui, &mut new.closed, "Let nobody else in");
            if new != rules {
                if let Some(j) = &self.together.room { j.room.set_rules(new); }
                self.together.kept().rules = Rules { closed: false, ..new };
                self.together.keep();
            }
        } else {
            ui.add_space(space::XS);
            note(ui, &if rules.shared { "What you play, skip or add happens for everyone. The volume is yours alone.".to_owned() } else { format!("Only {leader} changes the music. The volume is yours alone.") });
        }
        ui.add_space(space::M);
        let (mut leave, mut end) = (false, false);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space::S;
            let wide = Vec2::new((WIDTH - space::S) * 0.5, TALL);
            let others = people.iter().any(|p| p.id != me);
            if host && others {
                leave = buttons::pill(ui, Some(Icon::SignOut), "Leave", Kind::Secondary, wide).tip("The music goes on with a friend's player").clicked();
                end = buttons::pill(ui, None, "End for everyone", Kind::Ghost, wide).clicked();
            } else { leave = buttons::pill(ui, Some(Icon::SignOut), if host { "Close the room" } else { "Leave the room" }, Kind::Secondary, Vec2::new(WIDTH, TALL)).clicked(); }
        });
        if let Some(id) = remove { if let Some(j) = &self.together.room { j.room.remove(&id); } }
        if leave || end { self.together_leave(end); }
    }

    /// A room for a picture of the app, as the fixture tells it.
    pub(crate) fn together_fixture(&mut self, told: &serde_json::Value, ctx: &egui::Context) {
        if told.is_null() || self.together.kept.is_some() { return; }
        self.together.kept().name = told["name"].as_str().unwrap_or("Maya").into();
        self.together.open = told["open"].as_bool().unwrap_or(true);
        self.together.trouble = told["trouble"].as_str().unwrap_or_default().into();
        self.together.code = told["typed"].as_str().unwrap_or_default().into();
        if let Ok(people) = serde_json::from_value::<Vec<Person>>(told["people"].clone()) {
            let rules = serde_json::from_value(told["rules"].clone()).unwrap_or_default();
            self.together_picture_room(Room::picture(told["code"].as_str().unwrap_or("2F7K-Q9MD-X4TB"), people, rules), told["lost"].as_bool().unwrap_or(false));
        }
        ctx.request_repaint();
    }
}

fn note(ui: &mut egui::Ui, words: &str) { ui.add(egui::Label::new(text(words, Type::Caption)).wrap()); }
/// A line across, with a word in the middle of it.
fn divider(ui: &mut egui::Ui, word: &str) {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 18.), egui::Sense::hover());
    let words = ui.painter().layout_no_wrap(word.to_owned(), font(Type::Caption), color::TEXT_3);
    let gap = if word.is_empty() { 0. } else { words.size().x * 0.5 + space::M };
    for x in [egui::Rangef::new(r.left(), r.center().x - gap), egui::Rangef::new(r.center().x + gap, r.right())] { ui.painter().hline(x, r.center().y, Stroke::new(1_f32, color::STROKE_STRONG)); }
    ui.painter().galley(r.center() - words.size() * 0.5, words, color::TEXT_3);
}
/// The code, its letters set apart, in groups of four.
fn spelled(p: &egui::Painter, centre: Pos2, code: &str, tone: Color32) {
    const APART: f32 = 5.;
    const GAP: f32 = 18.;
    let letters: Vec<_> = code.chars().map(|c| (c != '-').then(|| p.layout_no_wrap(c.to_string(), egui::FontId::new(28., theme::strong()), tone))).collect();
    let wide = |g: &Option<std::sync::Arc<egui::Galley>>| g.as_ref().map_or(GAP, |g| g.size().x + APART);
    let mut x = centre.x - (letters.iter().map(wide).sum::<f32>() - APART) * 0.5;
    for g in letters {
        let w = wide(&g);
        match g {
            Some(g) => { p.galley(Pos2::new(x, centre.y - g.size().y * 0.5), g, tone); }
            None => { p.circle_filled(Pos2::new(x + (GAP - APART) * 0.5, centre.y), 2., tone.gamma_multiply(0.45)); }
        }
        x += w;
    }
}
/// Someone in the room, and how their player does. Says whether they are to be removed.
fn person_row(ui: &mut egui::Ui, p: &Person, me: bool, host: bool, accent: Color32) -> bool {
    let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 52.), egui::Sense::hover());
    let over = ui.rect_contains_pointer(r);
    let away = p.how == How::Away;
    let mut faint = ui.painter().clone();
    if away { faint.multiply_opacity(0.55); }
    buttons::avatar(&faint, Pos2::new(r.left() + 20., r.center().y), 38., &p.name, accent);
    let (words, tone) = match p.how {
        _ if p.host => ("Host", accent),
        How::Hearing => ("In step", color::TEXT_2),
        How::Loading => ("Loading the song…", color::TEXT_2),
        How::Without => ("Can't play this song", color::DANGER),
        How::Away => ("Connection lost", color::TEXT_3),
    };
    let x = r.left() + 52.;
    let room = r.right() - x - if host && !me { size::HIT + space::S } else { 0. };
    let name = if me { format!("{} (you)", p.name) } else { p.name.clone() };
    theme::paint_line(ui.painter(), Pos2::new(x, r.center().y - 1.), Align2::LEFT_BOTTOM, &name, font(Type::BodyStrong), if away { color::TEXT_2 } else { color::TEXT }, room);
    theme::paint_line(ui.painter(), Pos2::new(x, r.center().y + 2.), Align2::LEFT_TOP, words, font(Type::Label), tone, room);
    if !host || me { return false; }
    let mut at = ui.new_child(egui::UiBuilder::new().id_salt(("together-remove", &p.id)).max_rect(Rect::from_center_size(Pos2::new(r.right() - 20., r.center().y), Vec2::splat(size::HIT))).layout(Layout::left_to_right(Align::Center)));
    if !over { at.set_opacity(0.45); }
    icons::sized(&mut at, Icon::Close, &format!("Remove {}", p.name), false, size::HIT, 14.).clicked()
}
