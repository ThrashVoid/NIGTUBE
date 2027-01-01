//! The phone remote: its part of Settings, what phones are told, and doing what they ask.
use crate::buttons::{self, Kind};
use crate::remote::{self, Ask, Command};
use crate::theme::{self, color, radius, size, space, text, Type};
use crate::{lyrics, native, presentation, spotify, SkewPlay};
use eframe::egui::{self, Color32, Pos2, Rect, Vec2};
use serde_json::json;

/// What phones were last told, so that only changes are.
#[derive(Default)]
pub(crate) struct Told { queue: Option<u64>, words: Option<String>, error: String }

const QR: f32 = 168.;

impl SkewPlay {
    /// Tells paired phones about the song, the queue and the lyrics, when there is something new.
    pub(crate) fn tell_phones(&mut self) {
        if !remote::on() { self.remote = Told { error: std::mem::take(&mut self.remote.error), ..Default::default() }; return; }
        let queue = self.queue.fingerprint();
        if self.remote.queue != Some(queue) {
            self.remote.queue = Some(queue);
            let current = self.queue.current().is_some();
            let mut songs = self.queue.ahead();
            songs.truncate(200);
            remote::tell_queue(&songs, current);
        }
        let s = &self.snapshot;
        let song = s.pending.as_ref().or(s.current.as_ref());
        let words = self.lyrics.as_ref().filter(|_| song.is_some_and(|t| t.id == self.lyrics_key));
        let key = format!("{} {} {:?} {}", self.lyrics_key, self.lyrics_loading, words.map(|l| (l.synced, l.instrumental, l.lines.len(), l.plain.len(), l.lines.first().map(|f| f.time.to_bits()))), self.censor);
        if self.remote.words.as_ref() != Some(&key) {
            self.remote.words = Some(key);
            remote::tell_words(json!({
                "loading": self.lyrics_loading, "instrumental": words.is_some_and(|l| l.instrumental),
                "lines": words.filter(|l| l.synced).map(|l| l.lines.iter().map(|l| json!([l.time, l.text])).collect::<Vec<_>>()).unwrap_or_default(),
                "plain": words.filter(|l| !l.synced).map_or("", |l| &l.plain),
            }));
        }
        let css = |c: Color32| format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b());
        let now = song.map(|t| {
            let (title, _) = lyrics::clean(t);
            remote::Now { id: t.id.clone(), title, artist: presentation::artist(t), cover: remote::cover(&t.image), liked: self.can_like(t).then(|| self.liked.get(&t.id).copied().unwrap_or(false)), ..Default::default() }
        }).unwrap_or_default();
        let on_its_way = s.preparing || s.pending.is_some();
        remote::tell(remote::Now {
            playing: s.playing && !s.finished || on_its_way,
            waiting: s.waiting || on_its_way,
            duration: if on_its_way { song.map_or(0., presentation::seconds) } else { s.duration },
            speed: s.speed(),
            volume: crate::audio::volume_percent(s.volume) as f32,
            shuffle: self.queue.shuffle,
            repeat: remote::repeat(self.queue.repeat),
            shift: self.lyrics_offset - self.sound_delay() as f64 / 1000. * s.speed() as f64,
            accent: css(theme::accent_from(self.target_accent)),
            stage: css(theme::stage_from(self.target_accent)),
            ..now
        }, if on_its_way { 0. } else { self.position() }, self.clean, song.is_some_and(crate::Track::is_spotify) && spotify::auth::signed_in());
    }
    /// Whether an account is there to like this song.
    fn can_like(&self, track: &crate::Track) -> bool {
        if track.is_spotify() { spotify::auth::signed_in() } else { self.library && crate::downloadable(track) }
    }

    /// Does what a phone asks for, and tells it how that went.
    pub(crate) fn remote_asks(&mut self, Ask(command, answer): Ask) {
        let _ = answer.send(self.remote_does(command));
    }
    fn remote_does(&mut self, command: Command) -> Result<(), String> {
        let refused = |t: &crate::Track| format!("“{}” is marked explicit, and SkewPlay's settings leave those out.", lyrics::clean(t).0);
        match command {
            Command::Play(on) => match self.snapshot.current.clone() {
                Some(t) if on && !self.allowed(&t) => return Err(refused(&t)),
                Some(_) => self.set_playing(on),
                None if on && self.queue.current().is_some() => { let at = self.queue.cursor.unwrap_or(0); self.play_queued(at); }
                None if on => match self.featured() { Some(t) => self.play_selection(t), None => return Err("Nothing to play yet. Search for a song.".into()) },
                None => {}
            },
            Command::Next => self.skip(1),
            Command::Previous => { self.snapshot.position = self.position(); self.skip(-1) }
            Command::Seek(to) => self.seek(to),
            Command::Line(time) => self.seek_to_words(time),
            Command::Volume(percent) => self.set_volume_percent(percent),
            Command::Shuffle(on) => if self.queue.shuffle != on { self.toggle_shuffle() },
            Command::Repeat(_) if self.hosts_own("order") => {}
            Command::Repeat(repeat) => { self.queue.repeat = repeat; native::warm(self.queue.upcoming()); }
            Command::Like(on) => {
                let Some(t) = self.snapshot.current.clone().filter(|t| self.can_like(t)) else { return Err("Sign in on the PC to like songs.".into()) };
                if self.liked.get(&t.id).copied().unwrap_or(false) != on { self.toggle_like(t); }
            }
            Command::Queued(id) => match self.queue.tracks.iter().position(|t| t.id == id) {
                Some(at) if !self.allowed(&self.queue.tracks[at]) => return Err(refused(&self.queue.tracks[at])),
                Some(at) => self.play_queued(at),
                None => return Err("That song isn't in the queue any more.".into()),
            },
            Command::Song(track, mut among) => {
                if !self.allowed(&track) { return Err(refused(&track)); }
                if self.asks_song(&track) { return Ok(()); }
                among.retain(|t| self.allowed(t) && t.is_spotify() == track.is_spotify());
                self.queue.play_from(among, &track);
                self.auto_started = false;
                self.failures = 0;
                self.start(track);
            }
            Command::Add(track) => {
                if !self.allowed(&track) { return Err(refused(&track)); }
                if self.queue_refuses(&track) { return Err("Spotify's songs and other music can't share a queue.".into()); }
                self.queue_add(track, false);
            }
            Command::Paired(name) => self.show_notice(&format!("Paired with your {name}. Settings lists the phones that can control SkewPlay."), None),
        }
        Ok(())
    }

    /// Settings: the switch, the way in, and the phones that were let in.
    pub(crate) fn remote_section(&mut self, ui: &mut egui::Ui) {
        // Pictures of Settings show it open, with nothing behind it.
        let preview = self.preview_path.is_some();
        let mut on = remote::on() || preview;
        if buttons::switch(ui, &mut on, "Control SkewPlay from your phone").changed() && !preview { self.remote.error = remote::set(on).err().unwrap_or_default(); }
        note(ui, "Opens a remote in your phone's browser: what plays, lyrics, the queue and search. It works only on your home network, and nothing has to be installed.");
        if !self.remote.error.is_empty() { ui.add(egui::Label::new(text(self.remote.error.clone(), Type::Caption).color(color::DANGER)).wrap()); }
        let door = if preview { Some(remote::Door { addresses: vec!["http://192.168.1.20:47860".into()], code: "481502".into() }) } else { remote::door() };
        let Some(door) = door else { return };
        // The code goes when Settings does, so it has to be seen to be shown.
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(2));
        ui.add_space(space::L);
        let Some(address) = door.addresses.first() else {
            note(ui, "This PC isn't on a home network right now. Connect it to the same Wi-Fi as your phone.");
            return;
        };
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = space::XL;
            qr(ui, &format!("{address}/#{}", door.code));
            ui.vertical(|ui| {
                ui.add_space(space::S);
                ui.label(text("Scan this with your phone's camera", Type::BodyStrong));
                note(ui, "The phone has to be on the same Wi-Fi as this PC.");
                ui.add_space(space::L);
                note(ui, "Or open this address in the phone's browser and type the code:");
                ui.add_space(space::XS);
                ui.add(egui::Label::new(text(address, Type::BodyStrong)).selectable(true));
                ui.add_space(space::XS);
                ui.label(text(format!("{} {}", &door.code[..3], &door.code[3..]), Type::Title).color(theme::accent(ui.ctx())));
            });
        });
        ui.add_space(space::M);
        buttons::disclosure(ui, ui.id().with("remote-help"), "The page doesn't open", |ui| {
            note(ui, "Windows asks once whether SkewPlay may use the network: choose Allow. If that was declined, or the page still doesn't open, open Windows Security, Firewall & network protection, Allow an app through firewall, and tick SkewPlay for the kind of network you are on, private or public.");
            note(ui, "Guest Wi-Fi often keeps devices apart, and a VPN on the phone or the PC can too.");
            if door.addresses.len() > 1 { note(ui, &format!("This PC has other addresses as well: {}", door.addresses[1..].join(", "))); }
        });
        let phones = if preview { vec![remote::Listed { name: "iPhone".into(), key: String::new(), here: true }, remote::Listed { name: "Android phone".into(), key: "a".into(), here: false }] } else { remote::phones() };
        if phones.is_empty() { return; }
        ui.add_space(space::M);
        ui.label(text("Paired phones", Type::BodyStrong));
        for phone in phones {
            ui.push_id(&phone.key, |ui| ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = space::M;
                let (dot, _) = ui.allocate_exact_size(Vec2::new(8., size::HIT), egui::Sense::hover());
                ui.painter().circle_filled(dot.center(), 4., if phone.here { theme::accent(ui.ctx()) } else { color::TEXT_3 });
                ui.label(text(&phone.name, Type::Body));
                ui.label(text(if phone.here { "Connected" } else { "Not connected" }, Type::Caption));
                if buttons::pill(ui, None, "Remove", Kind::Ghost, Vec2::new(0., size::HIT)).clicked() { remote::forget(&phone.key); }
            }));
        }
    }
}

