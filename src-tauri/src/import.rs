use crate::innertube::InnerTube;
use crate::models::{ImportProgress, ProfileImportPreview, ProfilePlaylistPreview, Track};
use regex::Regex;
use serde_json::Value;
use std::collections::HashSet;
use tauri::{AppHandle, Emitter};

pub async fn import_playlist_from_url(
    yt: &InnerTube,
    url: &str,
    data_saver: bool,
    app: &AppHandle,
) -> Result<(String, String, Vec<Track>), String> {
    let trimmed = url.trim();
    if trimmed.contains("spotify.com/playlist/")
        || trimmed.contains("spotify.link/")
        || trimmed.contains("spotify.app.link/")
    {
        import_spotify_playlist(yt, trimmed, data_saver, app).await
    } else if trimmed.contains("youtube.com") || trimmed.contains("youtu.be") {
        let _ = app.emit(
            "import-progress",
            ImportProgress {
                current: 0,
                total: 0,
                stage: "Çalma listesi okunuyor...".to_string(),
            },
        );
        import_youtube_playlist(yt, trimmed, data_saver).await
    } else {
        Err("Geçerli bir Spotify veya YouTube çalma listesi linki girin.".to_string())
    }
}

pub async fn preview_profile_from_url(
    yt: &InnerTube,
    url: &str,
    data_saver: bool,
) -> Result<ProfileImportPreview, String> {
    let trimmed = url.trim();
    if trimmed.contains("youtube.com") || trimmed.contains("youtu.be") {
        yt.get_channel_playlists(trimmed, data_saver).await
    } else if trimmed.contains("spotify.com/user/") {
        preview_spotify_profile(yt, trimmed).await
    } else {
        Err("Geçerli bir YouTube veya Spotify profil linki girin.".to_string())
    }
}

async fn import_youtube_playlist(
    yt: &InnerTube,
    url: &str,
    data_saver: bool,
) -> Result<(String, String, Vec<Track>), String> {
    let re = Regex::new(r"[?&]list=([a-zA-Z0-9_-]+)").unwrap();
    let list_id = re
        .captures(url)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str())
        .ok_or_else(|| "Link içinde çalma listesi kimliği bulunamadı.".to_string())?;

    yt.get_playlist(list_id, data_saver).await
}

struct SpotifyTrackSeed {
    title: String,
    artist: String,
    duration_sec: u64,
}

async fn import_spotify_playlist(
    yt: &InnerTube,
    url: &str,
    data_saver: bool,
    app: &AppHandle,
) -> Result<(String, String, Vec<Track>), String> {
    let _ = app.emit(
        "import-progress",
        ImportProgress {
            current: 0,
            total: 0,
            stage: "Liste alınıyor...".to_string(),
        },
    );

    // Resolve short spotify.link URLs if needed
    let mut resolved_url = url.to_string();
    if url.contains("spotify.link/") || url.contains("spotify.app.link/") {
        if let Ok(resp) = yt.http_client().get(url).send().await {
            resolved_url = resp.url().to_string();
        }
    }

    let re = Regex::new(r"spotify\.com/(?:intl-[a-z-]+/)?(?:user/[^/]+/)?playlist/([a-zA-Z0-9]+)")
        .unwrap();
    let playlist_id = re
        .captures(&resolved_url)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str())
        .ok_or_else(|| "Geçersiz Spotify çalma listesi linki.".to_string())?;

    let embed_url = format!("https://open.spotify.com/embed/playlist/{}", playlist_id);
    let html = yt
        .http_client()
        .get(&embed_url)
        .send()
        .await
        .map_err(|e| format!("Spotify sayfasına ulaşılamadı: {}", e))?
        .text()
        .await
        .map_err(|e| e.to_string())?;

    let next_data_re =
        Regex::new(r#"<script id="__NEXT_DATA__" type="application/json">(.*?)</script>"#).unwrap();
    let json_str = next_data_re
        .captures(&html)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str())
        .ok_or_else(|| "Spotify çalma listesi okunamadı (liste herkese açık olmalı).".to_string())?;

    let data: Value = serde_json::from_str(json_str).map_err(|e| e.to_string())?;
    let entity = data
        .pointer("/props/pageProps/state/data/entity")
        .ok_or_else(|| "Spotify liste içeriği bulunamadı.".to_string())?;

    let title = entity
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("Spotify Listesi")
        .to_string();

    let cover = entity
        .pointer("/coverArt/sources/0/url")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let track_list = entity
        .get("trackList")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "Listede şarkı bulunamadı.".to_string())?;

    let seeds: Vec<SpotifyTrackSeed> = track_list
        .iter()
        .filter_map(|item| {
            let name = item.get("title")?.as_str()?.trim().to_string();
            if name.is_empty() {
                return None;
            }
            let artist = item
                .get("subtitle")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .replace('\u{00a0}', " ")
                .trim()
                .to_string();
            let duration_ms = item.get("duration").and_then(|v| v.as_u64()).unwrap_or(0);
            Some(SpotifyTrackSeed {
                title: name,
                artist,
                duration_sec: duration_ms / 1000,
            })
        })
        .collect();

    let total = seeds.len();
    let mut matched = Vec::with_capacity(total);
    let mut seen_ids = HashSet::new();
    let mut done = 0usize;

    let _ = app.emit(
        "import-progress",
        ImportProgress {
            current: 0,
            total,
            stage: format!("Şarkılar eşleştiriliyor (0/{})", total),
        },
    );

    for chunk in seeds.chunks(6) {
        let futs = chunk
            .iter()
            .map(|seed| match_spotify_seed(yt, seed, data_saver));
        let results = futures_util::future::join_all(futs).await;
        for res in results {
            done += 1;
            if let Some(track) = res {
                if seen_ids.insert(track.id.clone()) {
                    matched.push(track);
                }
            }
        }
        let _ = app.emit(
            "import-progress",
            ImportProgress {
                current: done,
                total,
                stage: format!("Şarkılar eşleştiriliyor ({}/{})", done, total),
            },
        );
    }

    if matched.is_empty() {
        return Err("Listedeki şarkılar eşleştirilemedi.".to_string());
    }

    Ok((title, cover, matched))
}

