pub mod state;

use crate::mcp;
use crate::media::{self, ExportProgress};
use crate::model::*;
use crate::server::state::{AppState, ServerEvent};
use crate::ui;
use axum::body::Body;
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use futures_util::stream::Stream;
use serde::Deserialize;
use serde_json::{Value, json};
use std::convert::Infallible;
use std::path::Path;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio_stream::StreamExt;
use tokio_stream::wrappers::BroadcastStream;
use uuid::Uuid;

pub fn build_router(state: Arc<AppState>) -> Router {
    Router::new()
        // Embedded WebUI assets
        .route("/", get(serve_index))
        .route("/styles.css", get(serve_css))
        .route("/favicon.svg", get(serve_favicon))
        .route("/js/{file}", get(serve_js))
        // Live SSE event stream
        .route("/api/events", get(sse_events))
        // Project & State
        .route("/api/state", get(get_state))
        .route("/api/project/new", post(project_new))
        .route("/api/project/open", post(project_open))
        .route("/api/project/save", post(project_save))
        .route("/api/project/canvas", put(update_canvas))
        .route("/api/project/name", put(update_name))
        .route("/api/undo", post(undo_action))
        .route("/api/redo", post(redo_action))
        // Media bin & Range-capable streaming
        .route("/api/media/import", post(import_media))
        .route("/api/media/{id}", delete(delete_media))
        .route("/api/media/{id}/stream", get(stream_media))
        .route("/api/media/{id}/silences", post(api_detect_silences))
        .route("/api/media/{id}/beats", post(api_detect_beats))
        .route("/api/media/{id}/transcribe", post(api_transcribe))
        .route("/api/cache/{file}", get(serve_cache_file))
        // Tracks
        .route("/api/tracks", post(api_add_track))
        .route("/api/tracks/{id}", put(api_update_track).delete(api_remove_track))
        // Clips
        .route("/api/clips", post(api_add_clip))
        .route("/api/clips/text", post(api_add_text_clip))
        .route("/api/clips/sticker", post(api_add_sticker_clip))
        .route("/api/clips/adjustment", post(api_add_adjustment_clip))
        .route("/api/clips/{id}", put(api_update_clip).delete(api_delete_clip))
        .route("/api/clips/{id}/split", post(api_split_clip))
        .route("/api/clips/{id}/move", post(api_move_clip))
        .route("/api/clips/{id}/duplicate", post(api_duplicate_clip))
        .route("/api/clips/{id}/detach-audio", post(api_detach_audio))
        .route("/api/clips/{id}/freeze-frame", post(api_freeze_frame))
        .route("/api/clips/{id}/auto-cut-silences", post(api_auto_cut_silences))
        .route("/api/clips/{id}/keyframes", post(api_add_keyframe))
        .route("/api/clips/{id}/keyframes/{kf_id}", delete(api_delete_keyframe))
        // Markers & Subtitles
        .route("/api/markers", post(api_add_marker))
        .route("/api/markers/{id}", delete(api_delete_marker))
        .route("/api/subtitles/import", post(api_import_srt))
        .route("/api/subtitles/export", get(api_export_srt))
        // Export
        .route("/api/export", post(api_start_export))
        .route("/api/export/{job_id}", get(api_export_status))
        // Native file dialogs (GTK3 via rfd)
        .route("/api/dialog/open-media", post(api_dialog_open_media))
        .route("/api/dialog/open-project", post(api_dialog_open_project))
        .route("/api/dialog/save-project", post(api_dialog_save_project))
        .route("/api/dialog/save-export", post(api_dialog_save_export))
        .route("/api/dialog/open-lut", post(api_dialog_open_lut))
        // MCP Studio info & Streamable HTTP MCP JSON-RPC endpoint
        .route("/api/mcp/info", get(api_mcp_info))
        .route("/mcp", post(api_mcp_rpc))
        .with_state(state)
}

async fn serve_index() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
        ui::INDEX_HTML,
    )
}

async fn serve_css() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
        ui::STYLES_CSS,
    )
}

async fn serve_favicon() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "image/svg+xml")],
        ui::FAVICON_SVG,
    )
}

async fn serve_js(AxumPath(file): AxumPath<String>) -> Response {
    if let Some(src) = ui::js_asset(&file) {
        (
            [(header::CONTENT_TYPE, "application/javascript; charset=utf-8")],
            src,
        )
            .into_response()
    } else {
        (StatusCode::NOT_FOUND, "Not found").into_response()
    }
}

async fn sse_events(
    State(state): State<Arc<AppState>>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let rx = state.events_tx.subscribe();
    let stream = BroadcastStream::new(rx).filter_map(|msg| match msg {
        Ok(ev) => serde_json::to_string(&ev)
            .ok()
            .map(|data| Ok(Event::default().data(data))),
        Err(_) => None,
    });
    Sse::new(stream).keep_alive(KeepAlive::default())
}

