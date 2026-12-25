use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_sec: u64,
    pub thumbnail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Playlist {
    pub id: String,
    pub name: String,
    pub description: String,
    pub thumbnail: String,
    pub track_count: usize,
    pub is_local: bool,
    pub source_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeCard {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub thumbnail: String,
    pub kind: String, // "track" | "playlist" | "album"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeSection {
    pub title: String,
    pub items: Vec<HomeCard>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResults {
    pub tracks: Vec<Track>,
    pub playlists: Vec<HomeCard>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamInfo {
    pub video_id: String,
    pub stream_url: String,
    pub mime_type: String,
    pub bitrate: u64,
    pub content_length: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsResult {
    pub synced: Option<String>,
    pub plain: Option<String>,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub bg_color: String,
    pub accent_color: String,
    pub audio_quality: String,     // "low" | "normal" | "high"
    pub data_saver: bool,          // smaller thumbnails + lower bitrate preference
    pub discord_rpc: bool,
    pub minimize_to_tray: bool,
    pub auto_start: bool,
    pub auto_update_check: bool,
    pub volume: f64,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            bg_color: "#0A0B0D".to_string(),
            accent_color: "#C9A227".to_string(),
            audio_quality: "normal".to_string(),
            data_saver: true,
            discord_rpc: true,
            minimize_to_tray: true,
            auto_start: false,
            auto_update_check: true,
            volume: 0.8,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PlayerState {
    pub current_track: Option<Track>,
    pub is_playing: bool,
    pub position_sec: f64,
    pub duration_sec: f64,
    pub volume: f64,
    pub shuffle: bool,
    pub repeat: String, // "off" | "all" | "one"
    pub queue: Vec<Track>,
    pub queue_index: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceLinkInfo {
    pub url: String,
    pub ip: String,
    pub port: u16,
    pub qr_svg: String,
    pub connected_clients: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResult {
    pub has_update: bool,
    pub current_version: String,
    pub latest_version: String,
    pub release_url: String,
    pub notes: String,
}
