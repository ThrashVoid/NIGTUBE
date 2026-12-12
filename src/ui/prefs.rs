//! Layout choices from Settings, saved with the other preferences.
use serde_json::{json, Value};

/// When the now-playing panel on the right is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Rail {
    /// While something plays or is queued, in windows wide enough for it.
    #[default]
    Auto,
    /// Whenever the window is wide enough, even with nothing playing.
    Always,
    Hidden,
}

/// Whether the dock's destinations show text under their icons.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Labels {
    /// Labels in wide windows, icons only in narrow ones.
    #[default]
    Auto,
    Always,
    Never,
}

/// Size of album and playlist cards.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cards {
    Small,
    #[default]
    Medium,
    Large,
}

impl Cards {
    /// Multiplier on the minimum card width; the grid still fills the row exactly.
    pub fn scale(self) -> f32 {
        match self { Cards::Small => 0.78, Cards::Medium => 1., Cards::Large => 1.3 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LayoutPrefs {
    pub rail: Rail,
    pub labels: Labels,
    pub cards: Cards,
    pub volume_slider: bool,
}

impl Default for LayoutPrefs {
    fn default() -> Self {
        Self { rail: Rail::Auto, labels: Labels::Auto, cards: Cards::Medium, volume_slider: true }
    }
}

impl LayoutPrefs {
    pub fn from_json(v: &Value) -> Self {
        let d = Self::default();
        Self {
            rail: match v["rail"].as_str() { Some("always") => Rail::Always, Some("hidden") => Rail::Hidden, _ => d.rail },
            labels: match v["dock_labels"].as_str() { Some("always") => Labels::Always, Some("never") => Labels::Never, _ => d.labels },
            cards: match v["cards"].as_str() { Some("small") => Cards::Small, Some("large") => Cards::Large, _ => d.cards },
            volume_slider: v["volume_slider"].as_bool().unwrap_or(d.volume_slider),
        }
    }
    pub fn to_json(self) -> Value {
        json!({
            "rail": match self.rail { Rail::Auto => "auto", Rail::Always => "always", Rail::Hidden => "hidden" },
            "dock_labels": match self.labels { Labels::Auto => "auto", Labels::Always => "always", Labels::Never => "never" },
            "cards": match self.cards { Cards::Small => "small", Cards::Medium => "medium", Cards::Large => "large" },
            "volume_slider": self.volume_slider,
        })
    }
    /// Whether the now-playing panel is shown for a window `width` wide.
    pub fn show_rail(self, width: f32, has_session: bool) -> bool {
        match self.rail {
            Rail::Hidden => false,
            Rail::Always => width > 1140.,
            Rail::Auto => width > 1140. && has_session,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn layout_round_trips_and_defaults_survive_unknown_values() {
        let p = LayoutPrefs { rail: Rail::Hidden, labels: Labels::Never, cards: Cards::Large, volume_slider: false };
        assert_eq!(LayoutPrefs::from_json(&p.to_json()), p);
        assert_eq!(LayoutPrefs::from_json(&json!({"rail": "sideways"})), LayoutPrefs::default());
        assert_eq!(LayoutPrefs::from_json(&Value::Null), LayoutPrefs::default());
    }
    #[test]
    fn rail_rules() {
        let mut p = LayoutPrefs::default();
        assert!(!p.show_rail(1400., false));
        assert!(p.show_rail(1400., true));
        p.rail = Rail::Always;
        assert!(p.show_rail(1400., false));
        assert!(!p.show_rail(1000., true));
        p.rail = Rail::Hidden;
        assert!(!p.show_rail(1900., true));
    }
}