async fn get_state(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    Json(state.snapshot().await)
}

#[derive(Deserialize)]
struct NewProjectReq {
    name: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    fps: Option<f64>,
}

async fn project_new(
    State(state): State<Arc<AppState>>,
    Json(req): Json<NewProjectReq>,
) -> impl IntoResponse {
    let proj = Project::new(
        req.name.unwrap_or_else(|| "Untitled Film".into()),
        req.width.unwrap_or(1920),
        req.height.unwrap_or(1080),
        req.fps.unwrap_or(30.0),
    );
    *state.session.write().await = ProjectSession::new(proj);
    state.notify_project_updated("ui", "New project");
    Json(state.snapshot().await)
}

#[derive(Deserialize)]
struct PathReq {
    path: String,
}

async fn project_open(
    State(state): State<Arc<AppState>>,
    Json(req): Json<PathReq>,
) -> Response {
    match tokio::fs::read_to_string(&req.path).await {
        Ok(raw) => match serde_json::from_str::<Project>(&raw) {
            Ok(mut proj) => {
                proj.project_path = Some(req.path);
                *state.session.write().await = ProjectSession::new(proj);
                state.notify_project_updated("ui", "Opened project");
                Json(state.snapshot().await).into_response()
            }
            Err(e) => err_resp(StatusCode::BAD_REQUEST, format!("Invalid project JSON: {e}")),
        },
        Err(e) => err_resp(StatusCode::BAD_REQUEST, format!("Cannot open file: {e}")),
    }
}

async fn project_save(
    State(state): State<Arc<AppState>>,
    Json(req): Json<PathReq>,
) -> Response {
    let mut sess = state.session.write().await;
    sess.project.project_path = Some(req.path.clone());
    sess.project.touch();
    let json_text = match serde_json::to_string_pretty(&sess.project) {
        Ok(t) => t,
        Err(e) => return err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    };
    if let Some(parent) = Path::new(&req.path).parent()
        && !parent.as_os_str().is_empty() {
            tokio::fs::create_dir_all(parent).await.ok();
        }
    if let Err(e) = tokio::fs::write(&req.path, json_text).await {
        return err_resp(StatusCode::INTERNAL_SERVER_ERROR, format!("Save failed: {e}"));
    }
    sess.dirty = false;
    drop(sess);
    Json(state.snapshot().await).into_response()
}

#[derive(Deserialize)]
struct CanvasReq {
    width: u32,
    height: u32,
    fps: f64,
    background: Option<String>,
}

async fn update_canvas(
    State(state): State<Arc<AppState>>,
    Json(req): Json<CanvasReq>,
) -> impl IntoResponse {
    state
        .session
        .write()
        .await
        .set_canvas(req.width, req.height, req.fps, req.background);
    state.notify_project_updated("ui", "Updated canvas");
    Json(state.snapshot().await)
}

#[derive(Deserialize)]
struct NameReq {
    name: String,
}

async fn update_name(
    State(state): State<Arc<AppState>>,
    Json(req): Json<NameReq>,
) -> impl IntoResponse {
    {
        let mut sess = state.session.write().await;
        sess.push_undo();
        sess.project.name = req.name;
    }
    state.notify_project_updated("ui", "Renamed project");
    Json(state.snapshot().await)
}

async fn undo_action(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    if state.session.write().await.undo() {
        state.notify_project_updated("ui", "Undo");
    }
    Json(state.snapshot().await)
}

async fn redo_action(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    if state.session.write().await.redo() {
        state.notify_project_updated("ui", "Redo");
    }
    Json(state.snapshot().await)
}

#[derive(Deserialize)]
struct ImportMediaReq {
    paths: Vec<String>,
    #[serde(default)]
    add_to_timeline: bool,
}

async fn import_media(
    State(state): State<Arc<AppState>>,
    Json(req): Json<ImportMediaReq>,
) -> Response {
    let mut imported = Vec::new();
    let mut errors = Vec::new();
    for p in req.paths {
        match media::probe_media(Path::new(&p), &state.cache_dir).await {
            Ok(asset) => {
                let mut sess = state.session.write().await;
                sess.push_undo();
                sess.project.media.push(asset.clone());
                if req.add_to_timeline {
                    let start = sess.project.duration();
                    let clip = Clip::from_media(&asset, start);
                    let _ = sess.add_clip_to_track(None, clip);
                }
                imported.push(asset);
            }
            Err(e) => errors.push(format!("{p}: {e}")),
        }
    }
    if !imported.is_empty() {
        state.notify_project_updated("ui", format!("Imported {} media", imported.len()));
    }
    Json(json!({
        "imported": imported,
        "errors": errors,
        "state": state.snapshot().await
    }))
    .into_response()
}

