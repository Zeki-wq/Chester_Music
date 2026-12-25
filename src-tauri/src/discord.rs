use crate::models::Track;
use std::sync::mpsc::{self, Sender};
use std::sync::Mutex;

#[derive(Debug, Clone)]
pub enum DiscordCmd {
    Update {
        track: Track,
        is_playing: bool,
        position_sec: f64,
    },
    Clear,
    SetEnabled(bool),
}

pub struct DiscordRpc {
    tx: Mutex<Option<Sender<DiscordCmd>>>,
}

impl DiscordRpc {
    pub fn new(initial_enabled: bool) -> Self {
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            let (tx, rx) = mpsc::channel::<DiscordCmd>();
            std::thread::spawn(move || {
                use discord_rich_presence::{DiscordIpc, DiscordIpcClient};
                use serde_json::json;

                // Official Chester Music Discord Application ID
                let mut client = DiscordIpcClient::new("1585998100122833071").ok();
                let mut connected = false;
                let mut enabled = initial_enabled;

                while let Ok(cmd) = rx.recv() {
                    match cmd {
                        DiscordCmd::SetEnabled(flag) => {
                            enabled = flag;
                            if !enabled && connected {
                                if let Some(ref mut c) = client {
                                    let _ = c.clear_activity();
                                }
                            }
                        }
                        DiscordCmd::Clear => {
                            if connected {
                                if let Some(ref mut c) = client {
                                    let _ = c.clear_activity();
                                }
                            }
                        }
                        DiscordCmd::Update {
                            track,
                            is_playing,
                            position_sec,
                        } => {
                            if !enabled {
                                continue;
                            }
                            if !is_playing {
                                if connected {
                                    if let Some(ref mut c) = client {
                                        let _ = c.clear_activity();
                                    }
                                }
                                continue;
                            }

                            if !connected {
                                if let Some(ref mut c) = client {
                                    if c.connect().is_ok() {
                                        connected = true;
                                    }
                                }
                            }

                            if connected {
                                if let Some(ref mut c) = client {
                                    let now = chrono::Utc::now().timestamp();
                                    let start = now - (position_sec as i64);
                                    let timestamps = if track.duration_sec > 0 {
                                        json!({
                                            "start": start,
                                            "end": start + (track.duration_sec as i64)
                                        })
                                    } else {
                                        json!({ "start": start })
                                    };

                                    let details = if track.title.len() < 2 {
                                        format!("{} ", track.title)
                                    } else {
                                        track.title.clone()
                                    };
                                    let state = if track.artist.len() < 2 {
                                        format!("{} ", track.artist)
                                    } else {
                                        track.artist.clone()
                                    };
                                    let large_image = if track.thumbnail.is_empty() {
                                        "chester_logo"
                                    } else {
                                        track.thumbnail.as_str()
                                    };
                                    let large_text = if !track.album.is_empty() {
                                        track.album.as_str()
                                    } else {
                                        "Chester Music"
                                    };

                                    // type: 2 = Listening ("Dinliyor") with live Spotify-style progress bar
                                    let payload = json!({
                                        "cmd": "SET_ACTIVITY",
                                        "args": {
                                            "pid": std::process::id(),
                                            "activity": {
                                                "type": 2,
                                                "status_display_type": 0,
                                                "details": details,
                                                "state": state,
                                                "timestamps": timestamps,
                                                "assets": {
                                                    "large_image": large_image,
                                                    "large_text": large_text
                                                }
                                            }
                                        },
                                        "nonce": uuid::Uuid::new_v4().to_string()
                                    });

                                    if c.send(payload, 1).is_err() {
                                        connected = false;
                                    }
                                }
                            }
                        }
                    }
                }
            });

            Self {
                tx: Mutex::new(Some(tx)),
            }
        }

        #[cfg(any(target_os = "android", target_os = "ios"))]
        {
            let _ = initial_enabled;
            Self {
                tx: Mutex::new(None),
            }
        }
    }

    pub fn send(&self, cmd: DiscordCmd) {
        if let Ok(guard) = self.tx.lock() {
            if let Some(ref tx) = *guard {
                let _ = tx.send(cmd);
            }
        }
    }
}
