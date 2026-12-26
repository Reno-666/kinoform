use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use kinoform::media;
use kinoform::model::{ExportSettings, Project};
use kinoform::server::state::{
    AppState, clear_active_server_if_owner, default_cache_dir, write_active_server,
};
use std::path::PathBuf;
use tokio::net::TcpListener;

#[derive(Parser, Debug)]
#[command(
    name = "kinoform",
    version,
    about = "Kinoform — Lightweight open-source Linux video editor in Rust with native MCP AI support"
)]
struct Cli {
    /// Open an existing .kform project file on launch
    #[arg(value_name = "PROJECT")]
    project: Option<PathBuf>,

    /// Run as an MCP JSON-RPC 2.0 server over stdio (connects live to running GUI if detected)
    #[arg(long)]
    mcp: bool,

    /// Connect stdio MCP client to a specific running Kinoform local port
    #[arg(long)]
    connect: Option<u16>,

    /// Run in headless browser/server mode instead of opening the native desktop window
    #[arg(long)]
    web: bool,

    /// Local HTTP + Streamable MCP server port (0 picks an open port; default 17420)
    #[arg(long, default_value_t = 17420)]
    port: u16,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Render a .kform project file directly from the command line
    Export {
        /// Path to .kform project file
        project: PathBuf,
        /// Destination output file (e.g. out.mp4, out.webm, out.gif)
        #[arg(short, long)]
        output: PathBuf,
        #[arg(long, default_value = "libx264")]
        codec: String,
        #[arg(long, default_value_t = 18)]
        crf: u32,
        #[arg(long, default_value = "none")]
        hw_accel: String,
    },
}

fn load_initial_project(path: Option<&PathBuf>) -> Project {
    if let Some(p) = path
        && let Ok(raw) = std::fs::read_to_string(p)
            && let Ok(mut proj) = serde_json::from_str::<Project>(&raw) {
                proj.project_path = Some(p.to_string_lossy().into_owned());
                return proj;
            }
    Project::default()
}

fn main() -> Result<()> {
    let cli = Cli::parse();

    // Handle CLI export subcommand
    if let Some(Commands::Export {
        project,
        output,
        codec,
        crf,
        hw_accel,
    }) = cli.command
    {
        let rt = tokio::runtime::Runtime::new()?;
        return rt.block_on(async move {
            let raw = tokio::fs::read_to_string(&project)
                .await
                .with_context(|| format!("Cannot read project {}", project.display()))?;
            let proj: Project = serde_json::from_str(&raw)?;
            let ext = output
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("mp4")
                .to_ascii_lowercase();
            let mut settings =
                ExportSettings::default_for(&proj, output.to_string_lossy().into_owned());
            settings.format = ext;
            settings.codec = codec;
            settings.crf = crf;
            settings.hw_accel = hw_accel;
            eprintln!("Exporting '{}' -> {} ...", proj.name, settings.output_path);
            media::run_export(&proj, &settings, "cli", |p| {
                eprint!(
                    "\r  [{:>5.1}%] speed={}   ",
                    p.progress * 100.0,
                    p.speed
                );
            })
            .await?;
            eprintln!("\nExport completed: {}", settings.output_path);
            Ok(())
        });
    }

    let initial = load_initial_project(cli.project.as_ref());
    let state = AppState::new(initial, default_cache_dir());

    // Handle stdio MCP mode
    if cli.mcp {
        let rt = tokio::runtime::Runtime::new()?;
        return rt.block_on(kinoform::mcp::stdio::run_stdio(state, cli.connect));
    }

    // Start embedded local Axum HTTP + SSE + Streamable MCP server
    let rt = tokio::runtime::Runtime::new()?;
    let (actual_port, server_handle) = rt.block_on(async {
        let listener = match TcpListener::bind(("127.0.0.1", cli.port)).await {
            Ok(l) => l,
            Err(_) => TcpListener::bind(("127.0.0.1", 0)).await?,
        };
        let port = listener.local_addr()?.port();
        *state.server_port.write().await = port;
        write_active_server(port).await;

        let router = kinoform::server::build_router(state.clone());
        let handle = tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        Ok::<_, anyhow::Error>((port, handle))
    })?;

    let url = format!("http://127.0.0.1:{actual_port}");
    eprintln!("Kinoform studio server listening at {url}");
    eprintln!("Kinoform HTTP MCP endpoint ready  at {url}/mcp");

    #[cfg(feature = "desktop")]
    if !cli.web {
        let res = kinoform::desktop::run_desktop_window(url, state.clone(), rt.handle().clone());
        clear_active_server_if_owner();
        server_handle.abort();
        return res;
    }

    // Web / headless server mode
    eprintln!("Running in web server mode. Open {url} in your browser (Ctrl+C to stop).");
    rt.block_on(async move {
        let _ = tokio::signal::ctrl_c().await;
        clear_active_server_if_owner();
        server_handle.abort();
    });
    Ok(())
}
