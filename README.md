<p align="center">
  <img src="assets/icons/kinoform.svg" alt="Kinoform Atelier Icon" width="112" height="112" />
</p>

<h1 align="center">Kinoform</h1>

<p align="center">
  <strong>Trình biên tập video phi tuyến tính siêu nhẹ viết bằng Rust cho Linux — tích hợp sẵn MCP Server để AI dựng phim trực tiếp.</strong><br/>
  <em>Lightweight, open-source non-linear video editor in Rust for Linux with native Model Context Protocol (MCP) AI editing.</em>
</p>

<p align="center">
  <img alt="Rust" src="https://img.shields.io/badge/Rust-Edition_2024-e08a3c?style=flat-square&logo=rust&logoColor=white" />
  <img alt="Linux Native" src="https://img.shields.io/badge/Linux-GTK3_%2B_WebKitGTK_4.1-2c4a5e?style=flat-square&logo=linux&logoColor=white" />
  <img alt="MCP Ready" src="https://img.shields.io/badge/MCP-JSON--RPC_2.0_(34_Tools)-3da884?style=flat-square" />
  <img alt="Binary Size" src="https://img.shields.io/badge/Release_Binary-~5.1_MB-181614?style=flat-square" />
  <img alt="License MIT" src="https://img.shields.io/badge/License-MIT-8f6237?style=flat-square" />
</p>

---

## Triết lý thiết kế (Film Atelier)

- **Nhẹ đến bất ngờ (~5.1 MB binary đơn nhất):** Toàn bộ lõi dự án, trình biên dịch FFmpeg, MCP Server, HTTP Range streaming và giao diện phòng dựng được đóng gói trong một tệp thực thi Rust duy nhất (không Electron, không Node.js runtime).
- **100% tính năng mở khóa & mã nguồn mở (MIT):** Không paywall, không watermark, không giới hạn độ phân giải hay định dạng xuất.
- **Thẩm mỹ phòng dựng phim thủ công (Darkroom Atelier & Daylight Paper):** Tông màu đen than ấm (`#0d0c0b`) kết hợp hổ phách vonfram (`#e08a3c`), viền mảnh hairline 1px, bộ icon SVG vẽ tay đồng nhất nét `1.65px` (không dùng emoji), timecode tabular monospace, đạt chuẩn tương phản WCAG AA/AAA ở cả 2 chế độ tối và sáng.
- **AI dựng phim trực tiếp qua MCP (Model Context Protocol):** Kết nối Claude Desktop, Antigravity, Cursor, hoặc Claude Code để AI xem khung hình, tự động cắt khoảng lặng, bắt nhịp beat nhạc, gắn phụ đề SRT, chỉnh màu film LUT, đặt keyframe chuyển động và render video — mọi thay đổi hiện ra **trực tiếp thời gian thực** trên timeline.

---

## Đầy đủ tính năng dựng phim hiện đại