async fn delete_media(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
) -> impl IntoResponse {
    {
        let mut sess = state.session.write().await;
        sess.push_undo();
        sess.project.media.retain(|m| m.id != id);
    }
    state.notify_project_updated("ui", "Removed media asset");
    Json(state.snapshot().await)
}

/// Serve media asset with full HTTP Range support (206 Partial Content) for smooth HTML5 video seeking.
async fn stream_media(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
    headers: HeaderMap,
) -> Response {
    let path_str = {
        let sess = state.session.read().await;
        match sess.project.find_media(&id) {
            Some(m) => m.path.clone(),
            None => return (StatusCode::NOT_FOUND, "Media not found").into_response(),
        }
    };
    let path = Path::new(&path_str);
    let mut file = match tokio::fs::File::open(path).await {
        Ok(f) => f,
        Err(_) => return (StatusCode::NOT_FOUND, "File missing on disk").into_response(),
    };
    let file_size = match file.metadata().await {
        Ok(m) => m.len(),
        Err(_) => return (StatusCode::INTERNAL_SERVER_ERROR, "Metadata error").into_response(),
    };
    let mime = guess_mime(path);

    if let Some(range_hdr) = headers.get(header::RANGE).and_then(|v| v.to_str().ok())
        && let Some((start, end)) = parse_byte_range(range_hdr, file_size) {
            let chunk_len = (end - start + 1).min(4 * 1024 * 1024); // cap 4MB per range slice for snappy seeking
            let actual_end = start + chunk_len - 1;
            if file.seek(std::io::SeekFrom::Start(start)).await.is_err() {
                return (StatusCode::RANGE_NOT_SATISFIABLE, "Seek failed").into_response();
            }
            let mut buf = vec![0_u8; chunk_len as usize];
            if file.read_exact(&mut buf).await.is_err() {
                return (StatusCode::INTERNAL_SERVER_ERROR, "Read failed").into_response();
            }
            let mut resp = Response::new(Body::from(buf));
            *resp.status_mut() = StatusCode::PARTIAL_CONTENT;
            let h = resp.headers_mut();
            h.insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
            h.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
            if let Ok(v) = HeaderValue::from_str(&format!("bytes {start}-{actual_end}/{file_size}"))
            {
                h.insert(header::CONTENT_RANGE, v);
            }
            return resp;
        }

    match tokio::fs::read(path).await {
        Ok(bytes) => {
            let mut resp = Response::new(Body::from(bytes));
            let h = resp.headers_mut();
            h.insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
            h.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
            resp
        }
        Err(_) => (StatusCode::INTERNAL_SERVER_ERROR, "Read error").into_response(),
    }
}

async fn serve_cache_file(
    State(state): State<Arc<AppState>>,
    AxumPath(file): AxumPath<String>,
) -> Response {
    // Reject path traversal
    if file.contains('/') || file.contains('\\') || file.contains("..") {
        return (StatusCode::BAD_REQUEST, "Invalid cache filename").into_response();
    }
    let full = state.cache_dir.join(&file);
    match tokio::fs::read(&full).await {
        Ok(bytes) => {
            let mime = guess_mime(&full);
            ([(header::CONTENT_TYPE, mime)], bytes).into_response()
        }
        Err(_) => (StatusCode::NOT_FOUND, "Cache asset not found").into_response(),
    }
}

#[derive(Deserialize)]
struct SilenceReq {
    noise_db: Option<f64>,
    min_duration: Option<f64>,
}

