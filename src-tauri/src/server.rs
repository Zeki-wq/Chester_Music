use crate::db::Database;
use crate::innertube::InnerTube;
use crate::models::{DeviceLinkInfo, PlayerState};
use axum::{
    body::Body,
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Path, Query, State,
    },
    http::{header, HeaderMap, StatusCode},
    response::{Html, IntoResponse, Response},
    routing::get,
    Router,
};
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};
use tauri::{AppHandle, Emitter};
use tokio::sync::{broadcast, RwLock};

#[derive(Clone)]
pub struct LocalServerState {
    pub db: Arc<Database>,
    pub yt: InnerTube,
    pub player_state: Arc<RwLock<PlayerState>>,
    pub state_tx: broadcast::Sender<String>,
    pub connected_clients: Arc<AtomicUsize>,
    pub app_handle: AppHandle,
    pub port: u16,
}

#[derive(Deserialize)]
struct StreamQuery {
    quality: Option<String>,
}

pub async fn start_local_server(
    db: Arc<Database>,
    yt: InnerTube,
    app_handle: AppHandle,
) -> Result<LocalServerState, String> {
    let listener = tokio::net::TcpListener::bind("0.0.0.0:0")
        .await
        .map_err(|e| format!("Local server bind failed: {}", e))?;
    let port = listener
        .local_addr()
        .map_err(|e| e.to_string())?
        .port();

    let (state_tx, _) = broadcast::channel::<String>(32);
    let state = LocalServerState {
        db,
        yt,
        player_state: Arc::new(RwLock::new(PlayerState::default())),
        state_tx,
        connected_clients: Arc::new(AtomicUsize::new(0)),
        app_handle,
        port,
    };

    let router = Router::new()
        .route("/stream/:video_id", get(stream_audio).options(cors_preflight))
        .route("/remote", get(remote_ui))
        .route("/ws", get(ws_handler))
        .with_state(state.clone());

    tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });

    Ok(state)
}

impl LocalServerState {
    pub async fn update_player_state(&self, new_state: PlayerState) {
        {
            let mut guard = self.player_state.write().await;
            *guard = new_state.clone();
        }
        if let Ok(json) = serde_json::to_string(&new_state) {
            let _ = self.state_tx.send(json);
        }
    }

    pub fn get_device_link_info(&self) -> DeviceLinkInfo {
        let ip = local_ip_address::local_ip()
            .map(|ip| ip.to_string())
            .unwrap_or_else(|_| "127.0.0.1".to_string());
        let url = format!("http://{}:{}/remote", ip, self.port);

        let qr_svg = qrcode::QrCode::new(url.as_bytes())
            .map(|code| {
                code.render::<qrcode::render::svg::Color>()
                    .min_dimensions(180, 180)
                    .dark_color(qrcode::render::svg::Color("#0A0B0D"))
                    .light_color(qrcode::render::svg::Color("#FFFFFF"))
                    .build()
            })
            .unwrap_or_default();

        DeviceLinkInfo {
            url,
            ip,
            port: self.port,
            qr_svg,
            connected_clients: self.connected_clients.load(Ordering::Relaxed),
        }
    }
}

async fn cors_preflight() -> Response {
    Response::builder()
        .status(StatusCode::NO_CONTENT)
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header(header::ACCESS_CONTROL_ALLOW_METHODS, "GET, HEAD, OPTIONS")
        .header(
            header::ACCESS_CONTROL_ALLOW_HEADERS,
            "Range, Content-Type, Accept, Origin",
        )
        .header(
            header::ACCESS_CONTROL_EXPOSE_HEADERS,
            "Content-Length, Content-Range, Accept-Ranges, Content-Type",
        )
        .header(header::ACCESS_CONTROL_MAX_AGE, "86400")
        .body(Body::empty())
        .unwrap_or_else(|_| StatusCode::NO_CONTENT.into_response())
}

