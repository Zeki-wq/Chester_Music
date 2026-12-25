mod db;
mod discord;
mod import;
mod innertube;
mod models;
mod server;

use db::Database;
use discord::{DiscordCmd, DiscordRpc};
use innertube::InnerTube;
use models::{
    AppSettings, ArtistProfile, DeviceLinkInfo, DownloadedTrack, HomeSection, LyricsResult,
    PlayerState, Playlist, RemoteCollection, SearchResults, Track, UpdateCheckResult,
};
use server::LocalServerState;
use std::sync::Arc;
use tauri::{Emitter, Manager, State};
use tokio::sync::OnceCell;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tauri::{
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    WindowEvent,
};

pub struct AppState {
    pub db: Arc<Database>,
    pub yt: InnerTube,
    pub discord: Arc<DiscordRpc>,
    pub server: OnceCell<LocalServerState>,
}

#[tauri::command]
async fn get_server_port(state: State<'_, AppState>) -> Result<u16, String> {
    state
        .server
        .get()
        .map(|s| s.port)
        .ok_or_else(|| "Local server not ready".to_string())
}

#[tauri::command]
async fn search_music(state: State<'_, AppState>, query: String) -> Result<SearchResults, String> {
    let settings = state.db.get_settings();
    state.yt.search(&query, settings.data_saver).await
}

#[tauri::command]
async fn get_home(state: State<'_, AppState>) -> Result<Vec<HomeSection>, String> {
    let settings = state.db.get_settings();
    state.yt.get_home(settings.data_saver).await
}

#[tauri::command]
async fn get_charts(state: State<'_, AppState>) -> Result<(Vec<Track>, Vec<HomeSection>), String> {
    let settings = state.db.get_settings();
    state.yt.get_charts(settings.data_saver).await
}

#[tauri::command]
async fn get_new_releases(state: State<'_, AppState>) -> Result<Vec<HomeSection>, String> {
    let settings = state.db.get_settings();
    state.yt.get_new_releases(settings.data_saver).await
}

#[tauri::command]
fn get_platform() -> &'static str {
    #[cfg(target_os = "android")]
    {
        "android"
    }
    #[cfg(target_os = "ios")]
    {
        "ios"
    }
    #[cfg(target_os = "windows")]
    {
        "windows"
    }
    #[cfg(target_os = "macos")]
    {
        "macos"
    }
    #[cfg(target_os = "linux")]
    {
        "linux"
    }
}

#[tauri::command]
async fn get_artist(state: State<'_, AppState>, artist_id: String) -> Result<ArtistProfile, String> {
    let settings = state.db.get_settings();
    state.yt.get_artist(&artist_id, settings.data_saver).await
}

#[tauri::command]
async fn find_artist_id(state: State<'_, AppState>, name: String) -> Result<String, String> {
    state.yt.find_artist_id_by_name(&name).await
}

#[tauri::command]
async fn get_collection(
    state: State<'_, AppState>,
    collection_id: String,
) -> Result<RemoteCollection, String> {
    let settings = state.db.get_settings();
    state.yt.get_collection(&collection_id, settings.data_saver).await
}

#[tauri::command]
async fn get_remote_playlist(
    state: State<'_, AppState>,
    playlist_id: String,
) -> Result<(String, String, Vec<Track>), String> {
    let settings = state.db.get_settings();
    state.yt.get_playlist(&playlist_id, settings.data_saver).await
}

#[tauri::command]
async fn get_radio_queue(
    state: State<'_, AppState>,
    video_id: String,
) -> Result<Vec<Track>, String> {
    let settings = state.db.get_settings();
    state.yt.get_radio_queue(&video_id, settings.data_saver).await
}

