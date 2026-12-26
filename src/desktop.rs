#[cfg(feature = "desktop")]
use crate::media;
#[cfg(feature = "desktop")]
use crate::model::Clip;
#[cfg(feature = "desktop")]
use crate::server::state::AppState;
#[cfg(feature = "desktop")]
use anyhow::Result;
#[cfg(feature = "desktop")]
use std::sync::Arc;

#[cfg(feature = "desktop")]
const ICON_PNG: &[u8] = include_bytes!("../assets/icons/hicolor/256x256/apps/kinoform.png");

#[cfg(feature = "desktop")]
fn load_window_icon() -> Option<tao::window::Icon> {
    let decoder = png::Decoder::new(std::io::Cursor::new(ICON_PNG));
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let bytes = &buf[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => bytes.to_vec(),
        png::ColorType::Rgb => {
            let mut out = Vec::with_capacity((info.width * info.height * 4) as usize);
            for c in bytes.as_chunks::<3>().0 {
                out.extend_from_slice(&[c[0], c[1], c[2], 255]);
            }
            out
        }
        _ => return None,
    };
    tao::window::Icon::from_rgba(rgba, info.width, info.height).ok()
}

#[cfg(feature = "desktop")]
pub fn run_desktop_window(
    url: String,
    state: Arc<AppState>,
    rt_handle: tokio::runtime::Handle,
) -> Result<()> {
    use tao::dpi::LogicalSize;
    use tao::event::{Event, WindowEvent};
    use tao::event_loop::{ControlFlow, EventLoop};
    use tao::window::WindowBuilder;
    #[cfg(target_os = "linux")]
    use tao::platform::unix::WindowExtUnix;
    use wry::{DragDropEvent, WebViewBuilder};
    #[cfg(target_os = "linux")]
    use wry::WebViewBuilderExtUnix;

    let event_loop = EventLoop::new();
    let mut wb = WindowBuilder::new()
        .with_title("Kinoform — Film Atelier")
        .with_inner_size(LogicalSize::new(1480.0, 920.0))
        .with_min_inner_size(LogicalSize::new(1024.0, 660.0));
    if let Some(icon) = load_window_icon() {
        wb = wb.with_window_icon(Some(icon));
    }
    let window = wb.build(&event_loop)?;

    let drop_state = state.clone();
    let drop_rt = rt_handle.clone();
    let builder = WebViewBuilder::new()
        .with_url(&url)
        .with_devtools(cfg!(debug_assertions))
        .with_drag_drop_handler(move |ev| {
            if let DragDropEvent::Drop { paths, .. } = ev {
                let st = drop_state.clone();
                drop_rt.spawn(async move {
                    let mut count = 0_usize;
                    for p in paths {
                        if let Ok(asset) = media::probe_media(&p, &st.cache_dir).await {
                            let mut sess = st.session.write().await;
                            sess.push_undo();
                            sess.project.media.push(asset.clone());
                            let start = sess.project.duration();
                            let clip = Clip::from_media(&asset, start);
                            let _ = sess.add_clip_to_track(None, clip);
                            count += 1;
                        }
                    }
                    if count > 0 {
                        st.notify_project_updated("drop", format!("Imported {count} dropped file(s)"));
                    }
                });
            }
            true
        });

    #[cfg(target_os = "linux")]
    let _webview = {
        let vbox = window
            .default_vbox()
            .ok_or_else(|| anyhow::anyhow!("GTK window missing default vbox"))?;
        builder.build_gtk(vbox)?
    };
    #[cfg(not(target_os = "linux"))]
    let _webview = builder.build(&window)?;

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        if let Event::WindowEvent {
            event: WindowEvent::CloseRequested,
            ..
        } = event
        {
            crate::server::state::clear_active_server_if_owner();
            *control_flow = ControlFlow::Exit;
        }
    });
}