async fn api_detect_silences(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<SilenceReq>,
) -> Response {
    let path = {
        let sess = state.session.read().await;
        match sess.project.find_media(&id) {
            Some(m) => m.path.clone(),
            None => return err_resp(StatusCode::NOT_FOUND, "Media not found"),
        }
    };
    match media::detect_silences(
        Path::new(&path),
        req.noise_db.unwrap_or(-35.0),
        req.min_duration.unwrap_or(0.45),
    )
    .await
    {
        Ok(list) => Json(json!({ "silences": list })).into_response(),
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

#[derive(Deserialize)]
struct BeatsReq {
    sensitivity: Option<f64>,
    add_markers: Option<bool>,
    offset: Option<f64>,
}

async fn api_detect_beats(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<BeatsReq>,
) -> Response {
    let path = {
        let sess = state.session.read().await;
        match sess.project.find_media(&id) {
            Some(m) => m.path.clone(),
            None => return err_resp(StatusCode::NOT_FOUND, "Media not found"),
        }
    };
    match media::detect_beats(Path::new(&path), req.sensitivity.unwrap_or(0.6)).await {
        Ok(beats) => {
            if req.add_markers.unwrap_or(true) && !beats.is_empty() {
                let off = req.offset.unwrap_or(0.0);
                let mut sess = state.session.write().await;
                sess.push_undo();
                for (i, &t) in beats.iter().enumerate() {
                    sess.project.markers.push(Marker {
                        id: Uuid::new_v4().to_string(),
                        time: (t + off).max(0.0),
                        label: format!("Beat {}", i + 1),
                        color: "#3aa884".into(),
                        kind: MarkerKind::Beat,
                    });
                }
                sess.project
                    .markers
                    .sort_by(|a, b| a.time.total_cmp(&b.time));
                drop(sess);
                state.notify_project_updated("ui", format!("Detected {} beats", beats.len()));
            }
            Json(json!({ "beats": beats, "state": state.snapshot().await })).into_response()
        }
        Err(e) => err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

#[derive(Deserialize)]
struct TranscribeReq {
    language: Option<String>,
}

async fn api_transcribe(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<TranscribeReq>,
) -> Response {
    let path = {
        let sess = state.session.read().await;
        match sess.project.find_media(&id) {
            Some(m) => m.path.clone(),
            None => return err_resp(StatusCode::NOT_FOUND, "Media not found"),
        }
    };
    match media::transcribe_to_srt(Path::new(&path), req.language.as_deref()).await {
        Ok(srt) => {
            let clips = match state.session.write().await.import_srt(&srt, None) {
                Ok(c) => c,
                Err(e) => return err_resp(StatusCode::BAD_REQUEST, e.to_string()),
            };
            state.notify_project_updated("ui", format!("Auto-captioned {} cues", clips.len()));
            Json(json!({ "srt": srt, "count": clips.len(), "state": state.snapshot().await }))
                .into_response()
        }
        Err(e) => err_resp(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

#[derive(Deserialize)]
struct AddTrackReq {
    name: String,
    kind: TrackKind,
}

async fn api_add_track(
    State(state): State<Arc<AppState>>,
    Json(req): Json<AddTrackReq>,
) -> impl IntoResponse {
    state.session.write().await.add_track(req.name, req.kind);
    state.notify_project_updated("ui", "Added track");
    Json(state.snapshot().await)
}

#[derive(Deserialize)]
struct UpdateTrackReq {
    name: Option<String>,
    muted: Option<bool>,
    solo: Option<bool>,
    locked: Option<bool>,
    visible: Option<bool>,
}

async fn api_update_track(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<UpdateTrackReq>,
) -> Response {
    {
        let mut sess = state.session.write().await;
        let Some(track) = sess.project.tracks.iter_mut().find(|t| t.id == id) else {
            return err_resp(StatusCode::NOT_FOUND, "Track not found");
        };
        if let Some(n) = req.name {
            track.name = n;
        }
        if let Some(m) = req.muted {
            track.muted = m;
        }
        if let Some(s) = req.solo {
            track.solo = s;
        }
        if let Some(l) = req.locked {
            track.locked = l;
        }
        if let Some(v) = req.visible {
            track.visible = v;
        }
    }
    state.notify_project_updated("ui", "Updated track");
    Json(state.snapshot().await).into_response()
}

async fn api_remove_track(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    match state.session.write().await.remove_track(&id) {
        Ok(()) => {
            state.notify_project_updated("ui", "Removed track");
            Json(state.snapshot().await).into_response()
        }
        Err(e) => err_resp(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

#[derive(Deserialize)]
struct AddClipReq {
    media_id: String,
    track_id: Option<String>,
    start: Option<f64>,
}

async fn api_add_clip(
    State(state): State<Arc<AppState>>,
    Json(req): Json<AddClipReq>,
) -> Response {
    let added = {
        let mut sess = state.session.write().await;
        let Some(asset) = sess.project.find_media(&req.media_id).cloned() else {
            return err_resp(StatusCode::NOT_FOUND, "Media not found");
        };
        let start = req.start.unwrap_or(0.0);
        let clip = Clip::from_media(&asset, start);
        match sess.add_clip_to_track(req.track_id.as_deref(), clip) {
            Ok(c) => c,
            Err(e) => return err_resp(StatusCode::BAD_REQUEST, e.to_string()),
        }
    };
    state.notify_project_updated("ui", format!("Added clip {}", added.name));
    Json(json!({ "clip": added, "state": state.snapshot().await })).into_response()
}

#[derive(Deserialize)]
struct AddTextClipReq {
    text: TextContent,
    start: f64,
    duration: f64,
    track_id: Option<String>,
    y: Option<f64>,
}

async fn api_add_text_clip(
    State(state): State<Arc<AppState>>,
    Json(req): Json<AddTextClipReq>,
) -> Response {
    let mut clip = Clip::new_text(req.text, req.start, req.duration);
    if let Some(y) = req.y {
        clip.transform.y = y;
    }
    let added = match state
        .session
        .write()
        .await
        .add_clip_to_track(req.track_id.as_deref(), clip)
    {
        Ok(c) => c,
        Err(e) => return err_resp(StatusCode::BAD_REQUEST, e.to_string()),
    };
    state.notify_project_updated("ui", format!("Added title {}", added.name));
    Json(json!({ "clip": added, "state": state.snapshot().await })).into_response()
}

#[derive(Deserialize)]
struct AddStickerReq {
    sticker: StickerContent,
    start: f64,
    duration: f64,
    track_id: Option<String>,
}

async fn api_add_sticker_clip(
    State(state): State<Arc<AppState>>,
    Json(req): Json<AddStickerReq>,
) -> Response {
    let clip = Clip::new_sticker(req.sticker, req.start, req.duration);
    let added = match state
        .session
        .write()
        .await
        .add_clip_to_track(req.track_id.as_deref(), clip)
    {
        Ok(c) => c,
        Err(e) => return err_resp(StatusCode::BAD_REQUEST, e.to_string()),
    };
    state.notify_project_updated("ui", format!("Added graphic {}", added.name));
    Json(json!({ "clip": added, "state": state.snapshot().await })).into_response()
}

#[derive(Deserialize)]
struct AddAdjReq {
    name: String,
    lut_preset: Option<String>,
    effect_kind: Option<EffectKind>,
    start: f64,
    duration: f64,
}

async fn api_add_adjustment_clip(
    State(state): State<Arc<AppState>>,
    Json(req): Json<AddAdjReq>,
) -> Response {
    let mut clip = Clip::new_adjustment(req.name, req.start, req.duration);
    if let Some(p) = req.lut_preset {
        clip.color.apply_preset(&p);
    }
    if let Some(ek) = req.effect_kind {
        clip.effects.push(VideoEffect::new(ek, 0.55));
    }
    let added = match state.session.write().await.add_clip_to_track(None, clip) {
        Ok(c) => c,
        Err(e) => return err_resp(StatusCode::BAD_REQUEST, e.to_string()),
    };
    state.notify_project_updated("ui", format!("Added adjustment {}", added.name));
    Json(json!({ "clip": added, "state": state.snapshot().await })).into_response()
}

async fn api_update_clip(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
    Json(updated): Json<Clip>,
) -> Response {
    {
        let mut sess = state.session.write().await;
        if sess.project.find_clip(&id).is_none() {
            return err_resp(StatusCode::NOT_FOUND, "Clip not found");
        }
        sess.push_undo();
        if let Some(c) = sess.project.find_clip_mut(&id) {
            *c = updated;
            c.id = id;
        }
    }
    state.notify_project_updated("ui", "Updated clip");
    Json(state.snapshot().await).into_response()
}

#[derive(Deserialize)]
struct DeleteQuery {
    #[serde(default)]
    ripple: bool,
}

async fn api_delete_clip(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
    Query(q): Query<DeleteQuery>,
) -> Response {
    match state.session.write().await.delete_clip(&id, q.ripple) {
        Ok(()) => {
            state.notify_project_updated("ui", "Deleted clip");
            Json(state.snapshot().await).into_response()
        }
        Err(e) => err_resp(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

#[derive(Deserialize)]
struct SplitReq {
    at_time: f64,
}

async fn api_split_clip(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<SplitReq>,
) -> Response {
    match state.session.write().await.split_clip(&id, req.at_time) {
        Ok((left, right)) => {
            state.notify_project_updated("ui", "Split clip");
            Json(json!({ "left": left, "right": right, "state": state.snapshot().await }))
                .into_response()
        }
        Err(e) => err_resp(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

#[derive(Deserialize)]
struct MoveReq {
    start: f64,
    track_id: Option<String>,
}

async fn api_move_clip(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<MoveReq>,
) -> Response {
    match state
        .session
        .write()
        .await
        .move_clip(&id, req.start, req.track_id.as_deref())
    {
        Ok(clip) => {
            state.notify_project_updated("ui", "Moved clip");
            Json(json!({ "clip": clip, "state": state.snapshot().await })).into_response()
        }
        Err(e) => err_resp(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

async fn api_duplicate_clip(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    match state.session.write().await.duplicate_clip(&id) {
        Ok(clip) => {
            state.notify_project_updated("ui", "Duplicated clip");
            Json(json!({ "clip": clip, "state": state.snapshot().await })).into_response()
        }
        Err(e) => err_resp(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

async fn api_detach_audio(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    match state.session.write().await.detach_audio(&id) {
        Ok(clip) => {
            state.notify_project_updated("ui", "Detached audio");
            Json(json!({ "clip": clip, "state": state.snapshot().await })).into_response()
        }
        Err(e) => err_resp(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

#[derive(Deserialize)]
struct FreezeReq {
    at_time: f64,
    duration: Option<f64>,
}

async fn api_freeze_frame(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<FreezeReq>,
) -> Response {
    let (media_path, src_time, clip_name) = {
        let sess = state.session.read().await;
        let Some((_, clip)) = sess.project.find_clip(&id) else {
            return err_resp(StatusCode::NOT_FOUND, "Clip not found");
        };
        let Some(mid) = &clip.media_id else {
            return err_resp(StatusCode::BAD_REQUEST, "Clip has no media");
        };
        let Some(asset) = sess.project.find_media(mid) else {
            return err_resp(StatusCode::NOT_FOUND, "Media not found");
        };
        let local = (req.at_time - clip.start).clamp(0.0, clip.duration);
        (asset.path.clone(), clip.source_in + local * clip.speed, clip.name.clone())
    };

    let png = match media::extract_frame_png(Path::new(&media_path), src_time, 1920).await {
        Ok(b) => b,
        Err(e) => return err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    };
    tokio::fs::create_dir_all(&state.cache_dir).await.ok();
    let frame_path = state
        .cache_dir
        .join(format!("freeze_{}.png", Uuid::new_v4()));
    if let Err(e) = tokio::fs::write(&frame_path, png).await {
        return err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string());
    }
    let mut asset = match media::probe_media(&frame_path, &state.cache_dir).await {
        Ok(a) => a,
        Err(e) => return err_resp(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    };
    asset.name = format!("{clip_name} · Freeze");
    let dur = req.duration.unwrap_or(2.5).clamp(0.2, 30.0);
    let mut clip = Clip::from_media(&asset, req.at_time);
    clip.duration = dur;
    clip.source_out = dur;
    {
        let mut sess = state.session.write().await;
        sess.project.media.push(asset);
        let _ = sess.add_clip_to_track(None, clip.clone());
    }
    state.notify_project_updated("ui", "Created freeze frame");
    Json(json!({ "clip": clip, "state": state.snapshot().await })).into_response()
}

#[derive(Deserialize)]
struct AutoCutReq {
    noise_db: Option<f64>,
    min_duration: Option<f64>,
    padding: Option<f64>,
    ripple: Option<bool>,
}

async fn api_auto_cut_silences(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<AutoCutReq>,
) -> Response {
    let args = json!({
        "clip_id": id,
        "noise_db": req.noise_db.unwrap_or(-35.0),
        "min_duration": req.min_duration.unwrap_or(0.45),
        "padding": req.padding.unwrap_or(0.08),
        "ripple": req.ripple.unwrap_or(true)
    });
    match mcp::tools::execute_tool(&state, "auto_cut_silences", &args).await {
        Ok(_) => Json(state.snapshot().await).into_response(),
        Err(e) => err_resp(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

#[derive(Deserialize)]
struct KeyframeReq {
    time: f64,
    property: KeyframeProp,
    value: f64,
    easing: Option<Easing>,
}

async fn api_add_keyframe(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
    Json(req): Json<KeyframeReq>,
) -> Response {
    match state.session.write().await.add_keyframe(
        &id,
        req.time,
        req.property,
        req.value,
        req.easing.unwrap_or(Easing::Cinematic),
    ) {
        Ok(kf) => {
            state.notify_project_updated("ui", "Added keyframe");
            Json(json!({ "keyframe": kf, "state": state.snapshot().await })).into_response()
        }
        Err(e) => err_resp(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

async fn api_delete_keyframe(
    State(state): State<Arc<AppState>>,
    AxumPath((id, kf_id)): AxumPath<(String, String)>,
) -> Response {
    {
        let mut sess = state.session.write().await;
        if sess.project.find_clip(&id).is_none() {
            return err_resp(StatusCode::NOT_FOUND, "Clip not found");
        }
        sess.push_undo();
        if let Some(c) = sess.project.find_clip_mut(&id) {
            c.keyframes.retain(|k| k.id != kf_id);
        }
    }
    state.notify_project_updated("ui", "Removed keyframe");
    Json(state.snapshot().await).into_response()
}

#[derive(Deserialize)]
struct AddMarkerReq {
    time: f64,
    label: String,
    color: Option<String>,
    kind: Option<MarkerKind>,
}

async fn api_add_marker(
    State(state): State<Arc<AppState>>,
    Json(req): Json<AddMarkerReq>,
) -> impl IntoResponse {
    state.session.write().await.add_marker(
        req.time,
        req.label,
        req.color,
        req.kind.unwrap_or(MarkerKind::Manual),
    );
    state.notify_project_updated("ui", "Added marker");
    Json(state.snapshot().await)
}

async fn api_delete_marker(
    State(state): State<Arc<AppState>>,
    AxumPath(id): AxumPath<String>,
) -> impl IntoResponse {
    {
        let mut sess = state.session.write().await;
        sess.push_undo();
        sess.project.markers.retain(|m| m.id != id);
    }
    state.notify_project_updated("ui", "Removed marker");
    Json(state.snapshot().await)
}

#[derive(Deserialize)]
struct ImportSrtReq {
    srt_text: String,
    track_id: Option<String>,
}

async fn api_import_srt(
    State(state): State<Arc<AppState>>,
    Json(req): Json<ImportSrtReq>,
) -> Response {
    match state
        .session
        .write()
        .await
        .import_srt(&req.srt_text, req.track_id.as_deref())
    {
        Ok(clips) => {
            state.notify_project_updated("ui", format!("Imported {} captions", clips.len()));
            Json(json!({ "count": clips.len(), "state": state.snapshot().await })).into_response()
        }
        Err(e) => err_resp(StatusCode::BAD_REQUEST, e.to_string()),
    }
}

async fn api_export_srt(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let srt = {
        let sess = state.session.read().await;
        export_srt(&sess.project)
    };
    ([(header::CONTENT_TYPE, "text/plain; charset=utf-8")], srt)
}

async fn api_start_export(
    State(state): State<Arc<AppState>>,
    Json(settings): Json<ExportSettings>,
) -> impl IntoResponse {
    let job_id = Uuid::new_v4().to_string();
    let project = state.session.read().await.project.clone();
    let initial = ExportProgress {
        job_id: job_id.clone(),
        status: "running".into(),
        progress: 0.0,
        speed: "0.0x".into(),
        output_path: settings.output_path.clone(),
        error: None,
    };
    state
        .exports
        .write()
        .await
        .insert(job_id.clone(), initial.clone());

    let state_clone = state.clone();
    let jid = job_id.clone();
    tokio::spawn(async move {
        let st = state_clone.clone();
        let res = media::run_export(&project, &settings, &jid, move |prog| {
            let st_inner = st.clone();
            let p_clone = prog.clone();
            tokio::spawn(async move {
                st_inner
                    .exports
                    .write()
                    .await
                    .insert(p_clone.job_id.clone(), p_clone.clone());
                let _ = st_inner
                    .events_tx
                    .send(ServerEvent::ExportProgress(p_clone));
            });
        })
        .await;
        if let Err(e) = res {
            let fail = ExportProgress {
                job_id: jid.clone(),
                status: "failed".into(),
                progress: 0.0,
                speed: "0x".into(),
                output_path: settings.output_path,
                error: Some(e.to_string()),
            };
            state_clone.exports.write().await.insert(jid, fail.clone());
            let _ = state_clone.events_tx.send(ServerEvent::ExportProgress(fail));
        }
    });

    Json(initial)
}

async fn api_export_status(
    State(state): State<Arc<AppState>>,
    AxumPath(job_id): AxumPath<String>,
) -> Response {
    match state.exports.read().await.get(&job_id).cloned() {
        Some(p) => Json(p).into_response(),
        None => err_resp(StatusCode::NOT_FOUND, "Export job not found"),
    }
}

async fn api_mcp_info(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let port = *state.server_port.read().await;
    let log = state.mcp_log.read().await.clone();
    let tools = mcp::tools::tool_definitions();
    let tool_count = tools.as_array().map(|a| a.len()).unwrap_or(0);
    Json(json!({
        "protocol_version": mcp::MCP_PROTOCOL_VERSION,
        "binary_path": state.binary_path,
        "http_endpoint": format!("http://127.0.0.1:{port}/mcp"),
        "stdio_command": format!("{} --mcp", state.binary_path),
        "tool_count": tool_count,
        "tools": tools,
        "recent_actions": log,
        "client_configs": {
            "claude_desktop": {
                "mcpServers": {
                    "kinoform": {
                        "command": state.binary_path,
                        "args": ["--mcp"]
                    }
                }
            },
            "http_streamable": {
                "mcpServers": {
                    "kinoform": {
                        "url": format!("http://127.0.0.1:{port}/mcp")
                    }
                }
            }
        }
    }))
}

async fn api_mcp_rpc(
    State(state): State<Arc<AppState>>,
    Json(req): Json<Value>,
) -> Response {
    match mcp::handle_rpc(&state, req).await {
        Some(resp) => Json(resp).into_response(),
        None => StatusCode::ACCEPTED.into_response(),
    }
}

// Native GTK3 file dialogs via `rfd` when desktop feature is enabled
async fn api_dialog_open_media() -> impl IntoResponse {
    #[cfg(feature = "desktop")]
    {
        let paths = tokio::task::spawn_blocking(|| {
            rfd::FileDialog::new()
                .set_title("Import Media — Kinoform")
                .add_filter(
                    "Media Files",
                    &[
                        "mp4", "mov", "mkv", "webm", "avi", "m4v", "mp3", "wav", "flac", "ogg",
                        "m4a", "aac", "png", "jpg", "jpeg", "webp", "gif",
                    ],
                )
                .pick_files()
                .unwrap_or_default()
                .into_iter()
                .map(|p| p.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
        })
        .await
        .unwrap_or_default();
        Json(json!({ "paths": paths }))
    }
    #[cfg(not(feature = "desktop"))]
    {
        Json(json!({ "paths": Vec::<String>::new(), "headless": true }))
    }
}

async fn api_dialog_open_project() -> impl IntoResponse {
    #[cfg(feature = "desktop")]
    {
        let path = tokio::task::spawn_blocking(|| {
            rfd::FileDialog::new()
                .set_title("Open Project — Kinoform")
                .add_filter("Kinoform Project", &["kform", "json"])
                .pick_file()
                .map(|p| p.to_string_lossy().into_owned())
        })
        .await
        .ok()
        .flatten();
        Json(json!({ "path": path }))
    }
    #[cfg(not(feature = "desktop"))]
    {
        Json(json!({ "path": Value::Null, "headless": true }))
    }
}

async fn api_dialog_save_project() -> impl IntoResponse {
    #[cfg(feature = "desktop")]
    {
        let path = tokio::task::spawn_blocking(|| {
            rfd::FileDialog::new()
                .set_title("Save Project — Kinoform")
                .set_file_name("untitled.kform")
                .add_filter("Kinoform Project", &["kform"])
                .save_file()
                .map(|p| p.to_string_lossy().into_owned())
        })
        .await
        .ok()
        .flatten();
        Json(json!({ "path": path }))
    }
    #[cfg(not(feature = "desktop"))]
    {
        Json(json!({ "path": Value::Null, "headless": true }))
    }
}

async fn api_dialog_save_export() -> impl IntoResponse {
    #[cfg(feature = "desktop")]
    {
        let path = tokio::task::spawn_blocking(|| {
            rfd::FileDialog::new()
                .set_title("Export Video — Kinoform")
                .set_file_name("kinoform-export.mp4")
                .add_filter("Video / Audio", &["mp4", "mov", "webm", "gif", "mp3", "wav"])
                .save_file()
                .map(|p| p.to_string_lossy().into_owned())
        })
        .await
        .ok()
        .flatten();
        Json(json!({ "path": path }))
    }
    #[cfg(not(feature = "desktop"))]
    {
        Json(json!({ "path": Value::Null, "headless": true }))
    }
}

async fn api_dialog_open_lut() -> impl IntoResponse {
    #[cfg(feature = "desktop")]
    {
        let path = tokio::task::spawn_blocking(|| {
            rfd::FileDialog::new()
                .set_title("Load 3D LUT (.cube) — Kinoform")
                .add_filter("3D LUT", &["cube", "3dl"])
                .pick_file()
                .map(|p| p.to_string_lossy().into_owned())
        })
        .await
        .ok()
        .flatten();
        Json(json!({ "path": path }))
    }
    #[cfg(not(feature = "desktop"))]
    {
        Json(json!({ "path": Value::Null, "headless": true }))
    }
}

fn err_resp(status: StatusCode, msg: impl Into<String>) -> Response {
    (status, Json(json!({ "error": msg.into() }))).into_response()
}

fn parse_byte_range(hdr: &str, size: u64) -> Option<(u64, u64)> {
    let spec = hdr.strip_prefix("bytes=")?.split(',').next()?.trim();
    let (a, b) = spec.split_once('-')?;
    if size == 0 {
        return None;
    }
    let start: u64 = if a.is_empty() {
        let suffix: u64 = b.parse().ok()?;
        size.saturating_sub(suffix)
    } else {
        a.parse().ok()?
    };
    let end: u64 = if b.is_empty() {
        size - 1
    } else {
        b.parse::<u64>().ok()?.min(size - 1)
    };
    (start <= end && start < size).then_some((start, end))
}

fn guess_mime(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("mp4" | "m4v") => "video/mp4",
        Some("webm") => "video/webm",
        Some("mov") => "video/quicktime",
        Some("mkv") => "video/x-matroska",
        Some("avi") => "video/x-msvideo",
        Some("mp3") => "audio/mpeg",
        Some("wav") => "audio/wav",
        Some("ogg") => "audio/ogg",
        Some("flac") => "audio/flac",
        Some("m4a" | "aac") => "audio/mp4",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("svg") => "image/svg+xml",
        _ => "application/octet-stream",
    }
}
