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
                use discord_rich_presence::{activity, DiscordIpc, DiscordIpcClient};

                // Chester Music Discord Application ID
                let mut client = DiscordIpcClient::new("1271273225120125040").ok();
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
                                    let end = if track.duration_sec > 0 {
                                        Some(start + track.duration_sec as i64)
                                    } else {
                                        None
                                    };

                                    let mut timestamps = activity::Timestamps::new().start(start);
                                    if let Some(e) = end {
                                        timestamps = timestamps.end(e);
                                    }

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

                                    let assets = activity::Assets::new()
                                        .large_image(if track.thumbnail.is_empty() {
                                            "chester_logo"
                                        } else {
                                            &track.thumbnail
                                        })
                                        .large_text("Chester Music");

                                    let payload = activity::Activity::new()
                                        .details(&details)
                                        .state(&state)
                                        .timestamps(timestamps)
                                        .assets(assets);

                                    if c.set_activity(payload).is_err() {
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
