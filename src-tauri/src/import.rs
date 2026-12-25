use crate::innertube::InnerTube;
use crate::models::Track;
use regex::Regex;
use serde_json::Value;

pub async fn import_playlist_from_url(
    yt: &InnerTube,
    url: &str,
    data_saver: bool,
) -> Result<(String, String, Vec<Track>), String> {
    let trimmed = url.trim();
    if trimmed.contains("spotify.com/playlist/") {
        import_spotify_playlist(yt, trimmed, data_saver).await
    } else if trimmed.contains("youtube.com") || trimmed.contains("youtu.be") {
        import_youtube_playlist(yt, trimmed, data_saver).await
    } else {
        Err("Geçerli bir YouTube, YouTube Music veya Spotify çalma listesi linki girin.".to_string())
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
        .ok_or_else(|| "Link içinde çalma listesi kimliği (list=...) bulunamadı.".to_string())?;

    yt.get_playlist(list_id, data_saver).await
}

async fn import_spotify_playlist(
    yt: &InnerTube,
    url: &str,
    data_saver: bool,
) -> Result<(String, String, Vec<Track>), String> {
    let re = Regex::new(r"spotify\.com/playlist/([a-zA-Z0-9]+)").unwrap();
    let playlist_id = re
        .captures(url)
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
        .ok_or_else(|| "Spotify çalma listesi verisi okunamadı (liste herkese açık olmalı).".to_string())?;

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

    let queries: Vec<String> = track_list
        .iter()
        .take(50)
        .filter_map(|item| {
            let name = item.get("title")?.as_str()?;
            let artist = item.get("subtitle").and_then(|v| v.as_str()).unwrap_or("");
            Some(format!("{} {}", name, artist))
        })
        .collect();

    let mut matched = Vec::new();
    for chunk in queries.chunks(5) {
        let futs = chunk.iter().map(|q| yt.search(q, data_saver));
        let results = futures_util::future::join_all(futs).await;
        for res in results {
            if let Ok(sr) = res {
                if let Some(first) = sr.tracks.into_iter().next() {
                    matched.push(first);
                }
            }
        }
    }

    if matched.is_empty() {
        return Err("Spotify listesindeki şarkılar eşleştirilemedi.".to_string());
    }

    Ok((title, cover, matched))
}