/// A QR code, dark on white with the quiet edge that cameras look for.
fn qr(ui: &mut egui::Ui, words: &str) {
    let (r, response) = ui.allocate_exact_size(Vec2::splat(QR), egui::Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Image, true, "QR code that opens the phone remote"));
    let Ok(code) = qrcodegen::QrCode::encode_text(words, qrcodegen::QrCodeEcc::Medium) else { return };
    // Whole pixels, so that no light shows between the squares.
    let scale = ui.ctx().pixels_per_point();
    let step = (QR * scale / (code.size() + 8) as f32).floor() / scale;
    let start = ((r.center() - Vec2::splat(step * code.size() as f32 * 0.5)).to_vec2() * scale).round() / scale;
    ui.painter().rect_filled(r, radius::M, Color32::WHITE);
    let mut mesh = egui::Mesh::default();
    for y in 0..code.size() {
        for x in 0..code.size() {
            if code.get_module(x, y) { mesh.add_colored_rect(Rect::from_min_size(Pos2::ZERO + start + Vec2::new(x as f32, y as f32) * step, Vec2::splat(step)), Color32::from_rgb(14, 12, 16)); }
        }
    }
    ui.painter().add(egui::Shape::mesh(mesh));
}
fn note(ui: &mut egui::Ui, words: &str) {
    ui.add_space(space::XXS);
    ui.add(egui::Label::new(text(words, Type::Caption)).wrap());
}