async fn match_spotify_seed(
    yt: &InnerTube,
    seed: &SpotifyTrackSeed,
    data_saver: bool,
) -> Option<Track> {
    let clean_title = strip_title_noise(&seed.title);
    let primary_artist = seed
        .artist
        .split(',')
        .next()
        .unwrap_or(&seed.artist)
        .trim();

    let query = if primary_artist.is_empty() {
        clean_title.clone()
    } else {
        format!("{} {}", clean_title, primary_artist)
    };

    // 1) Official Songs-only search first (avoids music videos, live clips, slowed/reverb uploads)
    let mut candidates = yt
        .search_songs_only(&query, data_saver)
        .await
        .unwrap_or_default();
    let songs_count = candidates.len();

    // 2) If Songs-only yielded no strong match, also query general search (catches classic rap / indie uploads)
    let best_song_score = candidates
        .iter()
        .map(|c| score_candidate(seed, c, true))
        .max()
        .unwrap_or(-100);

    if candidates.is_empty() || best_song_score < 55 {
        if let Ok(sr) = yt.search(&query, data_saver).await {
            let mut seen: HashSet<String> = candidates.iter().map(|c| c.id.clone()).collect();
            for t in sr.tracks.into_iter().take(12) {
                if seen.insert(t.id.clone()) {
                    candidates.push(t);
                }
            }
        }
    }

    if candidates.is_empty() {
        return None;
    }

    // Rank candidates using multi-criteria similarity (title, artist, duration proximity, variant filter)
    candidates
        .into_iter()
        .enumerate()
        .max_by_key(|(idx, cand)| {
            let is_song_tab = *idx < songs_count;
            let s = score_candidate(seed, cand, is_song_tab);
            // Small tie-breaker favoring earlier YouTube Music rank
            s * 100 - (*idx as i32)
        })
        .map(|(_, track)| track)
}

fn score_candidate(seed: &SpotifyTrackSeed, cand: &Track, from_songs_tab: bool) -> i32 {
    let mut score: i32 = if from_songs_tab { 10 } else { 0 };

    let s_title_raw = fold_text(&seed.title);
    let c_title_raw = fold_text(&cand.title);
    let s_title = fold_text(&strip_title_noise(&seed.title));
    let c_title = fold_text(&strip_title_noise(&cand.title));

    // Title matching (up to +45)
    if !s_title.is_empty() && s_title == c_title {
        score += 45;
    } else if !s_title.is_empty() && (c_title.contains(&s_title) || s_title.contains(&c_title)) {
        score += 32;
    } else {
        score += (token_overlap(&s_title, &c_title) * 32.0) as i32;
    }

    // Artist matching (up to +30)
    let seed_artists: Vec<String> = seed
        .artist
        .split([',', '&', '•'])
        .map(fold_text)
        .filter(|s| s.len() >= 2)
        .collect();
    let c_artist = fold_text(&cand.artist);
    let c_combined = format!("{} {}", c_artist, c_title_raw);

    if let Some(primary) = seed_artists.first() {
        if c_artist == *primary || c_artist.contains(primary) || primary.contains(&c_artist) {
            score += 30;
        } else if c_combined.contains(primary) {
            score += 20;
        } else {
            let best_art = seed_artists
                .iter()
                .map(|a| (token_overlap(a, &c_artist) * 24.0) as i32)
                .max()
                .unwrap_or(0);
            score += best_art;
        }
    }

    // Duration proximity using Spotify's exact duration (up to +25 / down to -45)
    if seed.duration_sec > 0 && cand.duration_sec > 0 {
        let diff = seed.duration_sec.abs_diff(cand.duration_sec);
        if diff <= 4 {
            score += 25;
        } else if diff <= 10 {
            score += 18;
        } else if diff <= 20 {
            score += 8;
        } else if diff <= 40 {
            score -= 5;
        } else if diff <= 90 {
            score -= 25;
        } else {
            score -= 45;
        }
    }

    // Unwanted variant filter (penalize remix/slowed/live/cover/karaoke unless explicitly requested)
    const VARIANTS: &[&str] = &[
        "remix",
        "slowed",
        "sped up",
        "speed up",
        "nightcore",
        "8d",
        "karaoke",
        "instrumental",
        "enstrumantal",
        "cover",
        "live",
        "konser",
        "canli",
        "akustik",
        "acoustic",
        "mashup",
        "reverb",
        "bass boosted",
        "1 hour",
        "1 saat",
        "loop",
        "edit",
    ];
    for kw in VARIANTS {
        let seed_wants = s_title_raw.contains(kw);
        let cand_has = c_title_raw.contains(kw) || c_artist.contains(kw);
        if !seed_wants && cand_has {
            score -= 36;
        } else if seed_wants && cand_has {
            score += 14;
        }
    }

    score
}

