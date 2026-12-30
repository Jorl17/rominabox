//! Contract shared by the console catalog and the authoring engine.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FirmwareAdapter {
    #[default]
    Named,
    Pcsx2,
    Dolphin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FirmwareSource {
    OpenPs2Bios,
}

/// The minimum is for the exported game. A fallback can supply a missing file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FirmwareRequirement {
    pub id: String,
    pub accepted_names: Vec<String>,
    pub minimum: usize,
    pub help: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub adapter: Option<FirmwareAdapter>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback: Option<FirmwareSource>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recommendation: Option<String>,
}