| Nhóm tính năng | Chi tiết triển khai |
|---|---|
| **Multi-Track Timeline** | Không giới hạn track `Video`, `Overlay (PiP)`, `Text/Subtitles`, `Effect/Adjustment`, `Audio`. Hỗ trợ Select (`V`), Razor Split (`B`/`S`), Trim 2 đầu, Ripple Delete (`Shift+Del`), Magnetic Snap (`N`), Duplicate (`Ctrl+D`), Detach Audio, Freeze Frame, Lock/Mute/Solo/Hide Track, Markers (`M`), Undo/Redo 100 bước. |
| **Real-time Preview & Scopes** | Canvas2D compositor mượt mà kết hợp HTTP `206 Partial Content` streaming, Rule of Thirds & Title Safe Guides, **RGB Parade / Luma Histogram** và **Stereo Master VU Meter** trực tiếp. |
| **Transform, Mask & Keyframes** | Position, Scale, Rotation, Opacity, Flip H/V, Crop, 7 Blend Modes (`Normal`, `Screen`, `Multiply`, `Overlay`, `Soft Light`, `Lighten`, `Darken`), Masking (`Rectangle`, `Circle`, `Linear`, `Vignette`), hệ thống **Keyframe** với 5 đường easing (`Linear`, `Ease In`, `Ease Out`, `Ease In-Out`, `Cinematic`). |
| **Speed & Speed Curves** | Điều chỉnh tốc độ `0.1×`–`16×`, Reverse (tua ngược), Pitch Preserve, cùng 6 Speed Curve presets (`Linear`, `Montage`, `Hero Slow`, `Bullet`, `Jump`, `Flash In`). |
| **Color Grading & 3D LUTs** | 8 Film Stock LUTs có sẵn (*Kodak 2383*, *Fuji Eterna*, *Nocturne Teal & Amber*, *Bleach Bypass*, *Warm 16mm*, *Tri-X 400*, *Pastel Kyoto*, *Cyber Dusk*), tải tệp `.cube` 3D LUT ngoài (`lut3d`), chỉnh Exposure, Contrast, Saturation, Vibrance, Temperature, Tint, Highlights, Shadows, Gamma, Sharpen, Vignette, Film Grain. |
| **Chroma Key, FX & Transitions** | Xóa phông xanh / tùy chọn màu theo thời gian thực + export `chromakey`, 12 hiệu ứng hình ảnh (`Blur`, `Motion Blur`, `RGB Fringe`, `Glitch`, `VHS`, `35mm Gate`, `Halation`, `Beat Pulse`, `Handheld`, `Mosaic`, `Mirror`, `Glow`), 11 hiệu ứng chuyển cảnh (`Fade`, `Dissolve`, `Dip Black/White`, `Wipe`, `Slide`, `Smooth Zoom`, `Iris Open`, `Glitch Cut`). |
| **Typography, SRT & Vector Art** | 4 mẫu tiêu đề điện ảnh + hoạt ảnh vào/ra (`Fade`, `Slide Up/Down`, `Pop Spring`, `Typewriter`, `Blur Reveal`), **SRT Subtitles Studio** (nhập/xuất `.srt`, hỗ trợ gọi `whisper` cục bộ), và 8 bộ đồ họa vector sắc nét (`35mm Frame`, `REC Viewfinder`, `Editorial Bar`, `Progress Line`, `Date Stamp`, `Focus Ring`, `Pointer Arrow`, `Callout`). |
| **Audio Studio & Smart Cut** | Hiển thị sóng âm thực (waveform peaks), Volume, Pan, Fade In/Out, 3-Band EQ, Denoise (`afftdn`), chuẩn hóa âm lượng `-14 LUFS` (`loudnorm`), 5 Voice FX (`Studio Warm`, `Radio`, `Echo`, `Deep`, `High`), **Auto-Cut Silences** (`silencedetect`), và **Detect Musical Beats** tự động gắn Beat Markers. |
| **FFmpeg Export Pipeline** | Xuất `MP4` (H.264 / H.265 / AV1), `MOV` (ProRes 422 HQ), `WebM` (VP9 + Opus), `GIF` (2-pass palette), `MP3` / `WAV` / `FLAC` lên tới 4K 60fps, hỗ trợ tăng tốc phần cứng Linux `VAAPI` & `NVENC` và xuất không cần giao diện qua CLI (`kinoform export`). |

---

## Cài đặt & Sử dụng trên Linux

### Yêu cầu hệ thống
- `ffmpeg` và `ffprobe`
- Rust toolchain (`rustc` / `cargo`)
- Thư viện giao diện Linux (cho bản cửa sổ desktop native):
  - **Arch / CachyOS / Manjaro:** `sudo pacman -S gtk3 webkit2gtk-4.1 ffmpeg`
  - **Ubuntu / Debian:** `sudo apt install libgtk-3-dev libwebkit2gtk-4.1-dev libsoup-3.0-dev ffmpeg`
  - **Fedora:** `sudo dnf install gtk3-devel webkit2gtk4.1-devel libsoup3-devel ffmpeg`

### Cài đặt nhanh 1 lệnh (Binary + App Icon đa độ phân giải + Desktop Launcher)

```bash
git clone https://github.com/Reno-666/kinoform.git
cd kinoform
./install.sh
```

Sau khi cài xong, bạn có thể mở **Kinoform** trực tiếp từ menu ứng dụng Linux (với đầy đủ biểu tượng SVG & PNG `16×16` → `512×512`) hoặc từ terminal:

```bash
# Mở ứng dụng Desktop Native trên Linux
kinoform

# Mở sẵn một dự án .kform
kinoform my-film.kform

# Chạy chế độ Web Studio trên trình duyệt
kinoform --web --port 17420

# Chạy MCP Server qua stdio (tự động kết nối LIVE tới cửa sổ GUI đang mở!)
kinoform --mcp

# Render xuất video trực tiếp từ dòng lệnh (headless)
kinoform export my-film.kform -o final.mp4 --codec libx264 --crf 18
```