fn strip_title_noise(input: &str) -> String {
    let re_parens = Regex::new(
        r"(?i)\s*[\(\[]\s*(feat\.?|ft\.?|with|prod\.?|official|video|audio|lyrics|hd|4k|remaster(?:ed)?|radio edit|explicit|clean|album version|single version)[^\)\]]*[\)\]]",
    )
    .unwrap();
    let re_dash = Regex::new(
        r"(?i)\s*-\s*(remaster(?:ed)?(?:\s*\d{4})?|radio edit|single version|album version|explicit|bonus track|official audio).*$",
    )
    .unwrap();
    let s = re_parens.replace_all(input, "");
    let s = re_dash.replace_all(&s, "");
    s.trim().to_string()
}

fn fold_text(s: &str) -> String {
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

fn token_overlap(a: &str, b: &str) -> f32 {
    let ta: HashSet<&str> = a.split_whitespace().filter(|w| w.len() >= 2).collect();
    let tb: HashSet<&str> = b.split_whitespace().filter(|w| w.len() >= 2).collect();
    if ta.is_empty() || tb.is_empty() {
        return 0.0;
    }
    let inter = ta.intersection(&tb).count() as f32;
    inter / (ta.len().max(tb.len()) as f32)
}

async fn preview_spotify_profile(
    yt: &InnerTube,
    url: &str,
) -> Result<ProfileImportPreview, String> {
    let re_user = Regex::new(r"spotify\.com/(?:intl-[a-z-]+/)?user/([^/?#]+)").unwrap();
    let user_id = re_user
        .captures(url)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str())
        .ok_or_else(|| "Geçersiz Spotify profil linki.".to_string())?;

    let profile_url = format!("https://open.spotify.com/user/{}", user_id);
    let html = yt
        .http_client()
        .get(&profile_url)
        .send()
        .await
        .map_err(|e| format!("Spotify profiline ulaşılamadı: {}", e))?
        .text()
        .await
        .map_err(|e| e.to_string())?;

    let og_re = Regex::new(r#"<meta\s+property="og:title"\s+content="([^"]+)""#).unwrap();
    let profile_name = og_re
        .captures(&html)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| user_id.to_string());

    let pl_re = Regex::new(
        r"(?:open\.spotify\.com/(?:user/[^/\x22]+/)?playlist/|spotify:(?:user:[^:]+:)?playlist:)([a-zA-Z0-9]{22})",
    )
    .unwrap();

    let mut ids = Vec::new();
    let mut seen = HashSet::new();
    for cap in pl_re.captures_iter(&html) {
        if let Some(m) = cap.get(1) {
            let pid = m.as_str().to_string();
            if seen.insert(pid.clone()) {
                ids.push(pid);
                if ids.len() >= 15 {
                    break;
                }
            }
        }
    }

    if ids.is_empty() {
        return Err(
            "Bu Spotify profilinde herkese açık liste okunamadı. Çalma listesinin kendi linkini yapıştırarak doğrudan aktarabilirsin."
                .to_string(),
        );
    }

    let futs = ids.into_iter().map(|pid| {
        let http = yt.http_client().clone();
        async move {
            let pl_url = format!("https://open.spotify.com/playlist/{}", pid);
            let oembed_url = format!(
                "https://open.spotify.com/oembed?url={}",
                urlencoding::encode(&pl_url)
            );
            let mut title = "Spotify Listesi".to_string();
            let mut thumbnail = String::new();
            if let Ok(resp) = http.get(&oembed_url).send().await {
                if let Ok(v) = resp.json::<Value>().await {
                    if let Some(t) = v.get("title").and_then(|x| x.as_str()) {
                        title = t.to_string();
                    }
                    if let Some(th) = v.get("thumbnail_url").and_then(|x| x.as_str()) {
                        thumbnail = th.to_string();
                    }
                }
            }
            ProfilePlaylistPreview {
                id: pid,
                title,
                subtitle: "Spotify".to_string(),
                thumbnail,
                url: pl_url,
                track_count: None,
            }
        }
    });

    let playlists: Vec<ProfilePlaylistPreview> = futures_util::future::join_all(futs).await;

    Ok(ProfileImportPreview {
        source: "spotify".to_string(),
        profile_name,
        playlists,
    })
}
