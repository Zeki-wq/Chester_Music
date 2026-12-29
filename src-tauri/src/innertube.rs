use crate::models::{
    ArtistProfile, HomeCard, HomeSection, LyricsResult, ProfileImportPreview,
    ProfilePlaylistPreview, RemoteCollection, SearchResults, StreamInfo, Track,
};
use regex::Regex;
use reqwest::Client;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use tokio::sync::RwLock;

#[derive(Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemoteClientDef {
    client_name: String,
    client_version: String,
    x_client_name: String,
    user_agent: String,
    #[serde(default)]
    device_make: Option<String>,
    #[serde(default)]
    device_model: Option<String>,
    #[serde(default)]
    os_name: Option<String>,
    #[serde(default)]
    os_version: Option<String>,
    #[serde(default)]
    android_sdk_version: Option<u32>,
}

#[derive(Clone, serde::Deserialize)]
struct RemoteEngineConfig {
    clients: Vec<RemoteClientDef>,
}

#[derive(Clone)]
pub struct InnerTube {
    client: Client,
    stream_client: Client,
    stream_cache: Arc<RwLock<HashMap<String, (StreamInfo, i64)>>>,
    visitor_data: Arc<RwLock<(String, i64)>>,
    remote_clients: Arc<RwLock<(Vec<RemoteClientDef>, i64)>>,
}

impl InnerTube {
    pub fn new() -> Self {
        let client = Client::builder()
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")
            .gzip(true)
            .brotli(true)
            .timeout(std::time::Duration::from_secs(15))
            .build()
            .expect("HTTP client init failed");

        let stream_client = Client::builder()
            .connect_timeout(std::time::Duration::from_secs(10))
            .read_timeout(std::time::Duration::from_secs(20))
            .pool_idle_timeout(std::time::Duration::from_secs(60))
            .build()
            .expect("Stream HTTP client init failed");

        Self {
            client,
            stream_client,
            stream_cache: Arc::new(RwLock::new(HashMap::new())),
            visitor_data: Arc::new(RwLock::new((String::new(), 0))),
            remote_clients: Arc::new(RwLock::new((Self::default_clients(), 0))),
        }
    }

    fn default_clients() -> Vec<RemoteClientDef> {
        vec![
            RemoteClientDef {
                client_name: "VISIONOS".to_string(),
                client_version: "1.02".to_string(),
                x_client_name: "101".to_string(),
                user_agent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15".to_string(),
                device_make: Some("Apple".to_string()),
                device_model: Some("RealityDevice17,1".to_string()),
                os_name: Some("visionOS".to_string()),
                os_version: Some("26.5.23O471".to_string()),
                android_sdk_version: None,
            },
            RemoteClientDef {
                client_name: "IOS".to_string(),
                client_version: "20.10.4".to_string(),
                x_client_name: "5".to_string(),
                user_agent: "com.google.ios.youtube/20.10.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)".to_string(),
                device_make: Some("Apple".to_string()),
                device_model: Some("iPhone16,2".to_string()),
                os_name: Some("iPhone".to_string()),
                os_version: Some("18.3.2.22D82".to_string()),
                android_sdk_version: None,
            },
            RemoteClientDef {
                client_name: "ANDROID".to_string(),
                client_version: "20.10.38".to_string(),
                x_client_name: "3".to_string(),
                user_agent: "com.google.android.youtube/20.10.38 (Linux; U; Android 11) gzip".to_string(),
                device_make: None,
                device_model: None,
                os_name: None,
                os_version: None,
                android_sdk_version: Some(30),
            },
        ]
    }

    async fn get_active_clients(&self) -> Vec<RemoteClientDef> {
        let now = chrono::Utc::now().timestamp();
        {
            let guard = self.remote_clients.read().await;
            if guard.1 > now && !guard.0.is_empty() {
                return guard.0.clone();
            }
        }
        if let Ok(resp) = self
            .client
            .get("https://raw.githubusercontent.com/Zeki-wq/Chester_Music/main/engine-config.json")
            .send()
            .await
        {
            if resp.status().is_success() {
                if let Ok(cfg) = resp.json::<RemoteEngineConfig>().await {
                    if !cfg.clients.is_empty() {
                        let mut guard = self.remote_clients.write().await;
                        *guard = (cfg.clients.clone(), now + 43200);
                        return cfg.clients;
                    }
                }
            }
        }
        let mut guard = self.remote_clients.write().await;
        guard.1 = now + 3600;
        guard.0.clone()
    }

    async fn get_visitor_data(&self) -> String {
        let now = chrono::Utc::now().timestamp();
        {
            let guard = self.visitor_data.read().await;
            if !guard.0.is_empty() && guard.1 > now {
                return guard.0.clone();
            }
        }
        let body = json!({
            "context": {
                "client": {
                    "clientName": "WEB",
                    "clientVersion": "2.20250201.00.00"
                }
            }
        });
        if let Ok(resp) = self
            .client
            .post("https://www.youtube.com/youtubei/v1/visitor_id?prettyPrint=false")
            .header("Content-Type", "application/json")
            .json(&body)
            .send()
            .await
        {
            if let Ok(val) = resp.json::<Value>().await {
                if let Some(vd) = val
                    .pointer("/responseContext/visitorData")
                    .and_then(|v| v.as_str())
                {
                    let mut guard = self.visitor_data.write().await;
                    *guard = (vd.to_string(), now + 1800);
                    return vd.to_string();
                }
            }
        }
        String::new()
    }

    pub fn http_client(&self) -> &Client {
        &self.client
    }

    pub fn stream_http_client(&self) -> &Client {
        &self.stream_client
    }

    /// Targeted official Songs-only search for accurate playlist matching.
    pub async fn search_songs_only(&self, query: &str, data_saver: bool) -> Result<Vec<Track>, String> {
        let q = query.trim();
        if q.is_empty() {
            return Ok(vec![]);
        }
        let song_json = self
            .post_ytm(
                "search",
                json!({ "query": q, "params": "EgWKAQIIAWoMEAMQBBAJEAoQBRAV" }),
            )
            .await?;
        let mut tracks = Vec::new();
        Self::extract_tracks_recursive(&song_json, &mut tracks, data_saver);
        let mut seen = HashSet::new();
        tracks.retain(|t| seen.insert(t.id.clone()));
        tracks.truncate(15);
        Ok(tracks)
    }

    /// Resolve public playlists from a YouTube / YouTube Music profile or channel URL.
    pub async fn get_channel_playlists(
        &self,
        url: &str,
        data_saver: bool,
    ) -> Result<ProfileImportPreview, String> {
        let trimmed = url.trim();
        let mut channel_id: Option<String> = None;

        // Direct UC... channel id in URL
        let uc_re = Regex::new(r"(UC[a-zA-Z0-9_-]{20,})").unwrap();
        if let Some(c) = uc_re.captures(trimmed).and_then(|c| c.get(1)) {
            channel_id = Some(c.as_str().to_string());
        }

        // Resolve @handle or custom URL via YouTube resolve_url API
        if channel_id.is_none() {
            let resolve_body = json!({
                "context": {
                    "client": {
                        "clientName": "WEB",
                        "clientVersion": "2.20250201.00.00",
                        "hl": "tr",
                        "gl": "TR"
                    }
                },
                "url": trimmed
            });
            if let Ok(resp) = self
                .client
                .post("https://www.youtube.com/youtubei/v1/navigation/resolve_url?prettyPrint=false")
                .header("Content-Type", "application/json")
                .json(&resolve_body)
                .send()
                .await
            {
                if let Ok(val) = resp.json::<Value>().await {
                    if let Some(bid) = val
                        .pointer("/endpoint/browseEndpoint/browseId")
                        .and_then(|v| v.as_str())
                    {
                        if bid.starts_with("UC") {
                            channel_id = Some(bid.to_string());
                        }
                    }
                }
            }
        }

        let cid = channel_id
            .ok_or_else(|| "YouTube profili/kanalı bulunamadı. Geçerli bir kanal linki girin.".to_string())?;

        // Fetch channel Playlists tab via YouTube WEB browse API
        let browse_body = json!({
            "context": {
                "client": {
                    "clientName": "WEB",
                    "clientVersion": "2.20250201.00.00",
                    "hl": "tr",
                    "gl": "TR"
                }
            },
            "browseId": cid,
            "params": "EglwbGF5bGlzdHPyBgQKAkIA"
        });

        let resp = self
            .client
            .post("https://www.youtube.com/youtubei/v1/browse?prettyPrint=false")
            .header("Content-Type", "application/json")
            .json(&browse_body)
            .send()
            .await
            .map_err(|e| format!("YouTube profiline ulaşılamadı: {}", e))?;

        let data: Value = resp
            .json()
            .await
            .map_err(|e| format!("Profil verisi okunamadı: {}", e))?;

        let profile_name = data
            .pointer("/metadata/channelMetadataRenderer/title")
            .or_else(|| data.pointer("/header/pageHeaderRenderer/pageTitle"))
            .or_else(|| data.pointer("/header/c4TabbedHeaderRenderer/title"))
            .and_then(|v| v.as_str())
            .unwrap_or("YouTube Profili")
            .to_string();

        let mut playlists = Vec::new();
        Self::extract_web_playlists_recursive(&data, &mut playlists, data_saver);

        // Also check YTM browse for channel playlists if WEB returned empty
        if playlists.is_empty() {
            if let Ok(ytm_data) = self.post_ytm("browse", json!({ "browseId": cid })).await {
                let mut dummy_a = Vec::new();
                let mut dummy_al = Vec::new();
                let mut ytm_pls = Vec::new();
                Self::extract_browse_cards_recursive(
                    &ytm_data,
                    &mut dummy_a,
                    &mut dummy_al,
                    &mut ytm_pls,
                    data_saver,
                );
                let mut sections = Vec::new();
                Self::extract_home_sections(&ytm_data, &mut sections, data_saver);
                for s in sections {
                    for item in s.items {
                        if item.kind == "playlist" {
                            ytm_pls.push(item);
                        }
                    }
                }
                for p in ytm_pls {
                    let clean_id = p.id.strip_prefix("VL").unwrap_or(&p.id).to_string();
                    playlists.push(ProfilePlaylistPreview {
                        id: clean_id.clone(),
                        title: p.title,
                        subtitle: p.subtitle,
                        thumbnail: p.thumbnail,
                        url: format!("https://music.youtube.com/playlist?list={}", clean_id),
                        track_count: None,
                    });
                }
            }
        }

        let mut seen = HashSet::new();
        playlists.retain(|p| seen.insert(p.id.clone()));

        if playlists.is_empty() {
            return Err("Bu profilde herkese açık çalma listesi bulunamadı.".to_string());
        }

        Ok(ProfileImportPreview {
            source: "youtube".to_string(),
            profile_name,
            playlists,
        })
    }