> **Build không cần GTK/WebKitGTK (cho server headless / CLI / Web + MCP):**
> `cargo build --release --no-default-features`

---

## Tích hợp MCP — Cho AI trực tiếp dựng video giúp bạn

Kinoform triển khai đầy đủ **Model Context Protocol (JSON-RPC 2.0)** với **34 Tools**, **3 Resources** (`kinoform://project`, `kinoform://media`, `kinoform://luts`), và **3 Workflow Prompts** (`auto_edit_vlog`, `beat_synced_montage`, `cinematic_color_grade`).

Điểm đặc biệt: **Live GUI Auto-Bridge** — khi bạn đang mở cửa sổ Kinoform trên màn hình và AI gọi lệnh qua `kinoform --mcp`, Kinoform tự động cầu nối vào phiên đang mở qua localhost để bạn **nhìn thấy AI cắt clip, chỉnh màu, thêm phụ đề và đặt keyframe trực tiếp ngay trước mắt** (và luôn có thể `Ctrl+Z` hoàn tác bất cứ bước nào của AI!).

### Cấu hình cho Claude Desktop / Cursor / Antigravity / Claude Code

**Cách 1: Stdio MCP (Khuyên dùng — tự đồng bộ Live GUI hoặc chạy độc lập headless)**
```json
{
  "mcpServers": {
    "kinoform": {
      "command": "kinoform",
      "args": ["--mcp"]
    }
  }
}
```

**Cách 2: Streamable HTTP MCP (Khi app Kinoform đang chạy)**
```json
{
  "mcpServers": {
    "kinoform": {
      "url": "http://127.0.0.1:17420/mcp"
    }
  }
}
```

### Danh sách 34 MCP Tools

- **Dự án & Khung hình:** `get_project_state`, `create_project`, `open_project`, `save_project`, `set_canvas`, `undo`, `redo`
- **Media & Thị giác AI:** `import_media`, `list_media`, `extract_frame_preview` *(trả ảnh PNG base64 chuẩn MCP image để AI nhìn trực tiếp khung hình!)*
- **Timeline & Cắt ghép:** `add_track`, `remove_track`, `add_clip`, `split_clip`, `trim_clip`, `move_clip`, `delete_clip`, `detach_audio`, `add_marker`
- **Hình ảnh, Màu sắc & Chuyển động:** `set_clip_transform`, `set_clip_speed`, `set_clip_color`, `set_clip_chroma_key`, `add_effect`, `set_transition`, `add_keyframe`
- **Chữ, Phụ đề & Đồ họa:** `add_text_clip`, `add_sticker_clip`, `import_subtitles_srt`
- **Âm thanh & Tự động hóa thông minh:** `set_audio_settings`, `detect_silences`, `auto_cut_silences`, `detect_beats`
- **Xuất phim:** `export_video`

---

## Phím tắt NLE chuẩn phòng dựng

| Phím tắt | Chức năng |
|---|---|
| `Space` | Phát / Tạm dừng |
| `J` / `K` / `L` | Tua lùi / Dừng / Tua nhanh |
| `←` / `→` | Dịch từng khung hình (1 frame) |
| `S` | Cắt đôi clip tại Playhead |
| `V` / `B` | Công cụ Chọn (Select) / Dao cắt (Razor) |
| `Del` / `Shift+Del` | Xóa clip / Ripple Delete (đóng khoảng trống) |
| `Ctrl+D` | Nhân bản clip |
| `M` | Gắn Marker tại Playhead |
| `N` | Bật/tắt hút từ tính (Magnetic Snap) |
| `Ctrl+Z` / `Ctrl+Shift+Z` | Hoàn tác / Làm lại |
| `+` / `-` / `Z` | Phóng to / Thu nhỏ / Khớp toàn bộ timeline |
| `?` | Mở bảng phím tắt |

---

## Kiểm thử

```bash
cargo clippy --all-targets -- -D warnings
cargo test -- --nocapture
```

Bộ kiểm thử tích hợp (`tests/integration_tests.rs`) kiểm chứng trực tiếp: thao tác timeline & Undo/Redo, nội suy keyframe, parse/export phụ đề SRT, tạo video thực bằng FFmpeg, `ffprobe` + trích xuất waveform + phát hiện khoảng lặng, trọn bộ giao thức MCP JSON-RPC 2.0 (gồm `extract_frame_preview`), và render xuất tệp `.mp4` thật.

## Giấy phép

Phát hành theo giấy phép [MIT](LICENSE).
