//! Presets expand to ordinary project choices. Only the controls in a
//! preset are replaced. Other picture controls return to their defaults.
use super::{Profile, Setting};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Clone, Serialize)]
pub struct Preset {
    pub(super) name: &'static str,
    description: &'static str,
    pub(super) choices: BTreeMap<Setting, &'static str>,
}

impl Profile {
    /// Resolve recipes after intersecting the selected targets' controls.
    pub(super) fn quality(&self) -> Vec<Preset> {
        let Some(scales) = self.scales else {
            return vec![];
        };
        let control = |key| self.controls.iter().find(|c| c.key == key);
        let Some(resolution) = control(Setting::Resolution) else {
            return vec![];
        };
        let filtering = control(Setting::Anisotropy);
        let levels = [
            ("Original", "Uses the game’s original resolution.", "off"),
            (
                "Light",
                "Draws 4 times as many pixels as the original.",
                "2",
            ),
            (
                "Medium",
                "Draws 9 times as many pixels as the original.",
                "4",
            ),
            (
                "High",
                "Draws 16 times as many pixels as the original.",
                "8",
            ),
            (
                "Ultra",
                "Draws 36 times as many pixels as the original. Needs a powerful graphics card.",
                "16",
            ),
        ];
        levels
            .into_iter()
            .zip(scales)
            .filter_map(|((name, description, amount), scale)| {
                if !resolution.choices.iter().any(|(v, _)| *v == scale) {
                    return None;
                }
                let mut choices = BTreeMap::from([(Setting::Resolution, scale)]);
                if let Some(filter) = filtering {
                    let id = if amount == "off" {
                        filter.choices.first()?.0
                    } else {
                        amount
                    };
                    if !filter.choices.iter().any(|(v, _)| *v == id) {
                        return None;
                    }
                    choices.insert(Setting::Anisotropy, id);
                }
                Some(Preset {
                    name,
                    description,
                    choices,
                })
            })
            .collect()
    }
}