    fn extract_web_playlists_recursive(
        val: &Value,
        out: &mut Vec<ProfilePlaylistPreview>,
        data_saver: bool,
    ) {
        match val {
            Value::Object(map) => {
                // Classic gridPlaylistRenderer
                if let Some(gpr) = map.get("gridPlaylistRenderer") {
                    if let Some(pid) = gpr.get("playlistId").and_then(|v| v.as_str()) {
                        let title = gpr
                            .pointer("/title/runs/0/text")
                            .or_else(|| gpr.pointer("/title/simpleText"))
                            .and_then(|v| v.as_str())
                            .unwrap_or("Çalma Listesi")
                            .to_string();
                        let count = gpr
                            .pointer("/videoCountShortText/simpleText")
                            .or_else(|| gpr.pointer("/videoCountText/runs/0/text"))
                            .and_then(|v| v.as_str())
                            .and_then(|s| s.chars().filter(|c| c.is_ascii_digit()).collect::<String>().parse::<usize>().ok());
                        let thumb = Self::find_best_thumbnail(
                            gpr.pointer("/thumbnail/thumbnails").unwrap_or(&Value::Null),
                            data_saver,
                        );
                        out.push(ProfilePlaylistPreview {
                            id: pid.to_string(),
                            title,
                            subtitle: count.map(|c| format!("{} şarkı", c)).unwrap_or_default(),
                            thumbnail: thumb,
                            url: format!("https://www.youtube.com/playlist?list={}", pid),
                            track_count: count,
                        });
                    }
                }
                // Modern lockupViewModel (YouTube 2024-2026 playlists grid)
                if let Some(lvm) = map.get("lockupViewModel") {
                    let ctype = lvm.get("contentType").and_then(|v| v.as_str()).unwrap_or("");
                    if ctype.contains("PLAYLIST") {
                        if let Some(pid) = lvm.get("contentId").and_then(|v| v.as_str()) {
                            let title = lvm
                                .pointer("/metadata/lockupMetadataViewModel/title/content")
                                .and_then(|v| v.as_str())
                                .unwrap_or("Çalma Listesi")
                                .to_string();
                            let thumb = lvm
                                .pointer("/contentImage/collectionThumbnailViewModel/primaryThumbnail/thumbnailViewModel/image/sources")
                                .and_then(|v| v.as_array())
                                .and_then(|arr| arr.last())
                                .and_then(|s| s.get("url"))
                                .and_then(|u| u.as_str())
                                .map(|u| Self::optimize_thumbnail(u, data_saver))
                                .unwrap_or_default();
                            let badge = lvm
                                .pointer("/contentImage/collectionThumbnailViewModel/primaryThumbnail/thumbnailViewModel/overlays/0/thumbnailOverlayBadgeViewModel/thumbnailBadges/0/thumbnailBadgeViewModel/text")
                                .and_then(|v| v.as_str())
                                .unwrap_or("");
                            let count = badge
                                .chars()
                                .filter(|c| c.is_ascii_digit())
                                .collect::<String>()
                                .parse::<usize>()
                                .ok();
                            out.push(ProfilePlaylistPreview {
                                id: pid.to_string(),
                                title,
                                subtitle: if !badge.is_empty() { badge.to_string() } else { String::new() },
                                thumbnail: thumb,
                                url: format!("https://www.youtube.com/playlist?list={}", pid),
                                track_count: count,
                            });
                        }
                    }
                }
                for v in map.values() {
                    Self::extract_web_playlists_recursive(v, out, data_saver);
                }
            }
            Value::Array(arr) => {
                for v in arr {
                    Self::extract_web_playlists_recursive(v, out, data_saver);
                }
            }
            _ => {}
        }
    }

    fn find_continuation_token(val: &Value) -> Option<String> {
        match val {
            Value::Object(map) => {
                if let Some(tok) = val
                    .pointer("/continuationEndpoint/continuationCommand/token")
                    .or_else(|| val.pointer("/nextContinuationData/continuation"))
                    .and_then(|v| v.as_str())
                {
                    if !tok.is_empty() {
                        return Some(tok.to_string());
                    }
                }
                for v in map.values() {
                    if let Some(found) = Self::find_continuation_token(v) {
                        return Some(found);
                    }
                }
                None
            }
            Value::Array(arr) => {
                for v in arr {
                    if let Some(found) = Self::find_continuation_token(v) {
                        return Some(found);
                    }
                }
                None
            }
            _ => None,
        }
    }

    pub async fn invalidate_stream(&self, video_id: &str) {
        let mut cache = self.stream_cache.write().await;
        cache.retain(|k, _| !k.starts_with(video_id));
    }

    pub async fn invalidate_visitor_data(&self) {
        let mut guard = self.visitor_data.write().await;
        *guard = (String::new(), 0);
    }

    pub fn optimize_thumbnail(url: &str, data_saver: bool) -> String {
        if url.is_empty() {
            return String::new();
        }
        let target_px = if data_saver { 180 } else { 320 };
        if url.contains("lh3.googleusercontent.com") || url.contains("yt3.ggpht.com") {
            if let Some(idx) = url.find('=') {
                return format!("{}=w{}-h{}-l85-rj", &url[..idx], target_px, target_px);
            }
            return format!("{}=w{}-h{}-l85-rj", url, target_px, target_px);
        }
        if url.contains("i.ytimg.com") && data_saver {
            return url
                .replace("maxresdefault.jpg", "mqdefault.jpg")
                .replace("sddefault.jpg", "mqdefault.jpg")
                .replace("hqdefault.jpg", "mqdefault.jpg");
        }
        url.to_string()
    }

    fn web_remix_context() -> Value {
        json!({
            "client": {
                "clientName": "WEB_REMIX",
                "clientVersion": "1.20241201.01.00",
                "hl": "tr",
                "gl": "TR"
            }
        })
    }

    async fn post_ytm(&self, endpoint: &str, mut body: Value) -> Result<Value, String> {
        if let Some(obj) = body.as_object_mut() {
            obj.insert("context".to_string(), Self::web_remix_context());
        }
        let url = format!(
            "https://music.youtube.com/youtubei/v1/{}?prettyPrint=false",
            endpoint
        );
        let resp = self
            .client
            .post(&url)
            .header("Origin", "https://music.youtube.com")
            .header("Referer", "https://music.youtube.com/")
            .header("Content-Type", "application/json")
            .json(&body)
            .send()
            .await
            .map_err(|e| format!("Network error: {}", e))?;

        if !resp.status().is_success() {
            return Err(format!("YouTube Music HTTP {}", resp.status()));
        }
        resp.json::<Value>()
            .await
            .map_err(|e| format!("JSON parse error: {}", e))
    }

