pub mod stdio;
pub mod tools;

use crate::server::state::AppState;
use serde_json::{Value, json};
use std::sync::Arc;

pub const MCP_PROTOCOL_VERSION: &str = "2024-11-05";

pub async fn handle_rpc(state: &Arc<AppState>, req: Value) -> Option<Value> {
    let id = req.get("id").cloned();
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");
    let params = req.get("params").cloned().unwrap_or_else(|| json!({}));

    // Notifications have no id and expect no JSON-RPC reply
    if id.is_none() && method.starts_with("notifications/") {
        return None;
    }

    let result = match method {
        "initialize" => Ok(json!({
            "protocolVersion": MCP_PROTOCOL_VERSION,
            "capabilities": {
                "tools": { "listChanged": false },
                "resources": { "subscribe": false, "listChanged": false },
                "prompts": { "listChanged": false }
            },
            "serverInfo": {
                "name": "kinoform",
                "version": env!("CARGO_PKG_VERSION")
            },
            "instructions": "Kinoform is a Linux non-linear video editor. Inspect state with get_project_state, import videos with import_media, edit tracks/clips/color/effects/keyframes/subtitles, visually inspect frames via extract_frame_preview, and export via export_video."
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools::tool_definitions() })),
        "tools/call" => {
            let tool_name = params
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            match tools::execute_tool(state, tool_name, &args).await {
                Ok(val) => Ok(val),
                Err(err) => Ok(json!({
                    "isError": true,
                    "content": [{ "type": "text", "text": err.to_string() }]
                })),
            }
        }
        "resources/list" => Ok(json!({
            "resources": [
                {
                    "uri": "kinoform://project",
                    "name": "Current Project JSON",
                    "description": "Complete Kinoform project model including canvas, tracks, clips, and markers.",
                    "mimeType": "application/json"
                },
                {
                    "uri": "kinoform://media",
                    "name": "Media Bin Assets",
                    "description": "Imported videos, audio files, and images with metadata.",
                    "mimeType": "application/json"
                },
                {
                    "uri": "kinoform://luts",
                    "name": "Built-in Cinematic LUT Presets",
                    "description": "Catalog of available film look presets and visual effects.",
                    "mimeType": "application/json"
                }
            ]
        })),
        "resources/read" => {
            let uri = params.get("uri").and_then(Value::as_str).unwrap_or("");
            read_resource(state, uri).await
        }
        "prompts/list" => Ok(json!({
            "prompts": [
                {
                    "name": "auto_edit_vlog",
                    "description": "Clean up a talking-head video by removing silences, normalizing loudness to -14 LUFS, applying subtle color grading, and adding dynamic zoom keyframes.",
                    "arguments": [{ "name": "clip_id", "description": "Target clip ID", "required": true }]
                },
                {
                    "name": "beat_synced_montage",
                    "description": "Detect beats in a music track and align video cuts with rhythmic transitions.",
                    "arguments": [{ "name": "music_media_id", "description": "Music asset ID", "required": true }]
                },
                {
                    "name": "cinematic_color_grade",
                    "description": "Inspect video frames visually and craft a theatrical color grade with matching titles.",
                    "arguments": [{ "name": "clip_id", "description": "Clip to grade", "required": true }]
                }
            ]
        })),
        "prompts/get" => {
            let pname = params.get("name").and_then(Value::as_str).unwrap_or("");
            let pargs = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            get_prompt(pname, &pargs)
        }
        _ => Err((-32601, format!("Method not found: {method}"))),
    };

    let resp_id = id.unwrap_or(Value::Null);
    Some(match result {
        Ok(res) => json!({
            "jsonrpc": "2.0",
            "id": resp_id,
            "result": res
        }),
        Err((code, message)) => json!({
            "jsonrpc": "2.0",
            "id": resp_id,
            "error": { "code": code, "message": message }
        }),
    })
}

async fn read_resource(state: &Arc<AppState>, uri: &str) -> Result<Value, (i32, String)> {
    let text = match uri {
        "kinoform://project" => {
            let snap = state.snapshot().await;
            serde_json::to_string_pretty(&snap).map_err(|e| (-32603, e.to_string()))?
        }
        "kinoform://media" => {
            let sess = state.session.read().await;
            serde_json::to_string_pretty(&sess.project.media)
                .map_err(|e| (-32603, e.to_string()))?
        }
        "kinoform://luts" => serde_json::to_string_pretty(&json!({
            "lut_presets": [
                "kodak_2383", "fuji_eterna", "nocturne_teal_orange", "bleach_bypass",
                "warm_16mm", "monochrome_trix", "pastel_kyoto", "cyber_dusk"
            ],
            "effects": [
                "blur", "motion_blur", "chromatic_aberration", "glitch", "vhs",
                "film_gate", "halation", "zoom_pulse", "camera_shake", "pixelate", "mirror", "glow"
            ],
            "transitions": [
                "fade", "dissolve", "dip_black", "dip_white", "wipe_left", "wipe_right",
                "wipe_up", "wipe_down", "slide_left", "slide_right", "zoom_in", "circle_open", "glitch_cut"
            ]
        }))
        .map_err(|e| (-32603, e.to_string()))?,
        _ => return Err((-32602, format!("Unknown resource URI: {uri}"))),
    };
    Ok(json!({
        "contents": [{
            "uri": uri,
            "mimeType": "application/json",
            "text": text
        }]
    }))
}

fn get_prompt(name: &str, args: &Value) -> Result<Value, (i32, String)> {
    let prompt_text = match name {
        "auto_edit_vlog" => {
            let cid = args
                .get("clip_id")
                .and_then(Value::as_str)
                .unwrap_or("<clip_id>");
            format!(
                "Edit talking-head clip `{cid}` in Kinoform: 1) Call `auto_cut_silences` with noise_db=-35, min_duration=0.45, ripple=true. 2) Call `set_audio_settings` with normalize_lufs=true and denoise=0.25. 3) Call `set_clip_color` with lut_preset='kodak_2383' and gentle contrast. 4) Add subtle alternating 1.0 -> 1.07 scale keyframes on jump-cut segments for pacing."
            )
        }
        "beat_synced_montage" => {
            let mid = args
                .get("music_media_id")
                .and_then(Value::as_str)
                .unwrap_or("<music_media_id>");
            format!(
                "Create a beat-synced montage using music asset `{mid}`: 1) Call `detect_beats` with add_markers=true. 2) Inspect `get_project_state` to read all markers and video media. 3) Trim and sequence video clips so cuts land directly on beat markers, adding `zoom_in` or `dissolve` transitions on major drops."
            )
        }
        "cinematic_color_grade" => {
            let cid = args
                .get("clip_id")
                .and_then(Value::as_str)
                .unwrap_or("<clip_id>");
            format!(
                "Visually grade clip `{cid}`: 1) Call `get_project_state` to find its media_id. 2) Call `extract_frame_preview` at 25% and 75% timestamps to inspect lighting and skin tones. 3) Apply a tailored film grade with `set_clip_color`, then add a matching serif title with `add_text_clip`."
            )
        }
        _ => return Err((-32602, format!("Unknown prompt: {name}"))),
    };
    Ok(json!({
        "description": format!("Kinoform editing workflow: {name}"),
        "messages": [{
            "role": "user",
            "content": { "type": "text", "text": prompt_text }
        }]
    }))
}
