use crate::models::{
    AppSettings, ArtistStat, DownloadedTrack, LibrarySyncPayload, ListeningStats, Playlist,
    SyncLikedItem, SyncPlaylistItem, Track, TrackStat,
};
use rusqlite::{params, Connection};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub struct Database {
    conn: Mutex<Connection>,
    pub downloads_dir: PathBuf,
}

impl Database {
    pub fn open_in(base_dir: PathBuf) -> Result<Self, String> {
        let downloads_dir = base_dir.join("downloads");
        std::fs::create_dir_all(&downloads_dir).map_err(|e| e.to_string())?;
        let db_path = base_dir.join("chester.db");

        let conn = Connection::open(&db_path).map_err(|e| e.to_string())?;
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA synchronous = NORMAL;

            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS liked_tracks (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                artist TEXT NOT NULL,
                album TEXT NOT NULL,
                duration_sec INTEGER NOT NULL,
                thumbnail TEXT NOT NULL,
                added_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS history (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                artist TEXT NOT NULL,
                album TEXT NOT NULL,
                duration_sec INTEGER NOT NULL,
                thumbnail TEXT NOT NULL,
                played_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS downloads (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                artist TEXT NOT NULL,
                album TEXT NOT NULL,
                duration_sec INTEGER NOT NULL,
                thumbnail TEXT NOT NULL,
                file_path TEXT NOT NULL,
                file_size INTEGER NOT NULL,
                downloaded_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS playlists (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                description TEXT NOT NULL DEFAULT '',
                thumbnail TEXT NOT NULL DEFAULT '',
                source_url TEXT,
                created_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS playlist_tracks (
                playlist_id TEXT NOT NULL,
                position INTEGER NOT NULL,
                track_id TEXT NOT NULL,
                title TEXT NOT NULL,
                artist TEXT NOT NULL,
                album TEXT NOT NULL,
                duration_sec INTEGER NOT NULL,
                thumbnail TEXT NOT NULL,
                PRIMARY KEY (playlist_id, track_id)
            );

            CREATE TABLE IF NOT EXISTS sync_tombstones (
                entity_type TEXT NOT NULL,
                entity_id TEXT NOT NULL,
                deleted_at INTEGER NOT NULL,
                PRIMARY KEY (entity_type, entity_id)
            );

            CREATE TABLE IF NOT EXISTS play_stats (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                track_id TEXT NOT NULL,
                title TEXT NOT NULL,
                artist TEXT NOT NULL,
                thumbnail TEXT NOT NULL,
                listened_sec INTEGER NOT NULL,
                played_at INTEGER NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_play_stats_played_at ON play_stats(played_at);
            ",
        )
        .map_err(|e| e.to_string())?;

        // Safe additive column migration for sync timestamps
        let _ = conn.execute(
            "ALTER TABLE playlists ADD COLUMN updated_at INTEGER NOT NULL DEFAULT 0",
            [],
        );
        let _ = conn.execute(
            "UPDATE playlists SET updated_at = created_at WHERE updated_at = 0",
            [],
        );

        let db = Self {
            conn: Mutex::new(conn),
            downloads_dir,
        };

        // Lossless one-time merge from legacy v3.0-v3.5 folder (%LOCALAPPDATA%\ChesterMusic)
        if let Some(local_root) = dirs::data_local_dir() {
            let legacy_dir = local_root.join("ChesterMusic");
            if legacy_dir != base_dir && legacy_dir.join("chester.db").exists() {
                db.merge_legacy_dir(&legacy_dir);
            }
        }

        Ok(db)
    }

    pub fn get_or_create_device_id(&self) -> String {
        let conn = self.conn.lock().unwrap();
        if let Ok(id) = conn.query_row(
            "SELECT value FROM settings WHERE key = 'device_id'",
            [],
            |r| r.get::<_, String>(0),
        ) {
            if !id.is_empty() {
                return id;
            }
        }
        let id = format!("cm_{}", &uuid::Uuid::new_v4().simple().to_string()[..12]);
        let _ = conn.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES ('device_id', ?1)",
            params![id],
        );
        id
    }

    fn merge_legacy_dir(&self, legacy_dir: &Path) {
        let legacy_db = legacy_dir.join("chester.db");
        let Some(path_str) = legacy_db.to_str() else {
            return;
        };
        if let Ok(conn) = self.conn.lock() {
            let already_migrated: bool = conn
                .query_row(
                    "SELECT EXISTS(SELECT 1 FROM settings WHERE key = 'legacy_migrated_v1')",
                    [],
                    |r| r.get(0),
                )
                .unwrap_or(false);
            if already_migrated {
                return;
            }

            let escaped = path_str.replace('\'', "''");
            if conn
                .execute_batch(&format!("ATTACH DATABASE '{}' AS legacy;", escaped))
                .is_ok()
            {
                let _ = conn.execute_batch(
                    "
                    INSERT OR IGNORE INTO settings SELECT * FROM legacy.settings;
                    INSERT OR IGNORE INTO liked_tracks SELECT * FROM legacy.liked_tracks;
                    INSERT OR IGNORE INTO history SELECT * FROM legacy.history;
                    INSERT OR IGNORE INTO playlists (id, name, description, thumbnail, source_url, created_at, updated_at)
                        SELECT id, name, description, thumbnail, source_url, created_at, created_at FROM legacy.playlists;
                    INSERT OR IGNORE INTO playlist_tracks SELECT * FROM legacy.playlist_tracks;
                    INSERT OR IGNORE INTO downloads SELECT * FROM legacy.downloads;
                    DETACH DATABASE legacy;
                    ",
                );
                let _ = conn.execute(
                    "INSERT OR REPLACE INTO settings (key, value) VALUES ('legacy_migrated_v1', '1')",
                    [],
                );
            }
        }

        let legacy_dl = legacy_dir.join("downloads");
        if let Ok(entries) = std::fs::read_dir(&legacy_dl) {
            for entry in entries.flatten() {
                let dst = self.downloads_dir.join(entry.file_name());
                if !dst.exists() {
                    let _ = std::fs::copy(entry.path(), &dst);
                }
            }
        }
    }

    pub fn get_settings(&self) -> AppSettings {
        let conn = self.conn.lock().unwrap();
        let res: Result<String, _> = conn.query_row(
            "SELECT value FROM settings WHERE key = 'app_settings'",
            [],
            |row| row.get(0),
        );
        match res {
            Ok(json) => serde_json::from_str(&json).unwrap_or_default(),
            Err(_) => AppSettings::default(),
        }
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<(), String> {
        let conn = self.conn.lock().unwrap();
        let json = serde_json::to_string(settings).map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES ('app_settings', ?1)",
            params![json],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn get_liked_tracks(&self) -> Vec<Track> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = match conn.prepare(
            "SELECT id, title, artist, album, duration_sec, thumbnail FROM liked_tracks ORDER BY added_at DESC",
        ) {
            Ok(s) => s,
            Err(_) => return vec![],
        };
        stmt.query_map([], |row| {
            Ok(Track {
                id: row.get(0)?,
                title: row.get(1)?,
                artist: row.get(2)?,
                album: row.get(3)?,
                duration_sec: row.get(4)?,
                thumbnail: row.get(5)?,
                artist_id: None,
                album_id: None,
            })
        })
        .map(|rows| rows.filter_map(|r| r.ok()).collect())
        .unwrap_or_default()
    }

    pub fn toggle_like(&self, track: &Track) -> Result<bool, String> {
        let conn = self.conn.lock().unwrap();
        let now = chrono::Utc::now().timestamp_millis();
        let exists: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM liked_tracks WHERE id = ?1)",
                params![track.id],
                |row| row.get(0),
            )
            .unwrap_or(false);

        if exists {
            conn.execute("DELETE FROM liked_tracks WHERE id = ?1", params![track.id])
                .map_err(|e| e.to_string())?;
            let _ = conn.execute(
                "INSERT OR REPLACE INTO sync_tombstones (entity_type, entity_id, deleted_at) VALUES ('like', ?1, ?2)",
                params![track.id, now],
            );
            Ok(false)
        } else {
            conn.execute(
                "INSERT OR REPLACE INTO liked_tracks (id, title, artist, album, duration_sec, thumbnail, added_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    track.id,
                    track.title,
                    track.artist,
                    track.album,
                    track.duration_sec,
                    track.thumbnail,
                    now
                ],
            )
            .map_err(|e| e.to_string())?;
            let _ = conn.execute(
                "DELETE FROM sync_tombstones WHERE entity_type = 'like' AND entity_id = ?1",
                params![track.id],
            );
            Ok(true)
        }
    }

    pub fn record_history(&self, track: &Track) {
        let conn = self.conn.lock().unwrap();
        let now = chrono::Utc::now().timestamp_millis();
        let _ = conn.execute(
            "INSERT OR REPLACE INTO history (id, title, artist, album, duration_sec, thumbnail, played_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                track.id,
                track.title,
                track.artist,
                track.album,
                track.duration_sec,
                track.thumbnail,
                now
            ],
        );
        let _ = conn.execute(
            "DELETE FROM history WHERE id NOT IN (SELECT id FROM history ORDER BY played_at DESC LIMIT 60)",
            [],
        );
    }