#[tauri::command]
async fn get_lyrics(
    state: State<'_, AppState>,
    title: String,
    artist: String,
    duration_sec: u64,
) -> Result<LyricsResult, String> {
    Ok(state.yt.get_lyrics(&title, &artist, duration_sec).await)
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> AppSettings {
    state.db.get_settings()
}

#[tauri::command]
fn save_settings(state: State<'_, AppState>, settings: AppSettings) -> Result<(), String> {
    state.discord.send(DiscordCmd::SetEnabled(settings.discord_rpc));
    state.db.save_settings(&settings)
}

#[tauri::command]
fn get_liked_tracks(state: State<'_, AppState>) -> Vec<Track> {
    state.db.get_liked_tracks()
}

#[tauri::command]
fn toggle_like(state: State<'_, AppState>, track: Track) -> Result<bool, String> {
    state.db.toggle_like(&track)
}

#[tauri::command]
fn get_history(state: State<'_, AppState>) -> Vec<Track> {
    state.db.get_history(30)
}

#[tauri::command]
fn record_history(state: State<'_, AppState>, track: Track) {
    state.db.record_history(&track);
}

#[tauri::command]
fn get_playlists(state: State<'_, AppState>) -> Vec<Playlist> {
    state.db.get_playlists()
}

#[tauri::command]
fn create_playlist(state: State<'_, AppState>, name: String) -> Result<Playlist, String> {
    state.db.create_playlist(name.trim(), "", "", None)
}

#[tauri::command]
fn delete_playlist(state: State<'_, AppState>, playlist_id: String) -> Result<(), String> {
    state.db.delete_playlist(&playlist_id)
}

#[tauri::command]
fn get_playlist_tracks(state: State<'_, AppState>, playlist_id: String) -> Vec<Track> {
    state.db.get_playlist_tracks(&playlist_id)
}

#[tauri::command]
fn add_tracks_to_playlist(
    state: State<'_, AppState>,
    playlist_id: String,
    tracks: Vec<Track>,
) -> Result<usize, String> {
    state.db.add_tracks_to_playlist(&playlist_id, &tracks)
}

#[tauri::command]
fn remove_track_from_playlist(
    state: State<'_, AppState>,
    playlist_id: String,
    track_id: String,
) -> Result<(), String> {
    state.db.remove_track_from_playlist(&playlist_id, &track_id)
}

#[tauri::command]
async fn import_playlist_url(state: State<'_, AppState>, url: String) -> Result<Playlist, String> {
    let settings = state.db.get_settings();
    let (title, cover, tracks) =
        import::import_playlist_from_url(&state.yt, &url, settings.data_saver).await?;
    let mut pl = state
        .db
        .create_playlist(&title, "", &cover, Some(&url))?;
    let count = state.db.add_tracks_to_playlist(&pl.id, &tracks)?;
    pl.track_count = count;
    if pl.thumbnail.is_empty() {
        if let Some(first) = tracks.first() {
            pl.thumbnail = first.thumbnail.clone();
        }
    }
    Ok(pl)
}

#[tauri::command]
async fn sync_player_state(
    state: State<'_, AppState>,
    player_state: PlayerState,
) -> Result<(), String> {
    if let Some(ref track) = player_state.current_track {
        state.discord.send(DiscordCmd::Update {
            track: track.clone(),
            is_playing: player_state.is_playing,
            position_sec: player_state.position_sec,
        });
    } else {
        state.discord.send(DiscordCmd::Clear);
    }

    if let Some(srv) = state.server.get() {
        srv.update_player_state(player_state).await;
    }
    Ok(())
}

#[tauri::command]
fn get_device_link_info(state: State<'_, AppState>) -> Result<DeviceLinkInfo, String> {
    state
        .server
        .get()
        .map(|s| s.get_device_link_info())
        .ok_or_else(|| "Yerel sunucu henüz hazır değil.".to_string())
}

#[tauri::command]
fn get_downloads(state: State<'_, AppState>) -> Vec<DownloadedTrack> {
    state.db.get_downloads()
}

#[tauri::command]
async fn download_track(state: State<'_, AppState>, track: Track) -> Result<DownloadedTrack, String> {
    let settings = state.db.get_settings();
    let info = state
        .yt
        .resolve_stream(&track.id, &settings.audio_quality)
        .await?;

    // Download in bounded 512KB chunks (YouTube rejects open-ended requests with 403)
    const CHUNK: u64 = 512 * 1024;
    let mut all_bytes: Vec<u8> = Vec::new();
    let mut offset: u64 = 0;
    let mut total_size: Option<u64> = info.content_length;

    loop {
        let mut end = offset + CHUNK - 1;
        if let Some(total) = total_size {
            if offset >= total {
                break;
            }
            end = end.min(total - 1);
        }

        let resp = state
            .yt
            .http_client()
            .get(&info.stream_url)
            .header(reqwest::header::USER_AGENT, &info.user_agent)
            .header(reqwest::header::RANGE, format!("bytes={}-{}", offset, end))
            .send()
            .await
            .map_err(|e| format!("İndirme hatası: {}", e))?;

        if !resp.status().is_success() {
            return Err(format!("Sunucu hatası: {}", resp.status()));
        }

        if total_size.is_none() {
            if let Some(cr) = resp
                .headers()
                .get(reqwest::header::CONTENT_RANGE)
                .and_then(|v| v.to_str().ok())
            {
                if let Some(t) = cr.split('/').nth(1).and_then(|s| s.parse::<u64>().ok()) {
                    total_size = Some(t);
                }
            }
        }

        let chunk = resp.bytes().await.map_err(|e| e.to_string())?;
        if chunk.is_empty() {
            break;
        }
        all_bytes.extend_from_slice(&chunk);
        offset += chunk.len() as u64;

        if let Some(total) = total_size {
            if offset >= total {
                break;
            }
        } else if (chunk.len() as u64) < CHUNK {
            break;
        }
    }

    let ext = if info.mime_type.contains("webm") { "webm" } else { "m4a" };
    let file_path = state.db.downloads_dir.join(format!("{}.{}", track.id, ext));
    tokio::fs::write(&file_path, &all_bytes)
        .await
        .map_err(|e| e.to_string())?;

    state.db.save_download(
        &track,
        file_path.to_string_lossy().as_ref(),
        all_bytes.len() as u64,
    )
}

#[tauri::command]
fn delete_download(state: State<'_, AppState>, video_id: String) -> Result<(), String> {
    state.db.delete_download(&video_id)
}

#[tauri::command]
async fn download_and_install_update(state: State<'_, AppState>, url: String) -> Result<(), String> {
    let resp = state
        .yt
        .http_client()
        .get(&url)
        .header("User-Agent", "ChesterMusic/3.1")
        .send()
        .await
        .map_err(|e| format!("Güncelleme indirilemedi: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!("İndirme HTTP {}", resp.status()));
    }
    let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
    let path = std::env::temp_dir().join("ChesterMusic-Setup-Update.exe");
    tokio::fs::write(&path, &bytes)
        .await
        .map_err(|e| e.to_string())?;

    #[cfg(target_os = "windows")]
    {
        std::process::Command::new(&path)
            .spawn()
            .map_err(|e| format!("Kurulum başlatılamadı: {}", e))?;
    }
    Ok(())
}

#[tauri::command]
async fn check_updates(state: State<'_, AppState>) -> Result<UpdateCheckResult, String> {
    let current = env!("CARGO_PKG_VERSION").to_string();
    let resp = state
        .yt
        .http_client()
        .get("https://api.github.com/repos/Zeki-wq/Chester_Music/releases/latest")
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", "ChesterMusic/3.7")
        .send()
        .await
        .map_err(|e| e.to_string())?;

    if !resp.status().is_success() {
        return Err(format!(
            "Güncelleme sunucusuna ulaşılamadı (HTTP {})",
            resp.status().as_u16()
        ));
    }

    let val: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    let tag = val
        .get("tag_name")
        .and_then(|v| v.as_str())
        .unwrap_or(&current)
        .trim_start_matches('v')
        .to_string();
    let release_url = val
        .get("html_url")
        .and_then(|v| v.as_str())
        .unwrap_or("https://github.com/Zeki-wq/Chester_Music/releases")
        .to_string();
    let notes = val
        .get("body")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let wanted_ext = if cfg!(target_os = "android") {
        ".apk"
    } else if cfg!(target_os = "windows") {
        ".exe"
    } else if cfg!(target_os = "linux") {
        ".AppImage"
    } else {
        ".ipa"
    };

    let download_url = val
        .get("assets")
        .and_then(|a| a.as_array())
        .and_then(|arr| {
            arr.iter().find_map(|asset| {
                let name = asset.get("name")?.as_str()?;
                if name.ends_with(wanted_ext) {
                    asset
                        .get("browser_download_url")?
                        .as_str()
                        .map(|s| s.to_string())
                } else {
                    None
                }
            })
        });

    Ok(UpdateCheckResult {
        has_update: tag != current && !tag.is_empty(),
        current_version: current,
        latest_version: tag,
        release_url,
        download_url,
        notes,
    })
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let mut builder = tauri::Builder::default().plugin(tauri_plugin_opener::init());

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        builder = builder.plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ));
    }

    builder = builder.setup(move |app| {
        let data_dir = app
            .path()
            .app_local_data_dir()
            .unwrap_or_else(|_| {
                dirs::data_local_dir()
                    .unwrap_or_else(|| std::path::PathBuf::from("."))
                    .join("ChesterMusic")
            });
        let db = Arc::new(Database::open_in(data_dir).expect("Failed to open Chester Music database"));
        let settings = db.get_settings();
        let discord = Arc::new(DiscordRpc::new(settings.discord_rpc));
        let yt = InnerTube::new();

        app.manage(AppState {
            db: db.clone(),
            yt: yt.clone(),
            discord,
            server: OnceCell::new(),
        });

        let handle = app.handle().clone();
        let yt_clone = yt.clone();
        let db_clone = db.clone();

        tauri::async_runtime::spawn(async move {
            if let Ok(srv) = server::start_local_server(db_clone, yt_clone, handle.clone()).await {
                let st = handle.state::<AppState>();
                let _ = st.server.set(srv);
                let _ = handle.emit("server-ready", ());
            }
        });

        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            let show_i = MenuItem::with_id(app, "show", "Chester Music'i Aç", true, None::<&str>)?;
            let toggle_i = MenuItem::with_id(app, "toggle", "Oynat / Duraklat", true, None::<&str>)?;
            let next_i = MenuItem::with_id(app, "next", "Sonraki Şarkı", true, None::<&str>)?;
            let quit_i = MenuItem::with_id(app, "quit", "Çıkış", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show_i, &toggle_i, &next_i, &quit_i])?;

            let mut tray_builder = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("Chester Music");
            if let Some(icon) = app.default_window_icon() {
                tray_builder = tray_builder.icon(icon.clone());
            }
            let _tray = tray_builder
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => {
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.set_focus();
                        }
                    }
                    "toggle" => {
                        let _ = app.emit("remote-command", serde_json::json!({"type": "toggle"}));
                    }
                    "next" => {
                        let _ = app.emit("remote-command", serde_json::json!({"type": "next"}));
                    }
                    "quit" => {
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        if let Some(w) = tray.app_handle().get_webview_window("main") {
                            let _ = w.show();
                            let _ = w.set_focus();
                        }
                    }
                })
                .build(app)?;
        }

        Ok(())
    });

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        builder = builder.on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let st = window.state::<AppState>();
                if st.db.get_settings().minimize_to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        });
    }

    builder
        .invoke_handler(tauri::generate_handler![
            get_server_port,
            get_platform,
            search_music,
            get_home,
            get_charts,
            get_new_releases,
            get_artist,
            find_artist_id,
            get_collection,
            get_remote_playlist,
            get_radio_queue,
            get_lyrics,
            get_settings,
            save_settings,
            get_liked_tracks,
            toggle_like,
            get_history,
            record_history,
            get_playlists,
            create_playlist,
            delete_playlist,
            get_playlist_tracks,
            add_tracks_to_playlist,
            remove_track_from_playlist,
            import_playlist_url,
            sync_player_state,
            get_device_link_info,
            get_downloads,
            download_track,
            delete_download,
            download_and_install_update,
            check_updates,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Chester Music");
}
