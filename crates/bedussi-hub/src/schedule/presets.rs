//! Base presets and what a profile asks of the Base (PRD 5.5).
//!
//! The Base is shared, so its presets belong to the bed, as in BedussiKit
//! (`BasePreset`, `HubSnapshot.presets`). Each profile's `base`
//! (BedussiKit's `BaseAutomation`) names the preset to move to at its
//! bedtime and whether to go flat once its alarm is over. The last bedtime
//! wins (ios/NOTES.md, Decisions).

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::base::{MAX_FEET, MAX_HEAD};

pub const MAX_PRESETS: usize = 16;

/// A saved Base position, in the Eight Sleep app's units. Fields the hub
/// does not use are kept as the app sent them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BasePreset {
    pub id: String,
    pub name: String,
    pub head: f64,
    pub feet: f64,
    /// An SF Symbol; the app picks one from the name when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub symbol: Option<String>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl BasePreset {
    fn new(id: &str, name: &str, head: f64, feet: f64, symbol: &str) -> BasePreset {
        BasePreset {
            id: id.into(),
            name: name.into(),
            head,
            feet,
            symbol: Some(symbol.into()),
            extra: Map::new(),
        }
    }

    /// Clamps what the app sent to what the hub accepts.
    pub(super) fn checked(mut self) -> Result<BasePreset, String> {
        self.name = self.name.trim().to_owned();
        if self.name.is_empty() || self.name.chars().count() > 64 {
            return Err("a preset needs a name of 1 to 64 characters".into());
        }
        if self.id.is_empty() || self.id.len() > 64 {
            return Err("a preset needs an id".into());
        }
        if !self.head.is_finite() || !self.feet.is_finite() {
            return Err("head and feet must be numbers".into());
        }
        self.head = self.head.clamp(0.0, MAX_HEAD);
        self.feet = self.feet.clamp(0.0, MAX_FEET);
        Ok(self)
    }
}

/// The presets a bed starts with: BedussiKit's `BasePreset.builtIn`, with
/// the same fixed ids, so a profile saved against the app's built-ins
/// finds its preset on the hub.
#[must_use]
pub fn built_in() -> Vec<BasePreset> {
    vec![
        BasePreset::new("BED00000-0000-4000-8000-000000000001", "Flat", 0.0, 0.0, "bed.double.fill"),
        BasePreset::new("BED00000-0000-4000-8000-000000000002", "Sleep", 8.0, 4.0, "moon.fill"),
        BasePreset::new("BED00000-0000-4000-8000-000000000003", "Relax", 25.0, 20.0, "sofa.fill"),
        BasePreset::new("BED00000-0000-4000-8000-000000000004", "Read", 45.0, 10.0, "book.fill"),
    ]
}

/// A profile's `base`: BedussiKit's `BaseAutomation`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BaseAutomation {
    #[serde(default)]
    pub moves_at_bedtime: bool,
    #[serde(default, rename = "bedtimePresetID", skip_serializing_if = "Option::is_none")]
    pub bedtime_preset_id: Option<String>,
    #[serde(default)]
    pub flat_after_alarm: bool,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Why the schedule moves the Base.
#[derive(Debug, Clone, PartialEq)]
pub enum Reason {
    /// A profile's bedtime, to its preset (profile, preset names).
    Bedtime { profile: String, preset: String },
    /// A profile's alarm is over.
    AfterAlarm { profile: String },
}

/// A move the schedule wants, taken by `Scheduler::take_base_move`.
#[derive(Debug, Clone, PartialEq)]
pub struct BaseMove {
    pub(super) profile_id: String,
    pub head: f64,
    pub feet: f64,
    pub reason: Reason,
}
