//! The app's settings, saved as a small JSON file on the computer that runs
//! the app. Every screen (laptop, phone, tablet) reads the same settings
//! from it, so changing the tyre on one screen changes it on all of them.
//!
//! - Recordings: on or off, how old recordings are cleaned up, best laps.
//! - Tyres: which compound is fitted (GT7 does not say), and what the app
//!   learned about it from your fast laps.

use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// How old recordings are cleaned up.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Cleanup {
    /// Delete recordings older than `days`
    Days,
    /// Delete the oldest recordings once all of them pass `gb`
    Size,
    /// Never delete anything
    Never,
}

pub const DAY_CHOICES: [u32; 4] = [7, 14, 30, 90];
pub const GB_CHOICES: [u32; 4] = [1, 5, 10, 20];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Save a recording of every session
    pub record: bool,
    pub cleanup: Cleanup,
    pub days: u32,
    pub gb: u32,
    /// The fastest lap of each session is saved on its own and never cleaned up
    pub keep_best: bool,
    /// The app version for which the driver last saw the setup questions.
    /// Empty = never: the setup shows on first launch and after each update.
    pub setup_seen: String,
    /// Tyre compound code like "RM" (Racing Medium), or "" for "not sure"
    pub compound: String,
    /// Average tyre temperature of your recent fast laps, per compound
    pub learned: BTreeMap<String, Vec<f64>>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            record: true,
            cleanup: Cleanup::Days,
            days: 30,
            gb: 10,
            keep_best: true,
            setup_seen: String::new(),
            compound: String::new(),
            learned: BTreeMap::new(),
        }
    }
}

impl Settings {
    /// Reads the settings file. A missing or damaged file gives the defaults.
    pub fn load(path: &Path) -> Settings {
        std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice::<Settings>(&b).ok())
            .map(Settings::checked)
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(tmp, path)
    }

    /// Puts any value that is not one of the choices back to its default.
    pub fn checked(mut self) -> Settings {
        let d = Settings::default();
        if !DAY_CHOICES.contains(&self.days) {
            self.days = d.days;
        }
        if !GB_CHOICES.contains(&self.gb) {
            self.gb = d.gb;
        }
        if !self.compound.is_empty() && compound(&self.compound).is_none() {
            self.compound.clear();
        }
        self.learned.retain(|k, v| {
            v.retain(|t| t.is_finite());
            compound(k).is_some() && !v.is_empty()
        });
        self
    }

    /// The tyre window to color the tyres with, for the chosen compound.
    pub fn tyre_window(&self) -> TyreWindow {
        TyreWindow::for_compound(&self.compound, self.learned.get(&self.compound))
    }

    /// Remembers one fast lap's average tyre temperature for the chosen compound.
    pub fn learn(&mut self, lap_avg_temp: f64) {
        if self.compound.is_empty() || !lap_avg_temp.is_finite() {
            return;
        }
        let list = self.learned.entry(self.compound.clone()).or_default();
        list.push((lap_avg_temp * 10.0).round() / 10.0);
        if list.len() > LEARN_LAPS {
            list.remove(0);
        }
    }
}

// ---------- tyres ----------

/// A tyre compound and its usual working window in °C (where it grips best).
///
/// GT7 does not publish these numbers. They are starting points from what the
/// telemetry usually shows: harder and racing tyres like more heat, wet tyres
/// work cooler. The app then adjusts them to your driving (see `TyreWindow`).
pub struct Compound {
    pub code: &'static str,
    pub name: &'static str,
    pub group: &'static str,
    pub low: f64,
    pub high: f64,
}

pub const COMPOUNDS: &[Compound] = &[
    Compound {
        code: "CH",
        name: "Comfort Hard",
        group: "Comfort",
        low: 50.0,
        high: 80.0,
    },
    Compound {
        code: "CM",
        name: "Comfort Medium",
        group: "Comfort",
        low: 50.0,
        high: 80.0,
    },
    Compound {
        code: "CS",
        name: "Comfort Soft",
        group: "Comfort",
        low: 55.0,
        high: 85.0,
    },
    Compound {
        code: "SH",
        name: "Sports Hard",
        group: "Sports",
        low: 60.0,
        high: 90.0,
    },
    Compound {
        code: "SM",
        name: "Sports Medium",
        group: "Sports",
        low: 60.0,
        high: 90.0,
    },
    Compound {
        code: "SS",
        name: "Sports Soft",
        group: "Sports",
        low: 65.0,
        high: 95.0,
    },
    Compound {
        code: "RH",
        name: "Racing Hard",
        group: "Racing",
        low: 75.0,
        high: 100.0,
    },
    Compound {
        code: "RM",
        name: "Racing Medium",
        group: "Racing",
        low: 70.0,
        high: 100.0,
    },
    Compound {
        code: "RS",
        name: "Racing Soft",
        group: "Racing",
        low: 70.0,
        high: 95.0,
    },
    Compound {
        code: "IM",
        name: "Intermediate",
        group: "Wet",
        low: 45.0,
        high: 75.0,
    },
    Compound {
        code: "W",
        name: "Heavy Wet",
        group: "Wet",
        low: 35.0,
        high: 65.0,
    },
];

