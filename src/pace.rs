//! How often the window redraws when nothing asks for it: often enough for what is moving,
//! and hardly at all otherwise, since every redraw runs the full-window glass shader.
use std::time::Duration;

#[derive(Clone, Copy, Default)]
pub struct Pace {
    /// The Animations setting.
    pub animations: bool,
    pub playing: bool,
    pub focused: bool,
    pub minimized: bool,
    /// Something is loading or a colour is still easing.
    pub busy: bool,
}

impl Pace {
    /// Whether decoration (the drifting backdrop) moves: only beside music, in the window in use.
    pub fn drifts(&self) -> bool { self.animations && self.playing && self.focused && !self.minimized }
    /// The longest wait before the next redraw. Input, playback changes and finished downloads
    /// redraw at once whatever this says.
    pub fn interval(&self) -> Duration {
        Duration::from_millis(match self {
            Self { minimized: true, .. } => 1000,
            Self { busy: true, .. } => if self.animations { 33 } else { 100 },
            // The equalizer bars and the backdrop.
            p if p.drifts() => 50,
            // The position and progress bar.
            Self { playing: true, .. } => 250,
            _ => 1000,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn redraws_only_as_often_as_something_moves() {
        let ms = |p: Pace| p.interval().as_millis();
        let base = Pace { animations: true, focused: true, ..Default::default() };
        assert_eq!(ms(base), 1000, "idle, even with Animations on");
        assert_eq!(ms(Pace { playing: true, ..base }), 50);
        assert_eq!(ms(Pace { playing: true, focused: false, ..base }), 250);
        assert_eq!(ms(Pace { playing: true, animations: false, ..base }), 250);
        assert_eq!(ms(Pace { playing: true, busy: true, minimized: true, ..base }), 1000);
    }
}
