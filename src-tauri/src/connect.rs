use crate::db::Database;
use crate::models::{ConnectDevice, ConnectStatus, LibrarySyncPayload, PlayerState};
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;
use tauri::{AppHandle, Emitter};
use tokio::net::UdpSocket;
use tokio::sync::{mpsc, RwLock};
use tokio_tungstenite::tungstenite::Message as WsClientMsg;

pub const CONNECT_PORT: u16 = 41720;
pub const DISCOVERY_PORT: u16 = 41721;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeerHelloInfo {
    pub id: String,
    pub name: String,
    pub platform: String,
    pub ip: String,
    pub port: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct UdpBeacon {
    app: String,
    id: String,
    name: String,
    platform: String,
    ip: String,
    port: u16,
}

#[derive(Clone)]
pub struct ConnectHub {
    pub db: Arc<Database>,
    pub app_handle: AppHandle,
    pub self_id: String,
    pub self_platform: String,
    pub port: u16,
    pub player_state: Arc<RwLock<PlayerState>>,
    pub peers: Arc<RwLock<HashMap<String, ConnectDevice>>>,
    pub peer_senders: Arc<RwLock<HashMap<String, mpsc::UnboundedSender<String>>>>,
    pub connecting_ips: Arc<RwLock<HashMap<String, i64>>>,
}

impl ConnectHub {
    pub fn new(db: Arc<Database>, app_handle: AppHandle, port: u16) -> Arc<Self> {
        let self_id = db.get_or_create_device_id();
        let self_platform = current_platform().to_string();

        Arc::new(Self {
            db,
            app_handle,
            self_id,
            self_platform,
            port,
            player_state: Arc::new(RwLock::new(PlayerState::default())),
            peers: Arc::new(RwLock::new(HashMap::new())),
            peer_senders: Arc::new(RwLock::new(HashMap::new())),
            connecting_ips: Arc::new(RwLock::new(HashMap::new())),
        })
    }

    pub fn self_name(&self) -> String {
        let custom = self.db.get_settings().device_name;
        if !custom.trim().is_empty() {
            return custom.trim().to_string();
        }
        #[cfg(target_os = "android")]
        {
            return "Android Telefon".to_string();
        }
        #[cfg(target_os = "ios")]
        {
            return "iPhone".to_string();
        }
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        {
            let host = gethostname::gethostname().to_string_lossy().trim().to_string();
            if host.is_empty() || host.eq_ignore_ascii_case("localhost") {
                "Bilgisayar".to_string()
            } else {
                host
            }
        }
    }

    pub fn self_hello(&self) -> PeerHelloInfo {
        PeerHelloInfo {
            id: self.self_id.clone(),
            name: self.self_name(),
            platform: self.self_platform.clone(),
            ip: pick_best_lan_ip(),
            port: self.port,
        }
    }

    pub async fn get_status(&self) -> ConnectStatus {
        let ip = pick_best_lan_ip();
        let url = format!("http://{}:{}/remote", ip, self.port);
        let qr_svg = qrcode::QrCode::new(url.as_bytes())
            .map(|code| {
                code.render::<qrcode::render::svg::Color>()
                    .min_dimensions(168, 168)
                    .dark_color(qrcode::render::svg::Color("#0A0B0D"))
                    .light_color(qrcode::render::svg::Color("#FFFFFF"))
                    .build()
            })
            .unwrap_or_default();

        let now = chrono::Utc::now().timestamp();
        let mut peers: Vec<ConnectDevice> = self
            .peers
            .read()
            .await
            .values()
            .filter(|p| p.connected || now - p.last_seen < 30)
            .cloned()
            .collect();
        peers.sort_by(|a, b| b.connected.cmp(&a.connected).then(a.name.cmp(&b.name)));

        ConnectStatus {
            self_id: self.self_id.clone(),
            self_name: self.self_name(),
            self_platform: self.self_platform.clone(),
            self_ip: ip,
            self_port: self.port,
            qr_svg,
            peers,
        }
    }

    pub async fn emit_status(&self) {
        let status = self.get_status().await;
        let _ = self.app_handle.emit("connect-status-changed", status);
    }

    /// Update local player state and broadcast to all connected peers.
    pub async fn update_player_state(&self, new_state: PlayerState) {
        {
            let mut guard = self.player_state.write().await;
            *guard = new_state.clone();
        }
        let msg = json!({
            "kind": "state",
            "from": self.self_id,
            "state": new_state,
        })
        .to_string();
        self.broadcast_raw(&msg).await;
    }

    /// Broadcast full library snapshot (likes + playlists + history) to all connected peers.
    pub async fn broadcast_library_sync(&self) {
        if self.peer_senders.read().await.is_empty() {
            return;
        }
        let payload = self.db.export_library_sync();
        let msg = json!({
            "kind": "sync_library",
            "from": self.self_id,
            "payload": payload,
        })
        .to_string();
        self.broadcast_raw(&msg).await;
    }

    /// Send a Spotify-Connect-style command to a specific connected peer.
    pub async fn send_command_to_peer(&self, peer_id: &str, cmd: Value) -> Result<(), String> {
        let msg = json!({
            "kind": "command",
            "from": self.self_id,
            "cmd": cmd,
        })
        .to_string();

        let tx_opt = self.peer_senders.read().await.get(peer_id).cloned();
        if let Some(tx) = tx_opt {
            tx.send(msg)
                .map_err(|_| "Cihaz bağlantısı kesildi.".to_string())?;
            Ok(())
        } else {
            Err("Cihaz şu an bağlı değil.".to_string())
        }
    }

    async fn broadcast_raw(&self, msg: &str) {
        let senders: Vec<mpsc::UnboundedSender<String>> =
            self.peer_senders.read().await.values().cloned().collect();
        for tx in senders {
            let _ = tx.send(msg.to_string());
        }
    }

    /// Build initial handshake messages (hello + library sync) for a newly connected peer.
    pub async fn build_handshake_messages(&self) -> Vec<String> {
        let state = self.player_state.read().await.clone();
        let hello = json!({
            "kind": "hello",
            "device": self.self_hello(),
            "state": state,
        })
        .to_string();

        let payload = self.db.export_library_sync();
        let sync = json!({
            "kind": "sync_library",
            "from": self.self_id,
            "payload": payload,
        })
        .to_string();

        vec![hello, sync]
    }

    /// Process any incoming JSON text message from either an inbound or outbound peer WS.
    /// Returns Some(peer_id) when a `hello` identifies the peer.
    pub async fn handle_peer_message(
        self: &Arc<Self>,
        text: &str,
        tx: &mpsc::UnboundedSender<String>,
        bound_peer_id: &mut Option<String>,
    ) {
        let Ok(val) = serde_json::from_str::<Value>(text) else {
            return;
        };

        // Support legacy /remote web client commands (`{"type":"toggle"}` without `kind`)
        if val.get("kind").is_none() && val.get("type").is_some() {
            let _ = self.app_handle.emit("remote-command", val);
            return;
        }

        let kind = val.get("kind").and_then(|v| v.as_str()).unwrap_or("");
        match kind {
            "hello" => {
                if let Ok(dev) = serde_json::from_value::<PeerHelloInfo>(
                    val.get("device").cloned().unwrap_or(Value::Null),
                ) {
                    if dev.id == self.self_id || dev.id.is_empty() {
                        return;
                    }
                    let remote_state: PlayerState = val
                        .get("state")
                        .and_then(|s| serde_json::from_value(s.clone()).ok())
                        .unwrap_or_default();

                    *bound_peer_id = Some(dev.id.clone());
                    if !dev.ip.is_empty() && dev.ip != "127.0.0.1" {
                        self.db.save_last_peer(&format!("{}:{}", dev.ip, dev.port));
                    }
                    {
                        let mut senders = self.peer_senders.write().await;
                        senders.insert(dev.id.clone(), tx.clone());
                    }
                    {
                        let mut peers = self.peers.write().await;
                        peers.insert(
                            dev.id.clone(),
                            ConnectDevice {
                                id: dev.id.clone(),
                                name: dev.name,
                                platform: dev.platform,
                                ip: dev.ip,
                                port: dev.port,
                                connected: true,
                                is_playing: remote_state.is_playing,
                                current_track: remote_state.current_track,
                                position_sec: remote_state.position_sec,
                                duration_sec: remote_state.duration_sec,
                                volume: remote_state.volume,
                                last_seen: chrono::Utc::now().timestamp(),
                            },
                        );
                    }
                    self.emit_status().await;
                }
            }
            "state" => {
                let peer_id = val
                    .get("from")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .or_else(|| bound_peer_id.clone());
                if let Some(pid) = peer_id {
                    if let Some(st) = val
                        .get("state")
                        .and_then(|s| serde_json::from_value::<PlayerState>(s.clone()).ok())
                    {
                        let mut updated = false;
                        if let Some(peer) = self.peers.write().await.get_mut(&pid) {
                            peer.is_playing = st.is_playing;
                            peer.current_track = st.current_track;
                            peer.position_sec = st.position_sec;
                            peer.duration_sec = st.duration_sec;
                            peer.volume = st.volume;
                            peer.connected = true;
                            peer.last_seen = chrono::Utc::now().timestamp();
                            updated = true;
                        }
                        if updated {
                            self.emit_status().await;
                        }
                    }
                }
            }
            "sync_library" => {
                if let Some(payload_val) = val.get("payload") {
                    if let Ok(payload) =
                        serde_json::from_value::<LibrarySyncPayload>(payload_val.clone())
                    {
                        let changed = self.db.merge_library_sync(&payload);
                        if changed {
                            let _ = self.app_handle.emit("library-synced", ());
                        }
                    }
                }
            }
            "command" => {
                if let Some(cmd) = val.get("cmd") {
                    let _ = self.app_handle.emit("remote-command", cmd.clone());
                }
            }
            _ => {}
        }
    }

    pub async fn unregister_peer(&self, peer_id: &str) {
        self.peer_senders.write().await.remove(peer_id);
        if let Some(p) = self.peers.write().await.get_mut(peer_id) {
            p.connected = false;
            p.is_playing = false;
        }
        self.emit_status().await;
    }

    /// Connect outbound as a WebSocket client to a discovered or manually specified Chester peer.
    pub fn spawn_outbound_connect(self: &Arc<Self>, ip: String, port: u16) {
        let hub = self.clone();
        tokio::spawn(async move {
            let key = format!("{}:{}", ip, port);
            let now = chrono::Utc::now().timestamp();

            // Prevent duplicate simultaneous dials to the same ip:port
            {
                let mut guard = hub.connecting_ips.write().await;
                if let Some(last) = guard.get(&key) {
                    if now - *last < 8 {
                        return;
                    }
                }
                guard.insert(key.clone(), now);
            }

            // Skip if already connected to a peer at this ip:port
            {
                let peers = hub.peers.read().await;
                if peers.values().any(|p| p.connected && p.ip == ip && p.port == port) {
                    return;
                }
            }

            let ws_url = format!("ws://{}:{}/ws", ip, port);
            let connect_res = tokio::time::timeout(
                std::time::Duration::from_secs(4),
                tokio_tungstenite::connect_async(ws_url.as_str()),
            )
            .await;

            let Ok(Ok((ws_stream, _))) = connect_res else {
                return;
            };

            let (mut ws_sink, mut ws_stream_rx) = ws_stream.split();
            let (tx, mut rx) = mpsc::unbounded_channel::<String>();

            // Send immediate handshake (hello + library sync)
            for m in hub.build_handshake_messages().await {
                let _ = tx.send(m);
            }

            let send_task = tokio::spawn(async move {
                while let Some(text) = rx.recv().await {
                    if ws_sink.send(WsClientMsg::Text(text)).await.is_err() {
                        break;
                    }
                }
            });

            let mut bound_peer_id: Option<String> = None;
            while let Some(Ok(msg)) = ws_stream_rx.next().await {
                if let WsClientMsg::Text(text) = msg {
                    hub.handle_peer_message(&text, &tx, &mut bound_peer_id)
                        .await;
                } else if matches!(msg, WsClientMsg::Close(_)) {
                    break;
                }
            }

            send_task.abort();
            if let Some(pid) = bound_peer_id {
                hub.unregister_peer(&pid).await;
            }
            hub.connecting_ips.write().await.remove(&key);
        });
    }

    /// Start background UDP LAN discovery (broadcast + listener) + last-peer auto-reconnect!
    pub fn start_discovery(self: Arc<Self>) {
        // 0) Try reconnecting silently to last known peer address (works even if router blocks UDP broadcast!)
        if let Some(saved) = self.db.get_last_peer() {
            let reconnect_hub = self.clone();
            tokio::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                if let Some((ip, p)) = saved.rsplit_once(':') {
                    let port = p.parse::<u16>().unwrap_or(CONNECT_PORT);
                    reconnect_hub.spawn_outbound_connect(ip.to_string(), port);
                }
            });
        }
        // 1) UDP Listener on DISCOVERY_PORT (41721)
        let listener_hub = self.clone();
        tokio::spawn(async move {
            let Ok(sock) = UdpSocket::bind(("0.0.0.0", DISCOVERY_PORT)).await else {
                return;
            };
            let _ = sock.set_broadcast(true);
            let mut buf = [0u8; 1024];

            loop {
                let Ok((len, src_addr)) = sock.recv_from(&mut buf).await else {
                    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                    continue;
                };
                let Ok(text) = std::str::from_utf8(&buf[..len]) else {
                    continue;
                };
                let Ok(beacon) = serde_json::from_str::<UdpBeacon>(text) else {
                    continue;
                };
                if beacon.app != "chester" || beacon.id == listener_hub.self_id || beacon.id.is_empty() {
                    continue;
                }

                // Prefer actual UDP packet source IP when it's a private IPv4 (most reliable on LAN!)
                let peer_ip = match src_addr.ip() {
                    IpAddr::V4(v4) if !v4.is_loopback() && !v4.is_unspecified() => v4.to_string(),
                    _ => beacon.ip.clone(),
                };
                let peer_port = if beacon.port > 0 { beacon.port } else { CONNECT_PORT };
                let now = chrono::Utc::now().timestamp();

                let already_connected = {
                    let mut peers = listener_hub.peers.write().await;
                    let entry = peers.entry(beacon.id.clone()).or_insert_with(|| ConnectDevice {
                        id: beacon.id.clone(),
                        name: beacon.name.clone(),
                        platform: beacon.platform.clone(),
                        ip: peer_ip.clone(),
                        port: peer_port,
                        connected: false,
                        is_playing: false,
                        current_track: None,
                        position_sec: 0.0,
                        duration_sec: 0.0,
                        volume: 0.8,
                        last_seen: now,
                    });
                    entry.name = beacon.name.clone();
                    entry.ip = peer_ip.clone();
                    entry.port = peer_port;
                    entry.last_seen = now;
                    entry.connected
                };

                if !already_connected {
                    // Key design: Desktop ALWAYS dials Mobile outbound (zero Windows Firewall issue!),
                    // and deterministic tie-breaker (`self_id > peer_id`) handles Desktop↔Desktop or Mobile→PC fallback.
                    let self_is_desktop = is_desktop_platform(&listener_hub.self_platform);
                    let peer_is_mobile = !is_desktop_platform(&beacon.platform);

                    if (self_is_desktop && peer_is_mobile) || listener_hub.self_id > beacon.id {
                        listener_hub.spawn_outbound_connect(peer_ip, peer_port);
                    } else {
                        // Also schedule a gentle fallback dial if the other side couldn't reach us inbound
                        let fallback_hub = listener_hub.clone();
                        let pid = beacon.id.clone();
                        tokio::spawn(async move {
                            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                            let is_conn = fallback_hub
                                .peers
                                .read()
                                .await
                                .get(&pid)
                                .map(|p| p.connected)
                                .unwrap_or(false);
                            if !is_conn {
                                fallback_hub.spawn_outbound_connect(peer_ip, peer_port);
                            }
                        });
                    }
                    listener_hub.emit_status().await;
                }
            }
        });

        // 2) Periodic UDP Broadcaster (every 3 seconds)
        let broadcaster_hub = self.clone();
        tokio::spawn(async move {
            let Ok(sock) = UdpSocket::bind("0.0.0.0:0").await else {
                return;
            };
            let _ = sock.set_broadcast(true);

            loop {
                let ip = pick_best_lan_ip();
                let beacon = UdpBeacon {
                    app: "chester".to_string(),
                    id: broadcaster_hub.self_id.clone(),
                    name: broadcaster_hub.self_name(),
                    platform: broadcaster_hub.self_platform.clone(),
                    ip: ip.clone(),
                    port: broadcaster_hub.port,
                };
                if let Ok(payload) = serde_json::to_vec(&beacon) {
                    let _ = sock
                        .send_to(&payload, format!("255.255.255.255:{}", DISCOVERY_PORT))
                        .await;
                    // Also send directed /24 subnet broadcast (more reliable on Windows/Android Wi-Fi!)
                    if let Ok(v4) = ip.parse::<Ipv4Addr>() {
                        let o = v4.octets();
                        if o[0] != 127 {
                            let bcast = format!("{}.{}.{}.255:{}", o[0], o[1], o[2], DISCOVERY_PORT);
                            let _ = sock.send_to(&payload, bcast).await;
                        }
                    }
                }
                tokio::time::sleep(std::time::Duration::from_secs(3)).await;
            }
        });
    }
}