/// "Not sure" uses the window that fits all tyres (what the app always used).
const ANY: (f64, f64) = (65.0, 95.0);

pub fn compound(code: &str) -> Option<&'static Compound> {
    COMPOUNDS.iter().find(|c| c.code == code)
}

/// Fast laps the app remembers per compound.
pub const LEARN_LAPS: usize = 10;
/// Fast laps needed before the window moves all the way.
pub const LEARN_FULL: usize = 5;
/// The most the window can move from its starting point, in °C.
pub const LEARN_MAX_SHIFT: f64 = 8.0;

/// The window the screens use. Below `low` the tyre is cold, between `low`
/// and `high` it works, above `high` it is getting hot.
///
/// Learning, in plain words: on your fast laps (within 1 % of your best),
/// your tyres were working well, so their temperature on those laps tells us
/// where this compound works for you, on your car and your driving. The
/// window slides toward that temperature: a little after one lap, fully
/// after 5 laps, and never more than 8 °C from the starting point. Its width
/// stays the same.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TyreWindow {
    pub compound: String,
    pub name: String,
    pub low: f64,
    pub high: f64,
    /// Starting point before learning
    pub base_low: f64,
    pub base_high: f64,
    /// Fast laps learned from, and how far the window moved (°C)
    pub learned_laps: usize,
    pub shift: f64,
}

impl TyreWindow {
    pub fn for_compound(code: &str, learned: Option<&Vec<f64>>) -> TyreWindow {
        let (name, (low, high)) = match compound(code) {
            Some(c) => (c.name.to_string(), (c.low, c.high)),
            None => ("Not sure".to_string(), ANY),
        };
        let laps = learned
            .filter(|_| compound(code).is_some())
            .map_or(&[][..], |v| &v[..]);
        let mut shift = 0.0;
        if !laps.is_empty() {
            let avg = laps.iter().sum::<f64>() / laps.len() as f64;
            let middle = (low + high) / 2.0;
            let weight = (laps.len() as f64 / LEARN_FULL as f64).min(1.0);
            shift = ((avg - middle) * weight).clamp(-LEARN_MAX_SHIFT, LEARN_MAX_SHIFT);
            shift = (shift * 2.0).round() / 2.0; // half degrees, so it does not flicker
        }
        TyreWindow {
            compound: if compound(code).is_some() {
                code.to_string()
            } else {
                String::new()
            },
            name,
            low: low + shift,
            high: high + shift,
            base_low: low,
            base_high: high,
            learned_laps: laps.len(),
            shift,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_bad_values() {
        let s = Settings::default();
        assert!(s.record && s.keep_best && s.cleanup == Cleanup::Days && s.days == 30);
        let s: Settings =
            serde_json::from_str(r#"{"days": 3, "compound": "XX", "cleanup": "size"}"#).unwrap();
        let s = s.checked();
        assert_eq!(
            (s.days, s.compound.as_str(), s.cleanup),
            (30, "", Cleanup::Size)
        );
    }

    #[test]
    fn window_learns_within_limits() {
        let mut s = Settings {
            compound: "RM".into(),
            ..Default::default()
        };
        let w = s.tyre_window();
        assert_eq!((w.low, w.high, w.learned_laps), (70.0, 100.0, 0));
        // One lap at 95 °C: middle is 85, so +10 * 1/5 = +2
        s.learn(95.0);
        assert_eq!(s.tyre_window().shift, 2.0);
        // Many hot laps: capped at +8
        for _ in 0..20 {
            s.learn(120.0);
        }
        let w = s.tyre_window();
        assert_eq!(
            (w.learned_laps, w.shift, w.low, w.high),
            (LEARN_LAPS, 8.0, 78.0, 108.0)
        );
        // Learning is kept per compound
        s.compound = "SS".into();
        assert_eq!(s.tyre_window().shift, 0.0);
        // "Not sure" never learns
        s.compound.clear();
        s.learn(120.0);
        assert_eq!(s.tyre_window().low, 65.0);
        assert_eq!(s.learned.len(), 1);
    }

    #[test]
    fn save_and_load() {
        let path =
            std::env::temp_dir().join(format!("manzanitos-settings-{}.json", std::process::id()));
        let mut s = Settings {
            compound: "SM".into(),
            days: 7,
            ..Default::default()
        };
        s.learn(80.0);
        s.save(&path).unwrap();
        let back = Settings::load(&path);
        std::fs::remove_file(&path).ok();
        assert_eq!(back, s);
        assert_eq!(
            Settings::load(Path::new("/no/such/file.json")),
            Settings::default()
        );
    }
}