    pub fn get_history(&self, limit: usize) -> Vec<Track> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = match conn.prepare(
            "SELECT id, title, artist, album, duration_sec, thumbnail FROM history ORDER BY played_at DESC LIMIT ?1",
        ) {
            Ok(s) => s,
            Err(_) => return vec![],
        };
        stmt.query_map(params![limit as i64], |row| {
            Ok(Track {
                id: row.get(0)?,
                title: row.get(1)?,
                artist: row.get(2)?,
                album: row.get(3)?,
                duration_sec: row.get(4)?,
                thumbnail: row.get(5)?,
                artist_id: None,
                album_id: None,
            })
        })
        .map(|rows| rows.filter_map(|r| r.ok()).collect())
        .unwrap_or_default()
    }

    pub fn get_playlists(&self) -> Vec<Playlist> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = match conn.prepare(
            "SELECT p.id, p.name, p.description, p.thumbnail, p.source_url,
                    (SELECT COUNT(*) FROM playlist_tracks pt WHERE pt.playlist_id = p.id) as cnt
             FROM playlists p ORDER BY p.created_at DESC",
        ) {
            Ok(s) => s,
            Err(_) => return vec![],
        };
        stmt.query_map([], |row| {
            Ok(Playlist {
                id: row.get(0)?,
                name: row.get(1)?,
                description: row.get(2)?,
                thumbnail: row.get(3)?,
                source_url: row.get(4)?,
                track_count: row.get::<_, i64>(5).unwrap_or(0) as usize,
                is_local: true,
            })
        })
        .map(|rows| rows.filter_map(|r| r.ok()).collect())
        .unwrap_or_default()
    }

    pub fn create_playlist(
        &self,
        name: &str,
        description: &str,
        thumbnail: &str,
        source_url: Option<&str>,
    ) -> Result<Playlist, String> {
        let conn = self.conn.lock().unwrap();
        let id = format!("local_{}", uuid::Uuid::new_v4().simple());
        let now = chrono::Utc::now().timestamp_millis();
        conn.execute(
            "INSERT INTO playlists (id, name, description, thumbnail, source_url, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![id, name, description, thumbnail, source_url, now, now],
        )
        .map_err(|e| e.to_string())?;
        Ok(Playlist {
            id,
            name: name.to_string(),
            description: description.to_string(),
            thumbnail: thumbnail.to_string(),
            track_count: 0,
            is_local: true,
            source_url: source_url.map(|s| s.to_string()),
        })
    }

    pub fn get_last_peer(&self) -> Option<String> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT value FROM settings WHERE key = 'last_connect_peer'",
            [],
            |r| r.get::<_, String>(0),
        )
        .ok()
        .filter(|s| !s.trim().is_empty())
    }

    pub fn save_last_peer(&self, addr: &str) {
        let conn = self.conn.lock().unwrap();
        let _ = conn.execute(
            "INSERT OR REPLACE INTO settings (key, value) VALUES ('last_connect_peer', ?1)",
            params![addr.trim()],
        );
    }

    pub fn rename_playlist(&self, playlist_id: &str, new_name: &str) -> Result<(), String> {
        let clean = new_name.trim();
        if clean.is_empty() {
            return Err("Liste adı boş olamaz.".to_string());
        }
        let conn = self.conn.lock().unwrap();
        let now = chrono::Utc::now().timestamp_millis();
        conn.execute(
            "UPDATE playlists SET name = ?1, updated_at = ?2 WHERE id = ?3",
            params![clean, now, playlist_id],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn delete_playlist(&self, playlist_id: &str) -> Result<(), String> {
        let conn = self.conn.lock().unwrap();
        let now = chrono::Utc::now().timestamp_millis();
        conn.execute(
            "DELETE FROM playlist_tracks WHERE playlist_id = ?1",
            params![playlist_id],
        )
        .map_err(|e| e.to_string())?;
        conn.execute("DELETE FROM playlists WHERE id = ?1", params![playlist_id])
            .map_err(|e| e.to_string())?;
        let _ = conn.execute(
            "INSERT OR REPLACE INTO sync_tombstones (entity_type, entity_id, deleted_at) VALUES ('playlist', ?1, ?2)",
            params![playlist_id, now],
        );
        Ok(())
    }

    pub fn add_tracks_to_playlist(
        &self,
        playlist_id: &str,
        tracks: &[Track],
    ) -> Result<usize, String> {
        let conn = self.conn.lock().unwrap();
        let start_pos: i64 = conn
            .query_row(
                "SELECT COALESCE(MAX(position), -1) + 1 FROM playlist_tracks WHERE playlist_id = ?1",
                params![playlist_id],
                |row| row.get(0),
            )
            .unwrap_or(0);

        let mut added = 0;
        for (i, t) in tracks.iter().enumerate() {
            let res = conn.execute(
                "INSERT OR IGNORE INTO playlist_tracks
                 (playlist_id, position, track_id, title, artist, album, duration_sec, thumbnail)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    playlist_id,
                    start_pos + i as i64,
                    t.id,
                    t.title,
                    t.artist,
                    t.album,
                    t.duration_sec,
                    t.thumbnail
                ],
            );
            if let Ok(n) = res {
                added += n;
            }
        }

        let now = chrono::Utc::now().timestamp_millis();
        let _ = conn.execute(
            "UPDATE playlists SET updated_at = ?1 WHERE id = ?2",
            params![now, playlist_id],
        );

        if let Some(first) = tracks.first() {
            let _ = conn.execute(
                "UPDATE playlists SET thumbnail = ?1 WHERE id = ?2 AND (thumbnail = '' OR thumbnail IS NULL)",
                params![first.thumbnail, playlist_id],
            );
        }

        Ok(added)
    }

    pub fn get_playlist_tracks(&self, playlist_id: &str) -> Vec<Track> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = match conn.prepare(
            "SELECT track_id, title, artist, album, duration_sec, thumbnail
             FROM playlist_tracks WHERE playlist_id = ?1 ORDER BY position ASC",
        ) {
            Ok(s) => s,
            Err(_) => return vec![],
        };
        stmt.query_map(params![playlist_id], |row| {
            Ok(Track {
                id: row.get(0)?,
                title: row.get(1)?,
                artist: row.get(2)?,
                album: row.get(3)?,
                duration_sec: row.get(4)?,
                thumbnail: row.get(5)?,
                artist_id: None,
                album_id: None,
            })
        })
        .map(|rows| rows.filter_map(|r| r.ok()).collect())
        .unwrap_or_default()
    }

    pub fn remove_track_from_playlist(
        &self,
        playlist_id: &str,
        track_id: &str,
    ) -> Result<(), String> {
        let conn = self.conn.lock().unwrap();
        let now = chrono::Utc::now().timestamp_millis();
        conn.execute(
            "DELETE FROM playlist_tracks WHERE playlist_id = ?1 AND track_id = ?2",
            params![playlist_id, track_id],
        )
        .map_err(|e| e.to_string())?;
        let _ = conn.execute(
            "UPDATE playlists SET updated_at = ?1 WHERE id = ?2",
            params![now, playlist_id],
        );
        Ok(())
    }

    /// Normalize legacy unix-second timestamps into unix-milliseconds for clean comparison.
    fn norm_ts(ts: i64) -> i64 {
        if ts > 0 && ts < 10_000_000_000 {
            ts * 1000
        } else {
            ts
        }
    }

    /// Export full library snapshot (including tombstones) for peer-to-peer Chester Connect sync.
    pub fn export_library_sync(&self) -> LibrarySyncPayload {
        let conn = self.conn.lock().unwrap();
        let mut liked = Vec::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT id, title, artist, album, duration_sec, thumbnail, added_at FROM liked_tracks",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok(SyncLikedItem {
                    track: Track {
                        id: r.get(0)?,
                        title: r.get(1)?,
                        artist: r.get(2)?,
                        album: r.get(3)?,
                        duration_sec: r.get(4)?,
                        thumbnail: r.get(5)?,
                        artist_id: None,
                        album_id: None,
                    },
                    updated_at: Self::norm_ts(r.get(6)?),
                    deleted: false,
                })
            }) {
                for item in rows.flatten() {
                    liked.push(item);
                }
            }
        }
        if let Ok(mut stmt) = conn.prepare(
            "SELECT entity_id, deleted_at FROM sync_tombstones WHERE entity_type = 'like'",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok((r.get::<_, String>(0)?, Self::norm_ts(r.get::<_, i64>(1)?)))
            }) {
                for (id, ts) in rows.flatten() {
                    liked.push(SyncLikedItem {
                        track: Track {
                            id,
                            title: String::new(),
                            artist: String::new(),
                            album: String::new(),
                            duration_sec: 0,
                            thumbnail: String::new(),
                            artist_id: None,
                            album_id: None,
                        },
                        updated_at: ts,
                        deleted: true,
                    });
                }
            }
        }

        let mut playlists = Vec::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT id, name, description, thumbnail, source_url, CASE WHEN updated_at > 0 THEN updated_at ELSE created_at END FROM playlists",
        ) {
            let pl_rows: Vec<(String, String, String, String, Option<String>, i64)> = stmt
                .query_map([], |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        Self::norm_ts(r.get(5)?),
                    ))
                })
                .map(|rows| rows.flatten().collect())
                .unwrap_or_default();

            for (id, name, description, thumbnail, source_url, updated_at) in pl_rows {
                let mut tracks = Vec::new();
                if let Ok(mut ts) = conn.prepare(
                    "SELECT track_id, title, artist, album, duration_sec, thumbnail FROM playlist_tracks WHERE playlist_id = ?1 ORDER BY position ASC",
                ) {
                    if let Ok(trows) = ts.query_map(params![id], |r| {
                        Ok(Track {
                            id: r.get(0)?,
                            title: r.get(1)?,
                            artist: r.get(2)?,
                            album: r.get(3)?,
                            duration_sec: r.get(4)?,
                            thumbnail: r.get(5)?,
                            artist_id: None,
                            album_id: None,
                        })
                    }) {
                        tracks = trows.flatten().collect();
                    }
                }
                playlists.push(SyncPlaylistItem {
                    id,
                    name,
                    description,
                    thumbnail,
                    source_url,
                    updated_at,
                    deleted: false,
                    tracks,
                });
            }
        }
        if let Ok(mut stmt) = conn.prepare(
            "SELECT entity_id, deleted_at FROM sync_tombstones WHERE entity_type = 'playlist'",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok((r.get::<_, String>(0)?, Self::norm_ts(r.get::<_, i64>(1)?)))
            }) {
                for (id, ts) in rows.flatten() {
                    playlists.push(SyncPlaylistItem {
                        id,
                        name: String::new(),
                        description: String::new(),
                        thumbnail: String::new(),
                        source_url: None,
                        updated_at: ts,
                        deleted: true,
                        tracks: vec![],
                    });
                }
            }
        }

        let mut history = Vec::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT id, title, artist, album, duration_sec, thumbnail, played_at FROM history ORDER BY played_at DESC LIMIT 30",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok((
                    Track {
                        id: r.get(0)?,
                        title: r.get(1)?,
                        artist: r.get(2)?,
                        album: r.get(3)?,
                        duration_sec: r.get(4)?,
                        thumbnail: r.get(5)?,
                        artist_id: None,
                        album_id: None,
                    },
                    Self::norm_ts(r.get(6)?),
                ))
            }) {
                history = rows.flatten().collect();
            }
        }

        LibrarySyncPayload {
            liked,
            playlists,
            history,
        }
    }

    /// Merge remote peer library using last-write-wins timestamps + tombstones. Returns true if anything changed locally.
    pub fn merge_library_sync(&self, payload: &LibrarySyncPayload) -> bool {
        let conn = self.conn.lock().unwrap();
        let mut changed = false;

        // 1) Likes merge
        let mut local_likes: HashMap<String, i64> = HashMap::new();
        if let Ok(mut stmt) = conn.prepare("SELECT id, added_at FROM liked_tracks") {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok((r.get::<_, String>(0)?, Self::norm_ts(r.get::<_, i64>(1)?)))
            }) {
                for (id, ts) in rows.flatten() {
                    local_likes.insert(id, ts);
                }
            }
        }
        let mut local_like_tomb: HashMap<String, i64> = HashMap::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT entity_id, deleted_at FROM sync_tombstones WHERE entity_type = 'like'",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok((r.get::<_, String>(0)?, Self::norm_ts(r.get::<_, i64>(1)?)))
            }) {
                for (id, ts) in rows.flatten() {
                    local_like_tomb.insert(id, ts);
                }
            }
        }

        for item in &payload.liked {
            let r_ts = Self::norm_ts(item.updated_at);
            let l_active = local_likes.get(&item.track.id).copied().unwrap_or(0);
            let l_tomb = local_like_tomb.get(&item.track.id).copied().unwrap_or(0);
            let l_max = l_active.max(l_tomb);

            if r_ts <= l_max {
                continue;
            }
            if item.deleted {
                if l_active > 0 {
                    let _ = conn.execute(
                        "DELETE FROM liked_tracks WHERE id = ?1",
                        params![item.track.id],
                    );
                    changed = true;
                }
                let _ = conn.execute(
                    "INSERT OR REPLACE INTO sync_tombstones (entity_type, entity_id, deleted_at) VALUES ('like', ?1, ?2)",
                    params![item.track.id, r_ts],
                );
            } else if !item.track.title.is_empty() {
                let _ = conn.execute(
                    "INSERT OR REPLACE INTO liked_tracks (id, title, artist, album, duration_sec, thumbnail, added_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        item.track.id,
                        item.track.title,
                        item.track.artist,
                        item.track.album,
                        item.track.duration_sec,
                        item.track.thumbnail,
                        r_ts
                    ],
                );
                let _ = conn.execute(
                    "DELETE FROM sync_tombstones WHERE entity_type = 'like' AND entity_id = ?1",
                    params![item.track.id],
                );
                changed = true;
            }
        }

        // 2) Playlists merge
        let mut local_pls: HashMap<String, i64> = HashMap::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT id, CASE WHEN updated_at > 0 THEN updated_at ELSE created_at END FROM playlists",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok((r.get::<_, String>(0)?, Self::norm_ts(r.get::<_, i64>(1)?)))
            }) {
                for (id, ts) in rows.flatten() {
                    local_pls.insert(id, ts);
                }
            }
        }
        let mut local_pl_tomb: HashMap<String, i64> = HashMap::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT entity_id, deleted_at FROM sync_tombstones WHERE entity_type = 'playlist'",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok((r.get::<_, String>(0)?, Self::norm_ts(r.get::<_, i64>(1)?)))
            }) {
                for (id, ts) in rows.flatten() {
                    local_pl_tomb.insert(id, ts);
                }
            }
        }

        for pl in &payload.playlists {
            let r_ts = Self::norm_ts(pl.updated_at);
            let l_active = local_pls.get(&pl.id).copied().unwrap_or(0);
            let l_tomb = local_pl_tomb.get(&pl.id).copied().unwrap_or(0);
            let l_max = l_active.max(l_tomb);

            if r_ts <= l_max {
                continue;
            }
            if pl.deleted {
                if l_active > 0 {
                    let _ = conn.execute(
                        "DELETE FROM playlist_tracks WHERE playlist_id = ?1",
                        params![pl.id],
                    );
                    let _ = conn.execute("DELETE FROM playlists WHERE id = ?1", params![pl.id]);
                    changed = true;
                }
                let _ = conn.execute(
                    "INSERT OR REPLACE INTO sync_tombstones (entity_type, entity_id, deleted_at) VALUES ('playlist', ?1, ?2)",
                    params![pl.id, r_ts],
                );
            } else if !pl.name.is_empty() {
                let _ = conn.execute(
                    "INSERT OR REPLACE INTO playlists (id, name, description, thumbnail, source_url, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, COALESCE((SELECT created_at FROM playlists WHERE id = ?1), ?6), ?6)",
                    params![
                        pl.id,
                        pl.name,
                        pl.description,
                        pl.thumbnail,
                        pl.source_url,
                        r_ts
                    ],
                );
                let _ = conn.execute(
                    "DELETE FROM sync_tombstones WHERE entity_type = 'playlist' AND entity_id = ?1",
                    params![pl.id],
                );
                let _ = conn.execute(
                    "DELETE FROM playlist_tracks WHERE playlist_id = ?1",
                    params![pl.id],
                );
                for (pos, t) in pl.tracks.iter().enumerate() {
                    let _ = conn.execute(
                        "INSERT OR IGNORE INTO playlist_tracks
                         (playlist_id, position, track_id, title, artist, album, duration_sec, thumbnail)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                        params![
                            pl.id,
                            pos as i64,
                            t.id,
                            t.title,
                            t.artist,
                            t.album,
                            t.duration_sec,
                            t.thumbnail
                        ],
                    );
                }
                changed = true;
            }
        }

        // 3) History merge
        for (track, ts) in &payload.history {
            let r_ts = Self::norm_ts(*ts);
            let local_ts: i64 = conn
                .query_row(
                    "SELECT played_at FROM history WHERE id = ?1",
                    params![track.id],
                    |r| r.get::<_, i64>(0),
                )
                .map(Self::norm_ts)
                .unwrap_or(0);
            if r_ts > local_ts {
                let _ = conn.execute(
                    "INSERT OR REPLACE INTO history (id, title, artist, album, duration_sec, thumbnail, played_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        track.id,
                        track.title,
                        track.artist,
                        track.album,
                        track.duration_sec,
                        track.thumbnail,
                        r_ts
                    ],
                );
                changed = true;
            }
        }
        if changed {
            let _ = conn.execute(
                "DELETE FROM history WHERE id NOT IN (SELECT id FROM history ORDER BY played_at DESC LIMIT 60)",
                [],
            );
        }

        changed
    }

    pub fn save_download(
        &self,
        track: &Track,
        file_path: &str,
        file_size: u64,
    ) -> Result<DownloadedTrack, String> {
        let conn = self.conn.lock().unwrap();
        let now = chrono::Utc::now().timestamp();
        conn.execute(
            "INSERT OR REPLACE INTO downloads
             (id, title, artist, album, duration_sec, thumbnail, file_path, file_size, downloaded_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                track.id,
                track.title,
                track.artist,
                track.album,
                track.duration_sec,
                track.thumbnail,
                file_path,
                file_size,
                now
            ],
        )
        .map_err(|e| e.to_string())?;

        Ok(DownloadedTrack {
            track: track.clone(),
            file_path: file_path.to_string(),
            file_size,
            downloaded_at: now,
        })
    }

    pub fn record_play_stat(&self, track: &Track, listened_sec: u64) {
        if listened_sec < 15 || track.id.trim().is_empty() {
            return;
        }
        let clamped = listened_sec.min(1800) as i64;
        let now = chrono::Utc::now().timestamp();
        let conn = self.conn.lock().unwrap();
        let _ = conn.execute(
            "INSERT INTO play_stats (track_id, title, artist, thumbnail, listened_sec, played_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                track.id,
                track.title,
                track.artist,
                track.thumbnail,
                clamped,
                now
            ],
        );
    }

    pub fn get_listening_stats(&self, period: &str) -> ListeningStats {
        let now = chrono::Utc::now().timestamp();
        let since: i64 = match period {
            "month" => now - 30 * 86400,
            "year" => now - 365 * 86400,
            _ => 0,
        };

        let conn = self.conn.lock().unwrap();

        let (total_sec, total_plays, unique_artists, unique_tracks): (i64, i64, i64, i64) = conn
            .query_row(
                "SELECT COALESCE(SUM(listened_sec), 0), COUNT(*), COUNT(DISTINCT artist), COUNT(DISTINCT track_id)
                 FROM play_stats WHERE played_at >= ?1",
                params![since],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap_or((0, 0, 0, 0));

        // Top artists by total listened time then play count
        let mut top_artists = Vec::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT artist, COUNT(*) as cnt, SUM(listened_sec) as sec, MAX(thumbnail) as thumb
             FROM play_stats
             WHERE played_at >= ?1 AND artist != '' AND artist != 'Bilinmeyen Sanatçı'
             GROUP BY artist
             ORDER BY sec DESC, cnt DESC
             LIMIT 10",
        ) {
            if let Ok(rows) = stmt.query_map(params![since], |r| {
                Ok(ArtistStat {
                    artist: r.get(0)?,
                    play_count: r.get::<_, i64>(1)?.max(0) as u64,
                    total_sec: r.get::<_, i64>(2)?.max(0) as u64,
                    thumbnail: r.get(3)?,
                })
            }) {
                top_artists = rows.flatten().collect();
            }
        }

        // Top tracks by play count then total listened time
        let mut top_tracks = Vec::new();
        if let Ok(mut stmt) = conn.prepare(
            "SELECT track_id, MAX(title), MAX(artist), MAX(thumbnail), COUNT(*) as cnt, SUM(listened_sec) as sec
             FROM play_stats
             WHERE played_at >= ?1
             GROUP BY track_id
             ORDER BY cnt DESC, sec DESC
             LIMIT 10",
        ) {
            if let Ok(rows) = stmt.query_map(params![since], |r| {
                Ok(TrackStat {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    artist: r.get(2)?,
                    thumbnail: r.get(3)?,
                    play_count: r.get::<_, i64>(4)?.max(0) as u64,
                    total_sec: r.get::<_, i64>(5)?.max(0) as u64,
                })
            }) {
                top_tracks = rows.flatten().collect();
            }
        }

        // Peak listening hour in local time
        let mut hour_buckets = [0u64; 24];
        if let Ok(mut stmt) = conn.prepare(
            "SELECT played_at, listened_sec FROM play_stats WHERE played_at >= ?1",
        ) {
            if let Ok(rows) = stmt.query_map(params![since], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?))
            }) {
                for (ts, sec) in rows.flatten() {
                    if let Some(dt) = chrono::DateTime::from_timestamp(ts, 0) {
                        let local_dt: chrono::DateTime<chrono::Local> = dt.into();
                        let h = chrono::Timelike::hour(&local_dt) as usize;
                        if h < 24 {
                            hour_buckets[h] += sec.max(0) as u64;
                        }
                    }
                }
            }
        }
        let peak_hour = hour_buckets
            .iter()
            .enumerate()
            .max_by_key(|(_, &v)| v)
            .filter(|(_, &v)| v > 0)
            .map(|(h, _)| h as u32);

        ListeningStats {
            period: period.to_string(),
            total_sec: total_sec.max(0) as u64,
            total_plays: total_plays.max(0) as u64,
            unique_artists: unique_artists.max(0) as u64,
            unique_tracks: unique_tracks.max(0) as u64,
            peak_hour,
            top_artists,
            top_tracks,
        }
    }

    pub fn get_downloads(&self) -> Vec<DownloadedTrack> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = match conn.prepare(
            "SELECT id, title, artist, album, duration_sec, thumbnail, file_path, file_size, downloaded_at
             FROM downloads ORDER BY downloaded_at DESC",
        ) {
            Ok(s) => s,
            Err(_) => return vec![],
        };
        stmt.query_map([], |row| {
            Ok(DownloadedTrack {
                track: Track {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    artist: row.get(2)?,
                    album: row.get(3)?,
                    duration_sec: row.get(4)?,
                    thumbnail: row.get(5)?,
                    artist_id: None,
                    album_id: None,
                },
                file_path: row.get(6)?,
                file_size: row.get(7)?,
                downloaded_at: row.get(8)?,
            })
        })
        .map(|rows| rows.filter_map(|r| r.ok()).collect())
        .unwrap_or_default()
    }

    pub fn get_download_path(&self, video_id: &str) -> Option<String> {
        let conn = self.conn.lock().unwrap();
        let path: String = conn
            .query_row(
                "SELECT file_path FROM downloads WHERE id = ?1",
                params![video_id],
                |row| row.get(0),
            )
            .ok()?;
        if Path::new(&path).exists() {
            return Some(path);
        }
        if let Some(fname) = Path::new(&path).file_name() {
            let candidate = self.downloads_dir.join(fname);
            if candidate.exists() {
                return Some(candidate.to_string_lossy().to_string());
            }
        }
        None
    }

    pub fn delete_download(&self, video_id: &str) -> Result<(), String> {
        if let Some(path) = self.get_download_path(video_id) {
            let _ = std::fs::remove_file(path);
        }
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM downloads WHERE id = ?1", params![video_id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}