    /// Instant YouTube Music autocomplete suggestions as the user types.
    pub async fn get_search_suggestions(&self, input: &str) -> Result<Vec<String>, String> {
        let q = input.trim();
        if q.len() < 2 {
            return Ok(vec![]);
        }
        let data = self
            .post_ytm("music/get_search_suggestions", json!({ "input": q }))
            .await?;
        let mut out = Vec::new();
        Self::extract_suggestions_recursive(&data, &mut out);
        let mut seen = HashSet::new();
        out.retain(|s| seen.insert(s.to_lowercase()));
        out.truncate(7);
        Ok(out)
    }

    fn extract_suggestions_recursive(val: &Value, out: &mut Vec<String>) {
        match val {
            Value::Object(map) => {
                if let Some(s) = map.get("searchSuggestionRenderer") {
                    if let Some(runs) = s.pointer("/suggestion/runs").and_then(|v| v.as_array()) {
                        let text: String = runs
                            .iter()
                            .filter_map(|r| r.get("text").and_then(|t| t.as_str()))
                            .collect();
                        let trimmed = text.trim();
                        if !trimmed.is_empty() {
                            out.push(trimmed.to_string());
                        }
                    }
                }
                for v in map.values() {
                    Self::extract_suggestions_recursive(v, out);
                }
            }
            Value::Array(arr) => {
                for v in arr {
                    Self::extract_suggestions_recursive(v, out);
                }
            }
            _ => {}
        }
    }

    fn fold_search(s: &str) -> String {
        let mut out = String::with_capacity(s.len());
        let mut last_space = true;
        for ch in s.chars() {
            let mapped = match ch {
                'İ' | 'I' | 'ı' | 'î' | 'ï' | 'í' | 'ì' => 'i',
                'Ş' | 'ş' => 's',
                'Ğ' | 'ğ' => 'g',
                'Ç' | 'ç' => 'c',
                'Ö' | 'ö' | 'ó' | 'ò' | 'ô' => 'o',
                'Ü' | 'ü' | 'ú' | 'ù' | 'û' => 'u',
                'Â' | 'â' | 'á' | 'à' | 'ä' => 'a',
                'é' | 'è' | 'ê' | 'ë' => 'e',
                c if c.is_ascii_alphanumeric() => c.to_ascii_lowercase(),
                _ => ' ',
            };
            if mapped == ' ' {
                if !last_space {
                    out.push(' ');
                    last_space = true;
                }
            } else {
                out.push(mapped);
                last_space = false;
            }
        }
        out.trim().to_string()
    }

    fn strip_title_noise(input: &str) -> String {
        let re_parens = Regex::new(
            r"(?i)\s*[\(\[]\s*(feat\.?|ft\.?|with|prod\.?|official|video|audio|lyrics|hd|4k|remaster(?:ed)?|radio edit|explicit|clean|album version|single version|english subtitles?)[^\)\]]*[\)\]]",
        )
        .unwrap();
        let re_dash = Regex::new(
            r"(?i)\s*-\s*(remaster(?:ed)?(?:\s*\d{4})?|radio edit|single version|album version|explicit|bonus track|official audio|official video).*$",
        )
        .unwrap();
        let s = re_parens.replace_all(input, "");
        let s = re_dash.replace_all(&s, "");
        s.trim().to_string()
    }

    fn score_search_track(query_folded: &str, track: &Track, source_bonus: i32) -> i32 {
        let mut score = source_bonus;
        let t_fold = Self::fold_search(&track.title);
        let a_fold = Self::fold_search(&track.artist);
        let combined = format!("{} {}", t_fold, a_fold);

        let q_words: Vec<&str> = query_folded
            .split_whitespace()
            .filter(|w| w.len() >= 2)
            .collect();

        if !q_words.is_empty() {
            let matched = q_words.iter().filter(|w| combined.contains(**w)).count();
            let ratio = (matched as f32) / (q_words.len() as f32);
            score += (ratio * 55.0) as i32;
            if matched == q_words.len() {
                score += 18;
            }
        }

        if t_fold == query_folded || combined.trim() == query_folded {
            score += 24;
        }

        // Penalize noisy fan reuploads, subtitle videos, audiobooks, karaoke unless explicitly queried
        const NOISE: &[&str] = &[
            "english subtitle",
            "subtitles",
            "kitap ozeti",
            "sesli kitap",
            "audiobook",
            "reaction",
            "tepki",
            "karaoke",
            "1 hour",
            "1 saat",
            "slowed",
            "sped up",
            "nightcore",
            "8d audio",
        ];
        for kw in NOISE {
            if !query_folded.contains(kw) && combined.contains(kw) {
                score -= 45;
            }
        }

        // Penalize suspiciously long non-music items (>18 min) unless mix/set/konser requested
        if track.duration_sec > 1080
            && !query_folded.contains("mix")
            && !query_folded.contains("set")
            && !query_folded.contains("konser")
            && !query_folded.contains("live")
        {
            score -= 55;
        }

        score
    }

