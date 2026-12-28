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
    #[serde(default)]
    pub artist_id: Option<String>,
    #[serde(default)]
    pub album_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadedTrack {
    pub track: Track,
    pub file_path: String,
    pub file_size: u64,
    pub downloaded_at: i64,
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
    pub kind: String, // "track" | "playlist" | "album" | "artist"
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
    pub top_track: Option<Track>,
    pub top_artist: Option<HomeCard>,
    pub tracks: Vec<Track>,
    pub artists: Vec<HomeCard>,
    pub albums: Vec<HomeCard>,
    pub playlists: Vec<HomeCard>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistProfile {
    pub id: String,
    pub name: String,
    pub description: String,
    pub subscribers: String,
    pub thumbnail: String,
    pub top_tracks: Vec<Track>,
    pub albums: Vec<HomeCard>,
    pub singles: Vec<HomeCard>,
    pub related_artists: Vec<HomeCard>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteCollection {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub year: String,
    pub thumbnail: String,
    pub kind: String, // "album" | "playlist"
    pub artist_name: Option<String>,
    pub artist_id: Option<String>,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamInfo {
    pub video_id: String,
    pub stream_url: String,
    pub mime_type: String,
    pub user_agent: String,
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
    pub audio_quality: String,
    pub data_saver: bool,
    pub discord_rpc: bool,
    pub minimize_to_tray: bool,
    pub auto_start: bool,
    pub auto_update_check: bool,
    pub volume: f64,
    #[serde(default)]
    pub eq_enabled: bool,
    #[serde(default = "default_eq_preset")]
    pub eq_preset: String,
    #[serde(default = "default_eq_bands")]
    pub eq_bands: [f64; 5],
    #[serde(default)]
    pub device_name: String,
    #[serde(default)]
    pub profile_name: String,
    #[serde(default)]
    pub profile_avatar: String,
    #[serde(default = "default_true")]
    pub autoplay_radio: bool,
}

fn default_true() -> bool {
    true
}

fn default_eq_preset() -> String {
    "flat".to_string()
}

fn default_eq_bands() -> [f64; 5] {
    [0.0, 0.0, 0.0, 0.0, 0.0]
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            bg_color: "#050608".to_string(),
            accent_color: "#D4AF37".to_string(),
            audio_quality: "normal".to_string(),
            data_saver: true,
            discord_rpc: true,
            minimize_to_tray: true,
            auto_start: false,
            auto_update_check: true,
            volume: 0.8,
            eq_enabled: false,
            eq_preset: default_eq_preset(),
            eq_bands: default_eq_bands(),
            device_name: String::new(),
            profile_name: String::new(),
            profile_avatar: String::new(),
            autoplay_radio: true,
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
    pub repeat: String,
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
pub struct ConnectDevice {
    pub id: String,
    pub name: String,
    pub platform: String,
    pub ip: String,
    pub port: u16,
    pub connected: bool,
    pub is_playing: bool,
    pub current_track: Option<Track>,
    pub position_sec: f64,
    pub duration_sec: f64,
    pub volume: f64,
    pub last_seen: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectStatus {
    pub self_id: String,
    pub self_name: String,
    pub self_platform: String,
    pub self_ip: String,
    pub self_port: u16,
    pub qr_svg: String,
    pub peers: Vec<ConnectDevice>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncLikedItem {
    pub track: Track,
    pub updated_at: i64,
    pub deleted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncPlaylistItem {
    pub id: String,
    pub name: String,
    pub description: String,
    pub thumbnail: String,
    pub source_url: Option<String>,
    pub updated_at: i64,
    pub deleted: bool,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LibrarySyncPayload {
    pub liked: Vec<SyncLikedItem>,
    pub playlists: Vec<SyncPlaylistItem>,
    pub history: Vec<(Track, i64)>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfilePlaylistPreview {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub thumbnail: String,
    pub url: String,
    pub track_count: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileImportPreview {
    pub source: String, // "youtube" | "spotify"
    pub profile_name: String,
    pub playlists: Vec<ProfilePlaylistPreview>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportProgress {
    pub current: usize,
    pub total: usize,
    pub stage: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistStat {
    pub artist: String,
    pub play_count: u64,
    pub total_sec: u64,
    pub thumbnail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackStat {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub thumbnail: String,
    pub play_count: u64,
    pub total_sec: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListeningStats {
    pub period: String,
    pub total_sec: u64,
    pub total_plays: u64,
    pub unique_artists: u64,
    pub unique_tracks: u64,
    pub peak_hour: Option<u32>,
    pub top_artists: Vec<ArtistStat>,
    pub top_tracks: Vec<TrackStat>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResult {
    pub has_update: bool,
    pub current_version: String,
    pub latest_version: String,
    pub release_url: String,
    pub download_url: Option<String>,
    pub notes: String,
}