async fn stream_audio(
    State(state): State<LocalServerState>,
    Path(video_id): Path<String>,
    Query(q): Query<StreamQuery>,
    headers: HeaderMap,
) -> Response {
    // 1) Serve offline downloaded file directly if available (0 bytes internet!)
    if let Some(local_path) = state.db.get_download_path(&video_id) {
        if let Ok(bytes) = tokio::fs::read(&local_path).await {
            let total = bytes.len();
            let mime = if local_path.ends_with(".webm") {
                "audio/webm"
            } else {
                "audio/mp4"
            };
            if let Some(range_val) = headers.get(header::RANGE).and_then(|v| v.to_str().ok()) {
                if let Some(r) = range_val.strip_prefix("bytes=") {
                    let mut parts = r.split('-');
                    let start: usize = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
                    let end: usize = parts
                        .next()
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(total.saturating_sub(1))
                        .min(total.saturating_sub(1));
                    if start <= end && start < total {
                        let slice = bytes[start..=end].to_vec();
                        return Response::builder()
                            .status(StatusCode::PARTIAL_CONTENT)
                            .header(header::CONTENT_TYPE, mime)
                            .header(header::ACCEPT_RANGES, "bytes")
                            .header(header::CONTENT_LENGTH, slice.len())
                            .header(
                                header::CONTENT_RANGE,
                                format!("bytes {}-{}/{}", start, end, total),
                            )
                            .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
                            .header(
                                header::ACCESS_CONTROL_EXPOSE_HEADERS,
                                "Content-Length, Content-Range, Accept-Ranges, Content-Type",
                            )
                            .body(Body::from(slice))
                            .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
                    }
                }
            }
            return Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, mime)
                .header(header::ACCEPT_RANGES, "bytes")
                .header(header::CONTENT_LENGTH, total)
                .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
                .header(
                    header::ACCESS_CONTROL_EXPOSE_HEADERS,
                    "Content-Length, Content-Range, Accept-Ranges, Content-Type",
                )
                .body(Body::from(bytes))
                .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
        }
    }

    // 2) Otherwise stream from YouTube in bounded 512KB chunks (YouTube rejects open-ended `bytes=0-` with 403)
    let quality = q.quality.unwrap_or_else(|| "normal".to_string());
    let (req_start, req_end) = parse_range_header(headers.get(header::RANGE));
    const CHUNK_SIZE: u64 = 512 * 1024;

    let mut attempt = 0;
    let (stream_info, upstream) = loop {
        let info = match state.yt.resolve_stream(&video_id, &quality).await {
            Ok(info) => info,
            Err(e) => {
                return Response::builder()
                    .status(StatusCode::BAD_GATEWAY)
                    .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
                    .body(Body::from(format!("Stream error: {}", e)))
                    .unwrap_or_else(|_| StatusCode::BAD_GATEWAY.into_response());
            }
        };

        let mut end = match req_end {
            Some(e) if e >= req_start => e.min(req_start + CHUNK_SIZE - 1),
            _ => req_start + CHUNK_SIZE - 1,
        };
        if let Some(total) = info.content_length {
            if total > 0 {
                if req_start >= total {
                    return Response::builder()
                        .status(StatusCode::RANGE_NOT_SATISFIABLE)
                        .header(header::CONTENT_RANGE, format!("bytes */{}", total))
                        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
                        .body(Body::empty())
                        .unwrap_or_else(|_| StatusCode::RANGE_NOT_SATISFIABLE.into_response());
                }
                end = end.min(total - 1);
            }
        }

        let bounded_range = format!("bytes={}-{}", req_start, end);
        let req = state
            .yt
            .http_client()
            .get(&info.stream_url)
            .header(header::USER_AGENT, &info.user_agent)
            .header(header::RANGE, bounded_range);

        match req.send().await {
            Ok(r) if (r.status().as_u16() == 403 || r.status().as_u16() == 410) && attempt == 0 => {
                state.yt.invalidate_stream(&video_id).await;
                attempt += 1;
                continue;
            }
            Ok(r) => break (info, r),
            Err(e) => {
                return Response::builder()
                    .status(StatusCode::BAD_GATEWAY)
                    .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
                    .body(Body::from(format!("Upstream error: {}", e)))
                    .unwrap_or_else(|_| StatusCode::BAD_GATEWAY.into_response());
            }
        }
    };

    let status = StatusCode::from_u16(upstream.status().as_u16()).unwrap_or(StatusCode::OK);
    let mut resp_builder = Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, &stream_info.mime_type)
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .header(
            header::ACCESS_CONTROL_EXPOSE_HEADERS,
            "Content-Length, Content-Range, Accept-Ranges, Content-Type",
        );

    if let Some(cl) = upstream.headers().get(header::CONTENT_LENGTH) {
        resp_builder = resp_builder.header(header::CONTENT_LENGTH, cl);
    }
    if let Some(cr) = upstream.headers().get(header::CONTENT_RANGE) {
        resp_builder = resp_builder.header(header::CONTENT_RANGE, cr);
    }

    let body = Body::from_stream(upstream.bytes_stream());
    resp_builder.body(body).unwrap_or_else(|_| {
        (StatusCode::INTERNAL_SERVER_ERROR, "Body error").into_response()
    })
}

fn parse_range_header(val: Option<&axum::http::HeaderValue>) -> (u64, Option<u64>) {
    let Some(s) = val.and_then(|v| v.to_str().ok()) else {
        return (0, None);
    };
    let Some(rest) = s.strip_prefix("bytes=") else {
        return (0, None);
    };
    let first_range = rest.split(',').next().unwrap_or("");
    let mut parts = first_range.split('-');
    let start = parts.next().and_then(|p| p.trim().parse::<u64>().ok()).unwrap_or(0);
    let end = parts.next().and_then(|p| p.trim().parse::<u64>().ok());
    (start, end)
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<LocalServerState>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_ws(socket, state))
}