    /// Clean, accurate Spotify-grade search: filters podcasts/profiles, prioritizes official Songs & real Artists/Albums,
    /// and ranks video fallbacks by relevance so classic rap/indie tracks still appear cleanly.
    pub async fn search(&self, query: &str, data_saver: bool) -> Result<SearchResults, String> {
        let q = query.trim();
        if q.is_empty() {
            return Ok(SearchResults {
                top_track: None,
                top_artist: None,
                tracks: vec![],
                artists: vec![],
                albums: vec![],
                playlists: vec![],
            });
        }

        let (gen_res, song_res, artist_res, album_res, vid_res) = tokio::join!(
            self.post_ytm("search", json!({ "query": q })),
            self.post_ytm(
                "search",
                json!({ "query": q, "params": "EgWKAQIIAWoMEAMQBBAJEAoQBRAV" })
            ),
            self.post_ytm(
                "search",
                json!({ "query": q, "params": "EgWKAQIgAWoMEAMQBBAJEAoQBRAV" })
            ),
            self.post_ytm(
                "search",
                json!({ "query": q, "params": "EgWKAQIYAWoMEAMQBBAJEAoQBRAV" })
            ),
            self.post_ytm(
                "search",
                json!({ "query": q, "params": "EgWKAQIQAWoMEAMQBBAJEAoQBRAV" })
            ),
        );

        let mut top_track: Option<Track> = None;
        let mut top_artist: Option<HomeCard> = None;
        let mut scored_tracks: Vec<(i32, usize, Track)> = Vec::new();
        let mut artists = Vec::new();
        let mut albums = Vec::new();
        let mut playlists = Vec::new();

        let q_folded = Self::fold_search(q);
        let mut order_seq = 0usize;

        // 1) Official Songs first (highest priority, cleanest audio & metadata)
        if let Ok(song_json) = song_res {
            let mut s_tracks = Vec::new();
            Self::extract_tracks_recursive(&song_json, &mut s_tracks, data_saver);
            for (idx, t) in s_tracks.into_iter().enumerate() {
                let rank_bonus = (20i32 - idx as i32).max(0);
                let sc = Self::score_search_track(&q_folded, &t, 42 + rank_bonus);
                scored_tracks.push((sc, order_seq, t));
                order_seq += 1;
            }
        }

        // 2) General Search (Top Result + Official Songs + Albums + Playlists + Real Artists)
        if let Ok(gen_json) = gen_res {
            Self::extract_top_card(&gen_json, &mut top_track, &mut top_artist, data_saver);
            if let Some(ref tt) = top_track {
                let sc = Self::score_search_track(&q_folded, tt, 34);
                scored_tracks.push((sc, order_seq, tt.clone()));
                order_seq += 1;
            }
            let mut g_tracks = Vec::new();
            Self::extract_tracks_recursive(&gen_json, &mut g_tracks, data_saver);
            for (idx, t) in g_tracks.into_iter().enumerate() {
                let rank_bonus = (12i32 - idx as i32).max(0);
                let sc = Self::score_search_track(&q_folded, &t, 24 + rank_bonus);
                scored_tracks.push((sc, order_seq, t));
                order_seq += 1;
            }
            Self::extract_browse_cards_recursive(
                &gen_json,
                &mut artists,
                &mut albums,
                &mut playlists,
                data_saver,
            );
        }

        // 3) Dedicated Artists & Albums tabs (eliminates user profiles & fills real discographies)
        if let Ok(artist_json) = artist_res {
            let mut a_list = Vec::new();
            let mut d1 = Vec::new();
            let mut d2 = Vec::new();
            Self::extract_browse_cards_recursive(&artist_json, &mut a_list, &mut d1, &mut d2, data_saver);
            // Put dedicated official Artists search results first
            a_list.extend(artists);
            artists = a_list;
        }
        if let Ok(album_json) = album_res {
            let mut al_list = Vec::new();
            let mut d1 = Vec::new();
            let mut d2 = Vec::new();
            Self::extract_browse_cards_recursive(&album_json, &mut d1, &mut al_list, &mut d2, data_saver);
            al_list.extend(albums);
            albums = al_list;
        }

        // 4) Videos fallback (catches non-album classics like "Hidra Beyaz Diş", ranked cleanly by relevance)
        if let Ok(vid_json) = vid_res {
            let mut v_tracks = Vec::new();
            Self::extract_tracks_recursive(&vid_json, &mut v_tracks, data_saver);
            for (idx, t) in v_tracks.into_iter().take(12).enumerate() {
                let rank_bonus = (10i32 - idx as i32).max(0);
                let sc = Self::score_search_track(&q_folded, &t, 12 + rank_bonus);
                scored_tracks.push((sc, order_seq, t));
                order_seq += 1;
            }
        }

        // Sort tracks by relevance score desc, preserving stable order for ties
        scored_tracks.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));

        let mut seen_t = HashSet::new();
        let mut tracks: Vec<Track> = scored_tracks
            .into_iter()
            .filter(|(sc, _, _)| *sc > -10)
            .filter_map(|(_, _, t)| if seen_t.insert(t.id.clone()) { Some(t) } else { None })
            .take(35)
            .collect();

        // If Top Track is missing or scored much lower than our best ranked official track, promote best track!
        if top_artist.is_none() {
            if let Some(best) = tracks.first().cloned() {
                let top_score = top_track
                    .as_ref()
                    .map(|tt| Self::score_search_track(&q_folded, tt, 28))
                    .unwrap_or(-999);
                let best_score = Self::score_search_track(&q_folded, &best, 42);
                if top_track.is_none() || best_score > top_score + 10 {
                    top_track = Some(best);
                }
            }
        }
        // Keep top_track at index 0 of tracks if present
        if let Some(ref tt) = top_track {
            if let Some(pos) = tracks.iter().position(|x| x.id == tt.id) {
                let item = tracks.remove(pos);
                tracks.insert(0, item);
            }
        }

        let mut seen_a = HashSet::new();
        artists.retain(|c| seen_a.insert(c.id.clone()));
        artists.truncate(12);

        let mut seen_al = HashSet::new();
        albums.retain(|c| seen_al.insert(c.id.clone()));
        albums.truncate(16);

        let mut seen_p = HashSet::new();
        playlists.retain(|c| seen_p.insert(c.id.clone()));
        playlists.truncate(12);

        Ok(SearchResults {
            top_track,
            top_artist,
            tracks,
            artists,
            albums,
            playlists,
        })
    }

    pub async fn find_artist_id_by_name(&self, name: &str) -> Result<String, String> {
        let data = self
            .post_ytm(
                "search",
                json!({ "query": name, "params": "EgWKAQIgAWoMEAMQBBAJEAoQBRAV" }),
            )
            .await?;
        let mut artists = Vec::new();
        let mut dummy_a = Vec::new();
        let mut dummy_p = Vec::new();
        Self::extract_browse_cards_recursive(&data, &mut artists, &mut dummy_a, &mut dummy_p, true);
        if let Some(first) = artists.first() {
            return Ok(first.id.clone());
        }
        // Fallback general search
        let gen = self.post_ytm("search", json!({ "query": name })).await?;
        Self::extract_browse_cards_recursive(&gen, &mut artists, &mut dummy_a, &mut dummy_p, true);
        artists
            .first()
            .map(|a| a.id.clone())
            .ok_or_else(|| "Sanatçı bulunamadı".to_string())
    }

    pub async fn get_artist(
        &self,
        artist_id: &str,
        data_saver: bool,
    ) -> Result<ArtistProfile, String> {
        let data = self
            .post_ytm("browse", json!({ "browseId": artist_id }))
            .await?;

        let header = data
            .pointer("/header/musicImmersiveHeaderRenderer")
            .or_else(|| data.pointer("/header/musicVisualHeaderRenderer"))
            .unwrap_or(&Value::Null);

        let name = header
            .pointer("/title/runs/0/text")
            .and_then(|v| v.as_str())
            .unwrap_or("Sanatçı")
            .to_string();

        let description = header
            .pointer("/description/runs/0/text")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        let subscribers = header
            .pointer("/subscriptionButton/subscribeButtonRenderer/subscriberCountText/runs/0/text")
            .or_else(|| header.pointer("/monthlyListenerCount/runs/0/text"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        let thumbnail = Self::find_best_thumbnail(
            header
                .pointer("/thumbnail/musicThumbnailRenderer/thumbnail/thumbnails")
                .or_else(|| header.pointer("/foregroundThumbnail/musicThumbnailRenderer/thumbnail/thumbnails"))
                .unwrap_or(&Value::Null),
            false,
        );

        let mut top_tracks = Vec::new();
        Self::extract_tracks_recursive(&data, &mut top_tracks, data_saver);

        // If the artist's "Songs" shelf has a "Show all" browseId (VLOLAK...), load full top songs list!
        let mut song_browse_ids = Vec::new();
        Self::find_browse_ids_with_prefix(&data, "VLOLAK", &mut song_browse_ids);
        if top_tracks.len() < 15 {
            if let Some(bid) = song_browse_ids.first() {
                if let Ok(col) = self.get_collection(bid, data_saver).await {
                    for t in col.tracks {
                        top_tracks.push(t);
                    }
                }
            }
        }
        let mut seen_t = HashSet::new();
        top_tracks.retain(|t| seen_t.insert(t.id.clone()));
        top_tracks.truncate(25);

        let mut sections = Vec::new();
        Self::extract_home_sections(&data, &mut sections, data_saver);

        let mut albums = Vec::new();
        let mut singles = Vec::new();
        let mut related_artists = Vec::new();

        for sec in sections {
            let lower = sec.title.to_lowercase();
            if lower.contains("albüm") || lower.contains("album") {
                for mut item in sec.items {
                    item.kind = "album".to_string();
                    albums.push(item);
                }
            } else if lower.contains("single") || lower.contains("tekli") || lower.contains("ep") {
                for mut item in sec.items {
                    item.kind = "album".to_string();
                    singles.push(item);
                }
            } else if lower.contains("benzer") || lower.contains("fans might") || lower.contains("ilgili") || lower.contains("sanatçı") {
                for mut item in sec.items {
                    if item.id.starts_with("UC") {
                        item.kind = "artist".to_string();
                        related_artists.push(item);
                    }
                }
            } else {
                for item in sec.items {
                    if item.id.starts_with("MPREb_") {
                        albums.push(HomeCard { kind: "album".into(), ..item });
                    } else if item.id.starts_with("UC") {
                        related_artists.push(HomeCard { kind: "artist".into(), ..item });
                    }
                }
            }
        }

        let mut seen_al = HashSet::new();
        albums.retain(|a| seen_al.insert(a.id.clone()));
        let mut seen_si = HashSet::new();
        singles.retain(|a| seen_si.insert(a.id.clone()));
        let mut seen_ra = HashSet::new();
        related_artists.retain(|a| seen_ra.insert(a.id.clone()));

        Ok(ArtistProfile {
            id: artist_id.to_string(),
            name,
            description,
            subscribers,
            thumbnail,
            top_tracks,
            albums,
            singles,
            related_artists,
        })
    }

    pub async fn get_home(&self, data_saver: bool) -> Result<Vec<HomeSection>, String> {
        let data = self
            .post_ytm("browse", json!({ "browseId": "FEmusic_home" }))
            .await?;

        let mut sections = Vec::new();
        Self::extract_home_sections(&data, &mut sections, data_saver);

        if sections.is_empty() {
            let explore = self
                .post_ytm("browse", json!({ "browseId": "FEmusic_explore" }))
                .await?;
            Self::extract_home_sections(&explore, &mut sections, data_saver);
        }

        Ok(sections)
    }

    pub async fn get_charts(
        &self,
        data_saver: bool,
    ) -> Result<(Vec<Track>, Vec<HomeSection>), String> {
        let data = self
            .post_ytm("browse", json!({ "browseId": "FEmusic_charts" }))
            .await?;

        let mut tracks = Vec::new();
        Self::extract_tracks_recursive(&data, &mut tracks, data_saver);

        // Follow playlist continuations so large playlists (>100 tracks) import completely
        let mut next_token = Self::find_continuation_token(&data);
        let mut pages = 0;
        while let Some(tok) = next_token {
            if pages >= 5 || tracks.len() >= 500 {
                break;
            }
            pages += 1;
            let Ok(cont_data) = self
                .post_ytm("browse", json!({ "continuation": tok }))
                .await
            else {
                break;
            };
            let before = tracks.len();
            Self::extract_tracks_recursive(&cont_data, &mut tracks, data_saver);
            if tracks.len() == before {
                break;
            }
            next_token = Self::find_continuation_token(&cont_data);
        }

        let mut seen = HashSet::new();
        tracks.retain(|t| seen.insert(t.id.clone()));

        let mut sections = Vec::new();
        Self::extract_home_sections(&data, &mut sections, data_saver);

        let mut chart_pl_ids = Vec::new();
        Self::find_browse_ids_with_prefix(&data, "VLPL", &mut chart_pl_ids);
        if tracks.len() < 50 {
            for bid in chart_pl_ids.iter().take(2) {
                if let Ok(col) = self.get_collection(bid, data_saver).await {
                    if col.tracks.len() >= 25 {
                        tracks = col.tracks;
                        break;
                    }
                    for t in col.tracks {
                        if seen.insert(t.id.clone()) {
                            tracks.push(t);
                        }
                    }
                    if tracks.len() >= 50 {
                        break;
                    }
                }
            }
        }

        tracks.truncate(50);
        Ok((tracks, sections))
    }

    pub async fn get_new_releases(&self, data_saver: bool) -> Result<Vec<HomeSection>, String> {
        let mut sections = Vec::new();
        if let Ok(nr) = self
            .post_ytm("browse", json!({ "browseId": "FEmusic_new_releases" }))
            .await
        {
            Self::extract_home_sections(&nr, &mut sections, data_saver);
        }
        if let Ok(ex) = self
            .post_ytm("browse", json!({ "browseId": "FEmusic_explore" }))
            .await
        {
            Self::extract_home_sections(&ex, &mut sections, data_saver);
        }
        Ok(sections)
    }

    pub async fn get_collection(
        &self,
        collection_id: &str,
        data_saver: bool,
    ) -> Result<RemoteCollection, String> {
        let is_album = collection_id.starts_with("MPREb_");
        let browse_id = if collection_id.starts_with("VL") || is_album {
            collection_id.to_string()
        } else {
            format!("VL{}", collection_id)
        };

        let data = self
            .post_ytm("browse", json!({ "browseId": browse_id }))
            .await?;

        let header = data
            .pointer("/header/musicDetailHeaderRenderer")
            .or_else(|| data.pointer("/header/musicResponsiveHeaderRenderer"))
            .or_else(|| data.pointer("/contents/twoColumnBrowseResultsRenderer/tabs/0/tabRenderer/content/sectionListRenderer/contents/0/musicResponsiveHeaderRenderer"))
            .unwrap_or(&Value::Null);

        let title = header
            .pointer("/title/runs/0/text")
            .and_then(|v| v.as_str())
            .unwrap_or(if is_album { "Albüm" } else { "Çalma Listesi" })
            .to_string();

        let thumb = Self::find_best_thumbnail(
            header
                .pointer("/thumbnail/croppedSquareThumbnailRenderer/thumbnail/thumbnails")
                .or_else(|| header.pointer("/thumbnail/musicThumbnailRenderer/thumbnail/thumbnails"))
                .unwrap_or(&Value::Null),
            false,
        );

        let mut subtitle = String::new();
        let mut year = String::new();
        let mut artist_name: Option<String> = None;
        let mut artist_id: Option<String> = None;

        if let Some(runs) = header.pointer("/straplineTextOne/runs").and_then(|v| v.as_array()) {
            for r in runs {
                if let Some(t) = r.get("text").and_then(|v| v.as_str()) {
                    if artist_name.is_none() && !t.trim().is_empty() {
                        artist_name = Some(t.trim().to_string());
                    }
                }
                if let Some(bid) = r.pointer("/navigationEndpoint/browseEndpoint/browseId").and_then(|v| v.as_str()) {
                    if bid.starts_with("UC") {
                        artist_id = Some(bid.to_string());
                    }
                }
            }
        }

        if let Some(runs) = header.pointer("/subtitle/runs").and_then(|v| v.as_array()) {
            let parts: Vec<&str> = runs.iter().filter_map(|r| r.get("text").and_then(|v| v.as_str())).collect();
            subtitle = parts.join("");
            for p in &parts {
                let pt = p.trim();
                if pt.len() == 4 && pt.chars().all(|c| c.is_ascii_digit()) {
                    year = pt.to_string();
                }
            }
        }

        let mut tracks = Vec::new();
        Self::extract_tracks_recursive(&data, &mut tracks, data_saver);

        // Follow playlist continuations so large playlists (>100 tracks) import completely
        let mut next_token = Self::find_continuation_token(&data);
        let mut pages = 0;
        while let Some(tok) = next_token {
            if pages >= 5 || tracks.len() >= 500 {
                break;
            }
            pages += 1;
            let Ok(cont_data) = self
                .post_ytm("browse", json!({ "continuation": tok }))
                .await
            else {
                break;
            };
            let before = tracks.len();
            Self::extract_tracks_recursive(&cont_data, &mut tracks, data_saver);
            if tracks.len() == before {
                break;
            }
            next_token = Self::find_continuation_token(&cont_data);
        }

        let mut seen = HashSet::new();
        tracks.retain(|t| seen.insert(t.id.clone()));

        // Fill album cover & artist name on album tracks that omit thumbnails
        for t in &mut tracks {
            if t.thumbnail.is_empty() {
                t.thumbnail = Self::optimize_thumbnail(&thumb, data_saver);
            }
            if t.album.is_empty() && is_album {
                t.album = title.clone();
                t.album_id = Some(collection_id.to_string());
            }
            if (t.artist.is_empty() || t.artist == "Bilinmeyen Sanatçı") && artist_name.is_some() {
                t.artist = artist_name.clone().unwrap();
                t.artist_id = artist_id.clone();
            }
        }

        Ok(RemoteCollection {
            id: collection_id.to_string(),
            title,
            subtitle,
            year,
            thumbnail: thumb,
            kind: if is_album { "album" } else { "playlist" }.to_string(),
            artist_name,
            artist_id,
            tracks,
        })
    }

    pub async fn get_playlist(
        &self,
        playlist_id: &str,
        data_saver: bool,
    ) -> Result<(String, String, Vec<Track>), String> {
        let col = self.get_collection(playlist_id, data_saver).await?;
        Ok((col.title, col.thumbnail, col.tracks))
    }

    pub async fn get_radio_queue(
        &self,
        video_id: &str,
        seed_title: Option<&str>,
        data_saver: bool,
    ) -> Result<Vec<Track>, String> {
        let mut tracks = Vec::new();
        for pl in [format!("RDAMVM{}", video_id), format!("RD{}", video_id)] {
            let body = json!({
                "videoId": video_id,
                "playlistId": pl,
                "isAudioOnly": true
            });
            if let Ok(data) = self.post_ytm("next", body).await {
                Self::extract_playlist_panel_tracks(&data, &mut tracks, data_saver);
            }
            if tracks.len() >= 10 {
                break;
            }
        }

        let seed_core = seed_title
            .map(|s| Self::fold_search(&Self::strip_title_noise(s)))
            .unwrap_or_default();

        let mut seen_ids = HashSet::new();
        let mut seen_titles = HashSet::new();
        if !seed_core.is_empty() {
            seen_titles.insert(seed_core.clone());
        }

        tracks.retain(|t| {
            if t.id == video_id || !seen_ids.insert(t.id.clone()) {
                return false;
            }
            let core = Self::fold_search(&Self::strip_title_noise(&t.title));
            if !seed_core.is_empty()
                && !core.is_empty()
                && (core == seed_core
                    || (seed_core.len() >= 5 && core.contains(&seed_core))
                    || (core.len() >= 5 && seed_core.contains(&core)))
            {
                return false;
            }
            if !core.is_empty() && !seen_titles.insert(core) {
                return false;
            }
            true
        });

        tracks.truncate(25);
        Ok(tracks)
    }

    pub async fn get_lyrics(&self, title: &str, artist: &str, duration_sec: u64) -> LyricsResult {
        let clean_title = Self::strip_title_noise(title);
        let primary_artist = artist
            .split([',', '&', '•', '·'])
            .next()
            .unwrap_or(artist)
            .trim();

        // 1) Exact match with cleaned title & primary artist
        let url = format!(
            "https://lrclib.net/api/get?artist_name={}&track_name={}&duration={}",
            urlencoding::encode(primary_artist),
            urlencoding::encode(&clean_title),
            duration_sec
        );
        if let Ok(resp) = self.client.get(&url).send().await {
            if resp.status().is_success() {
                if let Ok(val) = resp.json::<Value>().await {
                    let synced = val
                        .get("syncedLyrics")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.trim().is_empty())
                        .map(|s| s.to_string());
                    let plain = val
                        .get("plainLyrics")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.trim().is_empty())
                        .map(|s| s.to_string());
                    if synced.is_some() || plain.is_some() {
                        return LyricsResult {
                            synced,
                            plain,
                            source: "LRCLIB".to_string(),
                        };
                    }
                }
            }
        }

        // 2) Fallback: LRCLIB search endpoint (vastly higher hit rate on Turkish & remastered tracks!)
        let q = format!("{} {}", clean_title, primary_artist);
        let search_url = format!("https://lrclib.net/api/search?q={}", urlencoding::encode(&q));
        if let Ok(resp) = self.client.get(&search_url).send().await {
            if resp.status().is_success() {
                if let Ok(arr) = resp.json::<Vec<Value>>().await {
                    let best = arr.into_iter().max_by_key(|item| {
                        let has_synced = item
                            .get("syncedLyrics")
                            .and_then(|v| v.as_str())
                            .map(|s| !s.trim().is_empty())
                            .unwrap_or(false);
                        let has_plain = item
                            .get("plainLyrics")
                            .and_then(|v| v.as_str())
                            .map(|s| !s.trim().is_empty())
                            .unwrap_or(false);
                        let mut sc: i64 = if has_synced {
                            100
                        } else if has_plain {
                            50
                        } else {
                            -100
                        };
                        if duration_sec > 0 {
                            if let Some(d) = item.get("duration").and_then(|v| v.as_f64()) {
                                let diff = (d.round() as u64).abs_diff(duration_sec);
                                if diff <= 6 {
                                    sc += 30;
                                } else if diff <= 15 {
                                    sc += 15;
                                } else if diff > 45 {
                                    sc -= 40;
                                }
                            }
                        }
                        sc
                    });

                    if let Some(val) = best {
                        let synced = val
                            .get("syncedLyrics")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.trim().is_empty())
                            .map(|s| s.to_string());
                        let plain = val
                            .get("plainLyrics")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.trim().is_empty())
                            .map(|s| s.to_string());
                        if synced.is_some() || plain.is_some() {
                            return LyricsResult {
                                synced,
                                plain,
                                source: "LRCLIB".to_string(),
                            };
                        }
                    }
                }
            }
        }

        LyricsResult {
            synced: None,
            plain: None,
            source: "none".to_string(),
        }
    }

    pub async fn resolve_stream(
        &self,
        video_id: &str,
        quality: &str,
    ) -> Result<StreamInfo, String> {
        self.resolve_stream_opts(video_id, quality, false, 0, false)
            .await
    }

    pub async fn resolve_stream_opts(
        &self,
        video_id: &str,
        quality: &str,
        prefer_webm: bool,
        skip_clients: usize,
        force_fresh: bool,
    ) -> Result<StreamInfo, String> {
        let fmt_key = if prefer_webm { "webm" } else { "mp4" };
        let cache_key = format!("{}:{}:{}", video_id, quality, fmt_key);
        let now = chrono::Utc::now().timestamp();
        if !force_fresh && skip_clients == 0 {
            let cache = self.stream_cache.read().await;
            if let Some((info, expires_at)) = cache.get(&cache_key) {
                if *expires_at > now + 120 {
                    return Ok(info.clone());
                }
            }
        }

        if force_fresh {
            self.invalidate_visitor_data().await;
        }

        let vd = self.get_visitor_data().await;
        let cpn = format!("{}", uuid::Uuid::new_v4().simple())[..16].to_string();
        let all_clients = self.get_active_clients().await;
        let mut clients = Vec::with_capacity(all_clients.len());
        if !all_clients.is_empty() {
            let start = skip_clients % all_clients.len();
            clients.extend_from_slice(&all_clients[start..]);
            clients.extend_from_slice(&all_clients[..start]);
        }

        let mut last_err = String::from("Ses akışı bulunamadı");

        for cl in clients {
            let mut client_map = serde_json::Map::new();
            client_map.insert("clientName".into(), json!(cl.client_name));
            client_map.insert("clientVersion".into(), json!(cl.client_version));
            client_map.insert("userAgent".into(), json!(cl.user_agent));
            client_map.insert("hl".into(), json!("tr"));
            client_map.insert("gl".into(), json!("TR"));
            if !vd.is_empty() {
                client_map.insert("visitorData".into(), json!(vd));
            }
            if let Some(v) = cl.device_make {
                client_map.insert("deviceMake".into(), json!(v));
            }
            if let Some(v) = cl.device_model {
                client_map.insert("deviceModel".into(), json!(v));
            }
            if let Some(v) = cl.os_name {
                client_map.insert("osName".into(), json!(v));
            }
            if let Some(v) = cl.os_version {
                client_map.insert("osVersion".into(), json!(v));
            }
            if let Some(v) = cl.android_sdk_version {
                client_map.insert("androidSdkVersion".into(), json!(v));
            }

            let body = json!({
                "videoId": video_id,
                "cpn": cpn,
                "contentCheckOk": true,
                "racyCheckOk": true,
                "context": {
                    "client": Value::Object(client_map)
                }
            });

            let mut req = self
                .client
                .post("https://www.youtube.com/youtubei/v1/player?prettyPrint=false")
                .header("Content-Type", "application/json")
                .header("User-Agent", &cl.user_agent)
                .header("X-YouTube-Client-Name", &cl.x_client_name)
                .header("X-YouTube-Client-Version", &cl.client_version);
            if !vd.is_empty() {
                req = req.header("X-Goog-Visitor-Id", &vd);
            }
            let client_ua = cl.user_agent.as_str();
            let resp = req.json(&body).send().await;

            let Ok(resp) = resp else { continue };
            let Ok(val) = resp.json::<Value>().await else { continue };

            let mut audio_formats: Vec<(u64, String, String, Option<u64>)> = val
                .pointer("/streamingData/adaptiveFormats")
                .and_then(|v| v.as_array())
                .map(|formats| {
                    formats
                        .iter()
                        .filter_map(|f| {
                            let mime = f.get("mimeType")?.as_str()?;
                            if !mime.starts_with("audio/") {
                                return None;
                            }
                            let url = f.get("url")?.as_str()?.to_string();
                            let bitrate = f
                                .get("averageBitrate")
                                .or_else(|| f.get("bitrate"))
                                .and_then(|b| b.as_u64())
                                .unwrap_or(128_000);
                            let content_len = f
                                .get("contentLength")
                                .and_then(|c| c.as_str())
                                .and_then(|s| s.parse::<u64>().ok());
                            let clean_mime =
                                mime.split(';').next().unwrap_or("audio/mp4").to_string();
                            Some((bitrate, url, clean_mime, content_len))
                        })
                        .collect()
                })
                .unwrap_or_default();

            // Fallback to progressive muxed formats if adaptiveFormats had no direct audio URLs
            if audio_formats.is_empty() {
                if let Some(muxed) = val.pointer("/streamingData/formats").and_then(|v| v.as_array()) {
                    for f in muxed {
                        if let (Some(mime), Some(url)) = (
                            f.get("mimeType").and_then(|v| v.as_str()),
                            f.get("url").and_then(|v| v.as_str()),
                        ) {
                            let bitrate = f
                                .get("bitrate")
                                .and_then(|b| b.as_u64())
                                .unwrap_or(128_000);
                            let content_len = f
                                .get("contentLength")
                                .and_then(|c| c.as_str())
                                .and_then(|s| s.parse::<u64>().ok());
                            audio_formats.push((
                                bitrate,
                                url.to_string(),
                                if mime.contains("webm") {
                                    "audio/webm".to_string()
                                } else {
                                    "audio/mp4".to_string()
                                },
                                content_len,
                            ));
                        }
                    }
                }
            }

            if !audio_formats.is_empty() {
                let preferred_formats: Vec<_> = if prefer_webm {
                    audio_formats
                        .iter()
                        .filter(|a| a.2.contains("webm"))
                        .cloned()
                        .collect()
                } else {
                    audio_formats
                        .iter()
                        .filter(|a| a.2.contains("mp4"))
                        .cloned()
                        .collect()
                };
                let mut pool = if !preferred_formats.is_empty() {
                    preferred_formats
                } else {
                    audio_formats
                };
                pool.sort_by_key(|a| a.0);

                let chosen = match quality {
                    "low" => pool.first(),
                    "high" => pool.last(),
                    _ => pool
                        .iter()
                        .find(|a| a.0 >= 96_000 && a.0 <= 160_000)
                        .or_else(|| pool.last()),
                };

                if let Some((bitrate, stream_url, mime_type, content_length)) = chosen {
                    let info = StreamInfo {
                        video_id: video_id.to_string(),
                        stream_url: stream_url.clone(),
                        mime_type: mime_type.clone(),
                        user_agent: client_ua.to_string(),
                        bitrate: *bitrate,
                        content_length: *content_length,
                    };
                    let mut cache = self.stream_cache.write().await;
                    if cache.len() > 40 {
                        cache.clear();
                    }
                    cache.insert(cache_key, (info.clone(), now + 3600 * 4));
                    return Ok(info);
                }
            } else if let Some(reason) = val
                .pointer("/playabilityStatus/reason")
                .and_then(|v| v.as_str())
            {
                last_err = reason.to_string();
            }
        }

        Err(last_err)
    }

    fn find_best_thumbnail(arr: &Value, data_saver: bool) -> String {
        let Some(list) = arr.as_array() else {
            return String::new();
        };
        let url = list
            .last()
            .and_then(|v| v.get("url"))
            .and_then(|v| v.as_str())
            .unwrap_or("");
        Self::optimize_thumbnail(url, data_saver)
    }

    fn parse_duration_text(text: &str) -> u64 {
        let parts: Vec<u64> = text
            .trim()
            .split(':')
            .filter_map(|p| p.parse::<u64>().ok())
            .collect();
        match parts.len() {
            2 => parts[0] * 60 + parts[1],
            3 => parts[0] * 3600 + parts[1] * 60 + parts[2],
            _ => 0,
        }
    }

    fn find_browse_ids_with_prefix(val: &Value, prefix: &str, out: &mut Vec<String>) {
        match val {
            Value::Object(map) => {
                if let Some(bid) = map.get("browseId").and_then(|v| v.as_str()) {
                    if bid.starts_with(prefix) && !out.contains(&bid.to_string()) {
                        out.push(bid.to_string());
                    }
                }
                for v in map.values() {
                    Self::find_browse_ids_with_prefix(v, prefix, out);
                }
            }
            Value::Array(arr) => {
                for v in arr {
                    Self::find_browse_ids_with_prefix(v, prefix, out);
                }
            }
            _ => {}
        }
    }

    fn extract_top_card(
        val: &Value,
        top_track: &mut Option<Track>,
        top_artist: &mut Option<HomeCard>,
        data_saver: bool,
    ) {
        match val {
            Value::Object(map) => {
                if let Some(card) = map.get("musicCardShelfRenderer") {
                    let title = card
                        .pointer("/title/runs/0/text")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let thumb = Self::find_best_thumbnail(
                        card.pointer("/thumbnail/musicThumbnailRenderer/thumbnail/thumbnails")
                            .unwrap_or(&Value::Null),
                        data_saver,
                    );

                    if let Some(vid) = card
                        .pointer("/title/runs/0/navigationEndpoint/watchEndpoint/videoId")
                        .or_else(|| card.pointer("/onTap/watchEndpoint/videoId"))
                        .and_then(|v| v.as_str())
                    {
                        let mut artist = String::new();
                        let mut artist_id = None;
                        let mut duration_sec = 0u64;
                        let mut is_podcast_card = false;
                        if let Some(runs) = card.pointer("/subtitle/runs").and_then(|v| v.as_array()) {
                            for r in runs {
                                if let Some(t) = r.get("text").and_then(|v| v.as_str()) {
                                    let low = t.trim().to_lowercase();
                                    if low == "bölüm" || low == "episode" || low == "podcast" {
                                        is_podcast_card = true;
                                    }
                                }
                                if let Some(bid) = r
                                    .pointer("/navigationEndpoint/browseEndpoint/browseId")
                                    .and_then(|v| v.as_str())
                                {
                                    if bid.starts_with("UC") {
                                        artist_id = Some(bid.to_string());
                                        if let Some(t) = r.get("text").and_then(|v| v.as_str()) {
                                            artist = t.trim().to_string();
                                        }
                                    }
                                }
                                if let Some(t) = r.get("text").and_then(|v| v.as_str()) {
                                    let tr = t.trim();
                                    if tr.contains(':') && tr.chars().all(|c| c.is_ascii_digit() || c == ':') {
                                        duration_sec = Self::parse_duration_text(tr);
                                    } else if artist.is_empty()
                                        && !tr.is_empty()
                                        && tr != "•"
                                        && tr != "Şarkı"
                                        && tr != "Song"
                                        && tr != "Video"
                                    {
                                        artist = tr.to_string();
                                    }
                                }
                            }
                        }
                        if !is_podcast_card {
                            *top_track = Some(Track {
                                id: vid.to_string(),
                                title,
                                artist: if artist.is_empty() { "Bilinmeyen Sanatçı".into() } else { artist },
                                album: String::new(),
                                duration_sec,
                                thumbnail: thumb,
                                artist_id,
                                album_id: None,
                            });
                        }
                    } else if let Some(bid) = card
                        .pointer("/title/runs/0/navigationEndpoint/browseEndpoint/browseId")
                        .and_then(|v| v.as_str())
                    {
                        if bid.starts_with("UC") {
                            let sub = card
                                .pointer("/subtitle/runs")
                                .and_then(|v| v.as_array())
                                .map(|runs| {
                                    runs.iter()
                                        .filter_map(|r| r.get("text").and_then(|v| v.as_str()))
                                        .collect::<String>()
                                })
                                .unwrap_or_default();
                            *top_artist = Some(HomeCard {
                                id: bid.to_string(),
                                title,
                                subtitle: sub,
                                thumbnail: thumb,
                                kind: "artist".to_string(),
                            });
                        }
                    }
                }
                for v in map.values() {
                    Self::extract_top_card(v, top_track, top_artist, data_saver);
                }
            }
            Value::Array(arr) => {
                for v in arr {
                    Self::extract_top_card(v, top_track, top_artist, data_saver);
                }
            }
            _ => {}
        }
    }

    fn extract_tracks_recursive(val: &Value, out: &mut Vec<Track>, data_saver: bool) {
        match val {
            Value::Object(map) => {
                if let Some(mrlir) = map.get("musicResponsiveListItemRenderer") {
                    if let Some(track) = Self::parse_mrlir(mrlir, data_saver) {
                        out.push(track);
                    }
                }
                for v in map.values() {
                    Self::extract_tracks_recursive(v, out, data_saver);
                }
            }
            Value::Array(arr) => {
                for v in arr {
                    Self::extract_tracks_recursive(v, out, data_saver);
                }
            }
            _ => {}
        }
    }

    fn parse_mrlir(item: &Value, data_saver: bool) -> Option<Track> {
        let video_id = item
            .pointer("/playlistItemData/videoId")
            .or_else(|| item.pointer("/overlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint/watchEndpoint/videoId"))
            .or_else(|| item.pointer("/flexColumns/0/musicResponsiveListItemFlexColumnRenderer/text/runs/0/navigationEndpoint/watchEndpoint/videoId"))
            .and_then(|v| v.as_str())?
            .to_string();

        let title = item
            .pointer("/flexColumns/0/musicResponsiveListItemFlexColumnRenderer/text/runs/0/text")
            .and_then(|v| v.as_str())
            .unwrap_or("Bilinmeyen Şarkı")
            .to_string();

        let mut artist_names: Vec<String> = Vec::new();
        let mut artist_id: Option<String> = None;
        let mut album = String::new();
        let mut album_id: Option<String> = None;
        let mut duration_sec = 0u64;

        let mut text_parts: Vec<String> = Vec::new();
        let mut is_podcast = false;
        if let Some(cols) = item.get("flexColumns").and_then(|v| v.as_array()) {
            for col in cols.iter().skip(1) {
                if let Some(runs) = col
                    .pointer("/musicResponsiveListItemFlexColumnRenderer/text/runs")
                    .and_then(|v| v.as_array())
                {
                    for r in runs {
                        let txt = r.get("text").and_then(|v| v.as_str()).unwrap_or("").trim();
                        let low = txt.to_lowercase();
                        if low == "bölüm"
                            || low == "episode"
                            || low == "podcast"
                            || low.contains("sesli kitap")
                            || low.contains("kitap özeti")
                            || low.contains("audiobook")
                        {
                            is_podcast = true;
                        }
                        if let Some(bid) = r
                            .pointer("/navigationEndpoint/browseEndpoint/browseId")
                            .and_then(|v| v.as_str())
                        {
                            if bid.starts_with("MPSP") {
                                is_podcast = true;
                            } else if bid.starts_with("UC") {
                                if artist_id.is_none() {
                                    artist_id = Some(bid.to_string());
                                }
                                if !txt.is_empty() && !artist_names.iter().any(|x| x == txt) {
                                    artist_names.push(txt.to_string());
                                }
                                continue;
                            } else if bid.starts_with("MPREb_") && album_id.is_none() {
                                album_id = Some(bid.to_string());
                                if !txt.is_empty() {
                                    album = txt.to_string();
                                }
                                continue;
                            }
                        }

                        if txt.is_empty()
                            || txt == "•"
                            || txt == "·"
                            || txt == ","
                            || txt == "&"
                            || low == "ve"
                            || low == "and"
                        {
                            continue;
                        }
                        if txt.contains(':') && txt.chars().all(|c| c.is_ascii_digit() || c == ':') {
                            duration_sec = Self::parse_duration_text(txt);
                        } else if txt != "Song"
                            && txt != "Şarkı"
                            && txt != "Video"
                            && !txt.contains("views")
                            && !txt.contains("görüntüleme")
                            && !txt.contains("plays")
                            && !txt.contains("dinleme")
                            && !txt.contains("izlenme")
                        {
                            text_parts.push(txt.to_string());
                        }
                    }
                }
            }
        }

        if is_podcast {
            return None;
        }

        let mut artist = artist_names.join(", ");
        if artist.is_empty() {
            if let Some(a) = text_parts.first() {
                artist = a.clone();
            }
        }
        if album.is_empty() && text_parts.len() > 1 {
            album = text_parts[1].clone();
        }

        if duration_sec == 0 {
            if let Some(dur_text) = item
                .pointer("/fixedColumns/0/musicResponsiveListItemFixedColumnRenderer/text/runs/0/text")
                .and_then(|v| v.as_str())
            {
                duration_sec = Self::parse_duration_text(dur_text);
            }
        }

        let thumbnail = Self::find_best_thumbnail(
            item.pointer("/thumbnail/musicThumbnailRenderer/thumbnail/thumbnails")
                .unwrap_or(&Value::Null),
            data_saver,
        );

        Some(Track {
            id: video_id,
            title,
            artist: if artist.is_empty() { "Bilinmeyen Sanatçı".to_string() } else { artist },
            album,
            duration_sec,
            thumbnail,
            artist_id,
            album_id,
        })
    }

    fn extract_playlist_panel_tracks(val: &Value, out: &mut Vec<Track>, data_saver: bool) {
        match val {
            Value::Object(map) => {
                if let Some(pvr) = map.get("playlistPanelVideoRenderer") {
                    if let Some(id) = pvr.get("videoId").and_then(|v| v.as_str()) {
                        let title = pvr
                            .pointer("/title/runs/0/text")
                            .and_then(|v| v.as_str())
                            .unwrap_or("Bilinmeyen")
                            .to_string();
                        let artist = pvr
                            .pointer("/shortBylineText/runs/0/text")
                            .and_then(|v| v.as_str())
                            .unwrap_or("Bilinmeyen Sanatçı")
                            .to_string();
                        let artist_id = pvr
                            .pointer("/shortBylineText/runs/0/navigationEndpoint/browseEndpoint/browseId")
                            .and_then(|v| v.as_str())
                            .filter(|s| s.starts_with("UC"))
                            .map(|s| s.to_string());
                        let dur = pvr
                            .pointer("/lengthText/runs/0/text")
                            .and_then(|v| v.as_str())
                            .map(Self::parse_duration_text)
                            .unwrap_or(0);
                        let thumbnail = Self::find_best_thumbnail(
                            pvr.pointer("/thumbnail/thumbnails").unwrap_or(&Value::Null),
                            data_saver,
                        );
                        out.push(Track {
                            id: id.to_string(),
                            title,
                            artist,
                            album: String::new(),
                            duration_sec: dur,
                            thumbnail,
                            artist_id,
                            album_id: None,
                        });
                    }
                }
                for v in map.values() {
                    Self::extract_playlist_panel_tracks(v, out, data_saver);
                }
            }
            Value::Array(arr) => {
                for v in arr {
                    Self::extract_playlist_panel_tracks(v, out, data_saver);
                }
            }
            _ => {}
        }
    }

    fn extract_browse_cards_recursive(
        val: &Value,
        artists: &mut Vec<HomeCard>,
        albums: &mut Vec<HomeCard>,
        playlists: &mut Vec<HomeCard>,
        data_saver: bool,
    ) {
        match val {
            Value::Object(map) => {
                if let Some(mrlir) = map.get("musicResponsiveListItemRenderer") {
                    if let Some(bid) = mrlir
                        .pointer("/navigationEndpoint/browseEndpoint/browseId")
                        .and_then(|v| v.as_str())
                    {
                        let title = mrlir
                            .pointer("/flexColumns/0/musicResponsiveListItemFlexColumnRenderer/text/runs/0/text")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string();
                        let subtitle = mrlir
                            .pointer("/flexColumns/1/musicResponsiveListItemFlexColumnRenderer/text/runs")
                            .and_then(|v| v.as_array())
                            .map(|runs| {
                                runs.iter()
                                    .filter_map(|r| r.get("text").and_then(|t| t.as_str()))
                                    .collect::<String>()
                            })
                            .unwrap_or_default();
                        let thumbnail = Self::find_best_thumbnail(
                            mrlir
                                .pointer("/thumbnail/musicThumbnailRenderer/thumbnail/thumbnails")
                                .unwrap_or(&Value::Null),
                            data_saver,
                        );
                        if !title.is_empty() {
                            let sub_low = subtitle.to_lowercase();
                            if bid.starts_with("UC") {
                                // Filter out ordinary YouTube user profiles (`Profil • @...`) so only real Artists appear!
                                if !sub_low.contains("profil")
                                    && !sub_low.contains("profile")
                                    && !subtitle.contains('@')
                                {
                                    artists.push(HomeCard {
                                        id: bid.to_string(),
                                        title,
                                        subtitle,
                                        thumbnail,
                                        kind: "artist".to_string(),
                                    });
                                }
                            } else if bid.starts_with("MPREb_") {
                                albums.push(HomeCard {
                                    id: bid.to_string(),
                                    title,
                                    subtitle,
                                    thumbnail,
                                    kind: "album".to_string(),
                                });
                            } else if (bid.starts_with("VL") || bid.starts_with("PL") || bid.starts_with("RDCLAK"))
                                && !sub_low.contains("podcast")
                            {
                                playlists.push(HomeCard {
                                    id: bid.to_string(),
                                    title,
                                    subtitle,
                                    thumbnail,
                                    kind: "playlist".to_string(),
                                });
                            }
                        }
                    }
                }
                for v in map.values() {
                    Self::extract_browse_cards_recursive(v, artists, albums, playlists, data_saver);
                }
            }
            Value::Array(arr) => {
                for v in arr {
                    Self::extract_browse_cards_recursive(v, artists, albums, playlists, data_saver);
                }
            }
            _ => {}
        }
    }

    fn extract_home_sections(val: &Value, out: &mut Vec<HomeSection>, data_saver: bool) {
        match val {
            Value::Object(map) => {
                if let Some(shelf) = map.get("musicCarouselShelfRenderer") {
                    let title = shelf
                        .pointer("/header/musicCarouselShelfBasicHeaderRenderer/title/runs/0/text")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Keşfet")
                        .to_string();

                    let mut items = Vec::new();
                    if let Some(contents) = shelf.get("contents").and_then(|v| v.as_array()) {
                        for c in contents {
                            if let Some(two_row) = c.get("musicTwoRowItemRenderer") {
                                if let Some(card) = Self::parse_two_row(two_row, data_saver) {
                                    items.push(card);
                                }
                            } else if let Some(mrlir) = c.get("musicResponsiveListItemRenderer") {
                                if let Some(t) = Self::parse_mrlir(mrlir, data_saver) {
                                    items.push(HomeCard {
                                        id: t.id,
                                        title: t.title,
                                        subtitle: t.artist,
                                        thumbnail: t.thumbnail,
                                        kind: "track".to_string(),
                                    });
                                }
                            }
                        }
                    }

                    if !items.is_empty() && out.len() < 14 {
                        out.push(HomeSection { title, items });
                    }
                }
                for v in map.values() {
                    Self::extract_home_sections(v, out, data_saver);
                }
            }
            Value::Array(arr) => {
                for v in arr {
                    Self::extract_home_sections(v, out, data_saver);
                }
            }
            _ => {}
        }
    }

    fn parse_two_row(item: &Value, data_saver: bool) -> Option<HomeCard> {
        let title = item
            .pointer("/title/runs/0/text")
            .and_then(|v| v.as_str())?
            .to_string();

        let subtitle = item
            .pointer("/subtitle/runs")
            .and_then(|v| v.as_array())
            .map(|runs| {
                runs.iter()
                    .filter_map(|r| r.get("text").and_then(|t| t.as_str()))
                    .collect::<String>()
            })
            .unwrap_or_default();

        let thumbnail = Self::find_best_thumbnail(
            item.pointer("/thumbnailRenderer/musicThumbnailRenderer/thumbnail/thumbnails")
                .unwrap_or(&Value::Null),
            data_saver,
        );

        if let Some(vid) = item
            .pointer("/navigationEndpoint/watchEndpoint/videoId")
            .and_then(|v| v.as_str())
        {
            return Some(HomeCard {
                id: vid.to_string(),
                title,
                subtitle,
                thumbnail,
                kind: "track".to_string(),
            });
        }

        if let Some(bid) = item
            .pointer("/navigationEndpoint/browseEndpoint/browseId")
            .and_then(|v| v.as_str())
        {
            if bid.starts_with("UC") {
                return Some(HomeCard {
                    id: bid.to_string(),
                    title,
                    subtitle,
                    thumbnail,
                    kind: "artist".to_string(),
                });
            }
            if bid.starts_with("MPREb_") {
                return Some(HomeCard {
                    id: bid.to_string(),
                    title,
                    subtitle,
                    thumbnail,
                    kind: "album".to_string(),
                });
            }
            if bid.starts_with("VL") || bid.starts_with("PL") || bid.starts_with("RDCLAK") {
                return Some(HomeCard {
                    id: bid.to_string(),
                    title,
                    subtitle,
                    thumbnail,
                    kind: "playlist".to_string(),
                });
            }
        }

        None
    }
}
