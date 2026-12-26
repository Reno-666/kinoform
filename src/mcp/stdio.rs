use crate::mcp::handle_rpc;
use crate::server::state::{ActiveServerInfo, AppState, active_server_file};
use anyhow::{Result, bail};
use serde_json::Value;
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;

/// Run MCP JSON-RPC 2.0 server over stdin/stdout.
/// If `bridge_port` is discovered (live GUI running) or explicitly passed, forwards requests live to the GUI!
pub async fn run_stdio(state: Arc<AppState>, connect_port: Option<u16>) -> Result<()> {
    let stdin = tokio::io::stdin();
    let mut reader = BufReader::new(stdin);
    let mut stdout = tokio::io::stdout();

    loop {
        let Some((payload, use_content_length)) = read_message(&mut reader).await? else {
            break;
        };
        let Ok(req) = serde_json::from_str::<Value>(&payload) else {
            continue;
        };

        // Try live GUI bridge first if requested or if a live Kinoform GUI is active
        let target_port = connect_port.or_else(discover_live_gui_port);
        let response = if let Some(port) = target_port {
            match forward_to_local_mcp(port, &req).await {
                Ok(resp) => resp,
                Err(_) => handle_rpc(&state, req).await,
            }
        } else {
            handle_rpc(&state, req).await
        };

        if let Some(resp) = response {
            let encoded = serde_json::to_string(&resp)?;
            if use_content_length {
                let header = format!("Content-Length: {}\r\n\r\n", encoded.len());
                stdout.write_all(header.as_bytes()).await?;
                stdout.write_all(encoded.as_bytes()).await?;
            } else {
                stdout.write_all(encoded.as_bytes()).await?;
                stdout.write_all(b"\n").await?;
            }
            stdout.flush().await?;
        }
    }
    Ok(())
}

/// Supports both NDJSON (standard MCP 2024-11-05 stdio) and LSP Content-Length framing.
async fn read_message<R: AsyncBufReadExt + Unpin>(
    reader: &mut R,
) -> Result<Option<(String, bool)>> {
    let mut line = String::new();
    loop {
        line.clear();
        let n = reader.read_line(&mut line).await?;
        if n == 0 {
            return Ok(None);
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with('{') {
            return Ok(Some((trimmed.to_string(), false)));
        }
        if let Some(len_str) = trimmed
            .strip_prefix("Content-Length:")
            .or_else(|| trimmed.strip_prefix("content-length:"))
        {
            let content_len: usize = len_str.trim().parse().unwrap_or(0);
            // Consume remaining headers until blank line
            loop {
                line.clear();
                let hn = reader.read_line(&mut line).await?;
                if hn == 0 || line.trim().is_empty() {
                    break;
                }
            }
            let mut buf = vec![0_u8; content_len];
            reader.read_exact(&mut buf).await?;
            return Ok(Some((String::from_utf8_lossy(&buf).into_owned(), true)));
        }
    }
}

fn discover_live_gui_port() -> Option<u16> {
    let raw = std::fs::read_to_string(active_server_file()).ok()?;
    let info: ActiveServerInfo = serde_json::from_str(&raw).ok()?;
    // Verify the PID is still alive on Linux via /proc
    if std::path::Path::new(&format!("/proc/{}", info.pid)).exists() {
        Some(info.port)
    } else {
        None
    }
}

/// Minimal zero-dependency HTTP/1.1 POST to local 127.0.0.1:<port>/mcp.
async fn forward_to_local_mcp(port: u16, req: &Value) -> Result<Option<Value>> {
    let body = serde_json::to_vec(req)?;
    let mut stream = TcpStream::connect(("127.0.0.1", port)).await?;
    let http_req = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(http_req.as_bytes()).await?;
    stream.write_all(&body).await?;
    stream.flush().await?;

    let mut resp_bytes = Vec::new();
    stream.read_to_end(&mut resp_bytes).await?;
    let resp_str = String::from_utf8_lossy(&resp_bytes);
    let Some((_, body_str)) = resp_str.split_once("\r\n\r\n") else {
        bail!("Invalid HTTP response from Kinoform GUI");
    };
    let trimmed = body_str.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    Ok(Some(serde_json::from_str(trimmed)?))
}