async fn handle_ws(socket: WebSocket, state: LocalServerState) {
    state.connected_clients.fetch_add(1, Ordering::Relaxed);
    let (mut sender, mut receiver) = socket.split();

    // Send initial state immediately
    {
        let current = state.player_state.read().await.clone();
        if let Ok(json) = serde_json::to_string(&current) {
            let _ = sender.send(Message::Text(json)).await;
        }
    }

    let mut rx = state.state_tx.subscribe();
    let send_task = tokio::spawn(async move {
        while let Ok(msg) = rx.recv().await {
            if sender.send(Message::Text(msg)).await.is_err() {
                break;
            }
        }
    });

    let app = state.app_handle.clone();
    while let Some(Ok(msg)) = receiver.next().await {
        if let Message::Text(text) = msg {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&text) {
                let _ = app.emit("remote-command", val);
            }
        }
    }

    send_task.abort();
    state.connected_clients.fetch_sub(1, Ordering::Relaxed);
}

async fn remote_ui() -> Html<&'static str> {
    Html(REMOTE_HTML)
}

const REMOTE_HTML: &str = r#"<!doctype html>
<html lang="tr">
<head>
<meta charset="utf-8"/>
<meta name="viewport" content="width=device-width,initial-scale=1,maximum-scale=1,user-scalable=no"/>
<title>Chester Music — Uzaktan Kumanda</title>
<style>
  :root{--bg:#0A0B0D;--surface:#14161A;--accent:#C9A227;--text:#F4F4F5;--muted:#9CA3AF}
  *{box-sizing:border-box;margin:0;padding:0;font-family:-apple-system,BlinkMacSystemFont,'Inter',sans-serif}
  body{background:var(--bg);color:var(--text);min-height:100vh;display:flex;flex-direction:column;align-items:center;justify-content:center;padding:24px}
  .card{width:100%;max-width:380px;background:var(--surface);border:1px solid #22252C;border-radius:20px;padding:24px;text-align:center}
  .badge{display:inline-block;font-size:11px;letter-spacing:.08em;text-transform:uppercase;color:var(--accent);margin-bottom:16px}
  .art{width:220px;height:220px;border-radius:14px;object-fit:cover;background:#1C1F26;margin:0 auto 18px;display:block}
  h1{font-size:18px;font-weight:600;margin-bottom:4px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  p{font-size:14px;color:var(--muted);margin-bottom:20px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
  .controls{display:flex;align-items:center;justify-content:center;gap:18px;margin-bottom:20px}
  button{background:#1E2128;color:var(--text);border:none;border-radius:50%;width:52px;height:52px;font-size:20px;cursor:pointer;display:flex;align-items:center;justify-content:center}
  button.play{background:var(--accent);color:#0A0B0D;width:64px;height:64px;font-size:24px;font-weight:700}
  .vol{display:flex;align-items:center;gap:10px;color:var(--muted);font-size:13px}
  input[type=range]{flex:1;accent-color:var(--accent)}
  .status{margin-top:14px;font-size:12px;color:var(--muted)}
</style>
</head>
<body>
<div class="card">
  <div class="badge">Chester Music • Uzaktan Kumanda</div>
  <img id="art" class="art" src="" alt=""/>
  <h1 id="title">Bağlanıyor...</h1>
  <p id="artist">PC ile eşleşiyor</p>
  <div class="controls">
    <button onclick="send({type:'prev'})">⏮</button>
    <button id="playBtn" class="play" onclick="send({type:'toggle'})">▶</button>
    <button onclick="send({type:'next'})">⏭</button>
  </div>
  <div class="vol">
    <span>Ses</span>
    <input id="vol" type="range" min="0" max="1" step="0.02" value="0.8" oninput="send({type:'volume',value:parseFloat(this.value)})"/>
  </div>
  <div id="status" class="status">Yerel ağ üzerinden bağlı</div>
</div>
<script>
  let ws;
  function connect(){
    const proto = location.protocol === 'https:' ? 'wss:' : 'ws:';
    ws = new WebSocket(`${proto}//${location.host}/ws`);
    ws.onopen = () => document.getElementById('status').textContent = 'PC ile canlı senkronize';
    ws.onclose = () => { document.getElementById('status').textContent = 'Yeniden bağlanıyor...'; setTimeout(connect, 2000); };
    ws.onmessage = (e) => {
      const s = JSON.parse(e.data);
      if (s.currentTrack) {
        document.getElementById('title').textContent = s.currentTrack.title;
        document.getElementById('artist').textContent = s.currentTrack.artist;
        if (s.currentTrack.thumbnail) document.getElementById('art').src = s.currentTrack.thumbnail;
      } else {
        document.getElementById('title').textContent = 'Şu an çalan yok';
        document.getElementById('artist').textContent = 'PC üzerinden bir şarkı başlat';
      }
      document.getElementById('playBtn').textContent = s.isPlaying ? '⏸' : '▶';
      document.getElementById('vol').value = s.volume ?? 0.8;
    };
  }
  function send(cmd){ if(ws && ws.readyState === 1) ws.send(JSON.stringify(cmd)); }
  connect();
</script>
</body>
</html>"#;
