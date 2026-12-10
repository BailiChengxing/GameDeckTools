use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DataRootSummary {
    pub root: String,
    pub config_path: String,
    pub scan_path: String,
    pub layout_version: Option<u64>,
    pub game_deck_running: bool,
    pub flash_count: usize,
    pub covered_count: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryGame {
    pub id: String,
    pub name: String,
    pub path: String,
    pub kind: String,
    pub has_cover: bool,
    pub has_icon: bool,
    pub cover_path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CoverCandidate {
    pub source: String,
    pub title: String,
    pub page_url: String,
    pub image_url: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedCover {
    pub image_path: String,
    pub config_path: String,
    pub source: String,
    pub image_url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HandlerCandidate {
    pub id: String,
    pub title: String,
    pub game_name: String,
    pub owner_name: String,
    pub verified: bool,
    pub download_count: u64,
    pub current_version: u64,
    pub package_id: String,
    pub page_url: String,
    pub cover_url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadedHandler {
    pub path: String,
    pub game_name: String,
    pub title: String,
    pub version: u64,
    pub verified: bool,
    pub page_url: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoFillCoverItem {
    pub game_name: String,
    pub filled: bool,
    pub reason: String,
    pub image_path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoFillCoverResult {
    pub total: usize,
    pub filled: usize,
    pub skipped: usize,
    pub items: Vec<AutoFillCoverItem>,
}