pub fn current_platform() -> &'static str {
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

fn is_desktop_platform(p: &str) -> bool {
    matches!(p, "windows" | "linux" | "macos")
}

/// Pick the best real physical Wi-Fi/Ethernet LAN IPv4 address (filtering WSL/Hyper-V/Docker/VPN adapters).
pub fn pick_best_lan_ip() -> String {
    if let Ok(ifaces) = local_ip_address::list_afinet_netifas() {
        let mut candidates: Vec<(i32, String)> = Vec::new();
        for (name, ip) in ifaces {
            let IpAddr::V4(v4) = ip else { continue };
            if v4.is_loopback() || v4.is_link_local() || v4.is_unspecified() {
                continue;
            }
            let lower = name.to_lowercase();
            let mut score: i32 = 0;

            let is_virtual = lower.contains("wsl")
                || lower.contains("vethernet")
                || lower.contains("docker")
                || lower.contains("hyper-v")
                || lower.contains("vmware")
                || lower.contains("virtual")
                || lower.contains("vbox")
                || lower.contains("tailscale")
                || lower.contains("zerotier")
                || lower.contains("hamachi")
                || lower.contains("radmin")
                || lower.contains("tun")
                || lower.contains("tap")
                || lower.contains("wg")
                || lower.contains("br-")
                || lower.contains("rmnet")
                || lower.contains("ccmni");

            if is_virtual {
                score -= 100;
            }
            if lower.contains("wi-fi")
                || lower.contains("wifi")
                || lower.contains("wlan")
                || lower.contains("en0")
            {
                score += 60;
            } else if lower.contains("ethernet") || lower.contains("eth") || lower.contains("enp") {
                score += 45;
            }

            let octets = v4.octets();
            if octets[0] == 192 && octets[1] == 168 {
                score += 40;
            } else if octets[0] == 10 {
                score += 25;
            } else if octets[0] == 172 && (16..=31).contains(&octets[1]) {
                score += 10;
            }

            candidates.push((score, v4.to_string()));
        }

        candidates.sort_by(|a, b| b.0.cmp(&a.0));
        if let Some((_, best)) = candidates.first() {
            return best.clone();
        }
    }

    local_ip_address::local_ip()
        .map(|ip| ip.to_string())
        .unwrap_or_else(|_| "127.0.0.1".to_string())
}
