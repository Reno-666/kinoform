// Kinoform Left Studio Library Panels (Media, Titles & SRT, Film LUTs, FX, Transitions, Art, MCP AI Studio)
import { ICONS } from './icons.js';
import { api, toast } from './api.js';

const TITLE_TEMPLATES = [
  {
    name: 'Archival Serif', desc: 'Editorial opening title',
    y: 0,
    text: { content: 'CHAPTER I\nThe Quiet Light', font_family: 'Liberation Serif', font_size: 74, font_weight: 600, color: '#f2ece3', animation_in: 'blur_reveal', animation_out: 'fade' },
  },
  {
    name: 'Minimal Lower Third', desc: 'Documentary speaker tag',
    y: 0.32,
    text: { content: 'Hanoi · 06:15 AM', font_family: 'Adwaita Sans', font_size: 40, font_weight: 600, color: '#f2ece3', bg_color: 'rgba(13,12,11,0.78)', bg_padding: 14, bg_radius: 4, animation_in: 'slide_up', animation_out: 'fade' },
  },
  {
    name: 'Kinetic Impact', desc: 'Bold social hook caption',
    y: 0.04,
    text: { content: 'CUT TO THE BEAT', font_family: 'Adwaita Sans', font_size: 82, font_weight: 700, color: '#f0a458', stroke_color: '#0d0c0b', stroke_width: 4, animation_in: 'pop_spring', animation_out: 'fade' },
  },
  {
    name: 'Typewriter Note', desc: 'Monospace story subtitle',
    y: 0.28,
    text: { content: '35MM REEL — TAKE 04', font_family: 'Hack', font_size: 38, font_weight: 500, color: '#e8decb', bg_color: 'rgba(13,12,11,0.68)', bg_padding: 12, animation_in: 'typewriter', animation_out: 'fade' },
  },
];

const LUT_CARDS = [
  { id: 'kodak_2383', name: 'Kodak 2383', desc: 'Rich amber cinema print', grad: 'linear-gradient(135deg,#25221e,#b86c35,#f2d1a0)' },
  { id: 'fuji_eterna', name: 'Fuji Eterna', desc: 'Soft muted shadow rolloff', grad: 'linear-gradient(135deg,#22302d,#617a73,#cfd4c8)' },
  { id: 'nocturne_teal_orange', name: 'Nocturne', desc: 'Deep teal shadows & warm skin', grad: 'linear-gradient(135deg,#102c36,#2a6270,#e08a3c)' },
  { id: 'bleach_bypass', name: 'Bleach Bypass', desc: 'Silver retention high contrast', grad: 'linear-gradient(135deg,#18191a,#585e61,#cfd4d6)' },
  { id: 'warm_16mm', name: 'Warm 16mm', desc: 'Nostalgic grain & golden cast', grad: 'linear-gradient(135deg,#332215,#996535,#e8c68c)' },
  { id: 'monochrome_trix', name: 'Tri-X 400', desc: 'Classic high-grain B&W', grad: 'linear-gradient(135deg,#0d0d0d,#666666,#ebe8e2)' },
  { id: 'pastel_kyoto', name: 'Pastel Kyoto', desc: 'Airy low-contrast daylight', grad: 'linear-gradient(135deg,#8a919e,#d9c7ba,#f5ebe0)' },
  { id: 'cyber_dusk', name: 'Cyber Dusk', desc: 'Cool dusk highlights & punch', grad: 'linear-gradient(135deg,#171c36,#484a85,#c4747e)' },
];

const FX_CARDS = [
  { kind: 'blur', name: 'Gaussian Blur', desc: 'Soft optical defocus' },
  { kind: 'motion_blur', name: 'Motion Blur', desc: 'Temporal frame trail' },
  { kind: 'chromatic_aberration', name: 'RGB Fringe', desc: 'Anamorphic lens split' },
  { kind: 'glitch', name: 'Signal Glitch', desc: 'Digital slice distortion' },
  { kind: 'vhs', name: 'VHS Tape', desc: 'Analog scanlines & noise' },
  { kind: 'film_gate', name: '35mm Gate', desc: 'Organic vignette & grain' },
  { kind: 'halation', name: 'Halation', desc: 'Warm highlight bloom' },
  { kind: 'zoom_pulse', name: 'Beat Pulse', desc: 'Rhythmic scale pump' },
  { kind: 'camera_shake', name: 'Handheld', desc: 'Organic camera sway' },
  { kind: 'pixelate', name: 'Mosaic', desc: 'Stylized pixel grid' },
  { kind: 'mirror', name: 'Mirror Flip', desc: 'Horizontal reflection' },
  { kind: 'glow', name: 'Soft Glow', desc: 'Dreamy highlight lift' },
];

const TRANSITION_CARDS = [
  { kind: 'fade', name: 'Fade' },
  { kind: 'dissolve', name: 'Cross Dissolve' },
  { kind: 'dip_black', name: 'Dip to Black' },
  { kind: 'dip_white', name: 'Dip to White' },
  { kind: 'wipe_left', name: 'Wipe Left' },
  { kind: 'wipe_right', name: 'Wipe Right' },
  { kind: 'slide_left', name: 'Slide Left' },
  { kind: 'slide_right', name: 'Slide Right' },
  { kind: 'zoom_in', name: 'Smooth Zoom' },
  { kind: 'circle_open', name: 'Iris Open' },
  { kind: 'glitch_cut', name: 'Glitch Cut' },
];

const STICKER_CARDS = [
  { kind: 'frame35mm', name: '35mm Film Frame', desc: 'Optical registration border', label: '' },
  { kind: 'rec_badge', name: 'REC Viewfinder', desc: 'Blinking cinema tally badge', label: 'REC 24P' },
  { kind: 'lower_third_bar', name: 'Editorial Bar', desc: 'Animated lower-third slate', label: 'Director Cut' },
  { kind: 'progress_bar', name: 'Progress Line', desc: 'Bottom watch-progress bar', label: '' },
  { kind: 'film_date_stamp', name: 'Date Stamp', desc: '35mm quartz amber date', label: "'26 12 26" },
  { kind: 'circle_focus', name: 'Focus Ring', desc: 'Highlight subject reticle', label: '' },
  { kind: 'arrow', name: 'Pointer Arrow', desc: 'Clean vector callout arrow', label: '' },
  { kind: 'callout', name: 'Callout Box', desc: 'Framed annotation plaque', label: 'Scene Note' },
];

export class PanelsController {
  constructor(opts) {
    this.opts = opts;
    this.activePanel = 'media';
    this.project = null;
    this.mcpData = null;

    this.titleEl = document.getElementById('drawer-title');
    this.actionsEl = document.getElementById('drawer-actions');
    this.bodyEl = document.getElementById('drawer-body');

    document.querySelectorAll('.rail-btn').forEach((btn) => {
      btn.addEventListener('click', () => this.openPanel(btn.dataset.panel));
    });
  }

  openPanel(panel) {
    this.activePanel = panel;
    document.querySelectorAll('.rail-btn').forEach((btn) => {
      btn.classList.toggle('active', btn.dataset.panel === panel);
    });
    this.render();
  }

  setProject(project) {
    this.project = project;
    if (this.activePanel === 'media') this.render();
  }

  async refreshMcp() {
    try {
      this.mcpData = await api.mcpInfo();
      const badge = document.getElementById('mcp-tool-badge');
      if (badge && this.mcpData) badge.textContent = String(this.mcpData.tool_count || 32);
      if (this.activePanel === 'mcp') this.renderMcp();
    } catch { /* ignore */ }
  }

  render() {
    this.actionsEl.innerHTML = '';
    this.bodyEl.innerHTML = '';
    switch (this.activePanel) {
      case 'media': this.renderMedia(); break;
      case 'titles': this.renderTitles(); break;
      case 'color': this.renderLooks(); break;
      case 'effects': this.renderEffects(); break;
      case 'transitions': this.renderTransitions(); break;
      case 'stickers': this.renderStickers(); break;
      case 'mcp': this.renderMcp(); break;
    }
  }

  renderMedia() {
    this.titleEl.textContent = 'Media Bin';
    const importBtn = document.createElement('button');
    importBtn.type = 'button';
    importBtn.className = 'btn-subtle';
    importBtn.innerHTML = `${ICONS.plus}<span>Import</span>`;
    importBtn.onclick = () => this.opts.onBrowseMedia();
    this.actionsEl.appendChild(importBtn);

    // Quick path input for fast Linux workflow & headless browser mode
    const pathRow = document.createElement('form');
    pathRow.className = 'path-import-row';
    pathRow.innerHTML = `
      <input type="text" placeholder="/path/to/video.mp4" aria-label="Import media by file path" />
      <button type="submit" class="btn-mini">Add</button>
    `;
    pathRow.onsubmit = (e) => {
      e.preventDefault();
      const input = pathRow.querySelector('input');
      const val = input.value.trim();
      if (!val) return;
      input.value = '';
      this.opts.onImportPaths([val], true);
    };
    this.bodyEl.appendChild(pathRow);

    const media = this.project?.media || [];
    if (media.length === 0) {
      const empty = document.createElement('div');
      empty.className = 'insp-empty';
      empty.innerHTML = `Drop video, audio, or image files into the window, click <strong>Import</strong>, or let an MCP AI agent import footage for you.`;
      this.bodyEl.appendChild(empty);
      return;
    }

    const grid = document.createElement('div');
    grid.className = 'media-grid';
    for (const m of media) {
      const card = document.createElement('div');
      card.className = 'media-card';
      const durStr = `${(m.duration || 0).toFixed(1)}s`;
      const resStr = m.width ? `${m.width}×${m.height}` : (m.codec || m.kind.toUpperCase());
      card.innerHTML = `
        <div class="media-thumb">
          ${m.thumbnail_url ? `<img src="${m.thumbnail_url}" alt="${escapeHtml(m.name)}" loading="lazy" />` : `<span style="color:var(--accent-emerald)">${ICONS.music}</span>`}
          <span class="media-badge">${durStr}</span>
        </div>
        <div class="media-meta">
          <div class="media-name" title="${escapeHtml(m.name)}">${escapeHtml(m.name)}</div>
          <div class="media-sub">${resStr}</div>
        </div>
        <div class="media-card-actions">
          <button type="button" class="btn-mini" data-act="add">+ Track</button>
          ${m.has_audio ? `<button type="button" class="btn-mini" data-act="beats" title="Detect musical beats">Beats</button>` : ''}
        </div>
      `;
      card.querySelector('[data-act="add"]').onclick = (e) => {
        e.stopPropagation();
        this.opts.onAddMediaToTimeline(m.id);
      };
      const bBtn = card.querySelector('[data-act="beats"]');
      if (bBtn) {
        bBtn.onclick = (e) => {
          e.stopPropagation();
          this.opts.onDetectBeats(m.id);
        };
      }
      card.ondblclick = () => this.opts.onAddMediaToTimeline(m.id);
      grid.appendChild(card);
    }
    this.bodyEl.appendChild(grid);
  }

  renderTitles() {
    this.titleEl.textContent = 'Titles & Captions';
    const grid = document.createElement('div');
    grid.className = 'preset-grid';
    for (const tpl of TITLE_TEMPLATES) {
      const card = document.createElement('button');
      card.type = 'button';
      card.className = 'preset-card';
      card.innerHTML = `<div class="preset-name">${tpl.name}</div><div class="preset-desc">${tpl.desc}</div>`;
      card.onclick = () => this.opts.onAddTitle(tpl);
      grid.appendChild(card);
    }
    this.bodyEl.appendChild(grid);

    // SRT Subtitles Studio
    const h = document.createElement('div');
    h.className = 'section-heading';
    h.textContent = 'SRT SUBTITLES STUDIO';
    this.bodyEl.appendChild(h);

    const srtBox = document.createElement('div');
    srtBox.className = 'insp-card';
    srtBox.innerHTML = `
      <textarea class="ctrl-textarea" id="srt-paste-input" placeholder="1\n00:00:00,500 --> 00:00:03,000\nWelcome to Kinoform Atelier" aria-label="SRT subtitle text"></textarea>
      <div style="display:flex;gap:6px">
        <button type="button" class="btn-subtle" id="btn-srt-import" style="flex:1">Import SRT</button>
        <button type="button" class="btn-ghost" id="btn-srt-export">Export SRT</button>
      </div>
    `;
    srtBox.querySelector('#btn-srt-import').onclick = async () => {
      const raw = srtBox.querySelector('#srt-paste-input').value.trim();
      if (!raw) return toast('Paste SRT content first', 'error');
      await this.opts.onImportSrt(raw);
    };
    srtBox.querySelector('#btn-srt-export').onclick = async () => {
      const srt = await api.exportSrt();
      if (!srt.trim()) return toast('No text clips to export as SRT');
      navigator.clipboard?.writeText(srt).catch(() => {});
      srtBox.querySelector('#srt-paste-input').value = srt;
      toast('Exported SRT to box & clipboard');
    };
    this.bodyEl.appendChild(srtBox);
  }

  renderLooks() {
    this.titleEl.textContent = 'Film LUTs & Looks';
    const note = document.createElement('div');
    note.style.fontSize = '11.5px';
    note.style.color = 'var(--ink-muted)';
    note.textContent = 'Click a film stock to grade the selected clip, or create a global Adjustment Layer.';
    this.bodyEl.appendChild(note);

    const grid = document.createElement('div');
    grid.className = 'preset-grid';
    for (const lut of LUT_CARDS) {
      const card = document.createElement('button');
      card.type = 'button';
      card.className = 'preset-card';
      card.innerHTML = `
        <div class="preset-swatch" style="background:${lut.grad}"></div>
        <div class="preset-name">${lut.name}</div>
        <div class="preset-desc">${lut.desc}</div>
      `;
      card.onclick = () => this.opts.onApplyLut(lut.id, lut.name);
      grid.appendChild(card);
    }
    this.bodyEl.appendChild(grid);
  }

  renderEffects() {
    this.titleEl.textContent = 'Visual Effects';
    const grid = document.createElement('div');
    grid.className = 'preset-grid';
    for (const fx of FX_CARDS) {
      const card = document.createElement('button');
      card.type = 'button';
      card.className = 'preset-card';
      card.innerHTML = `<div class="preset-name">${fx.name}</div><div class="preset-desc">${fx.desc}</div>`;
      card.onclick = () => this.opts.onApplyEffect(fx.kind, fx.name);
      grid.appendChild(card);
    }
    this.bodyEl.appendChild(grid);
  }

  renderTransitions() {
    this.titleEl.textContent = 'Transitions';
    const note = document.createElement('div');
    note.style.fontSize = '11.5px';
    note.style.color = 'var(--ink-muted)';
    note.textContent = 'Applies to the selected clip entry (or both edges when Shift is held).';
    this.bodyEl.appendChild(note);

    const grid = document.createElement('div');
    grid.className = 'preset-grid';
    for (const tr of TRANSITION_CARDS) {
      const card = document.createElement('button');
      card.type = 'button';
      card.className = 'preset-card';
      card.innerHTML = `<div class="preset-name">${tr.name}</div><div class="preset-desc">0.5s cinematic curve</div>`;
      card.onclick = (e) => this.opts.onApplyTransition(tr.kind, e.shiftKey);
      grid.appendChild(card);
    }
    this.bodyEl.appendChild(grid);
  }

  renderStickers() {
    this.titleEl.textContent = 'Vector Overlays';
    const grid = document.createElement('div');
    grid.className = 'preset-grid';
    for (const s of STICKER_CARDS) {
      const card = document.createElement('button');
      card.type = 'button';
      card.className = 'preset-card';
      card.innerHTML = `<div class="preset-name">${s.name}</div><div class="preset-desc">${s.desc}</div>`;
      card.onclick = () => this.opts.onAddSticker(s);
      grid.appendChild(card);
    }
    this.bodyEl.appendChild(grid);
  }

  renderMcp() {
    this.titleEl.textContent = 'MCP AI Studio';
    if (!this.mcpData) {
      this.refreshMcp();
      this.bodyEl.innerHTML = `<div class="insp-empty">Loading MCP server status...</div>`;
      return;
    }

    const d = this.mcpData;
    const status = document.createElement('div');
    status.className = 'mcp-status-card';
    status.innerHTML = `
      <div class="toggle-row">
        <strong style="color:var(--accent-emerald)">MCP Server Active</strong>
        <span class="mono-val">v${d.protocol_version} · ${d.tool_count} tools</span>
      </div>
      <div style="font-size:11.5px;color:var(--ink-secondary)">
        Connect Claude Desktop, Antigravity, Cursor, or Claude Code to edit this live timeline automatically.
      </div>
      <div class="section-heading">STDIO CONFIG (AUTO-BRIDGES LIVE GUI)</div>
      <div class="mcp-code-box">${escapeHtml(JSON.stringify(d.client_configs.claude_desktop, null, 2))}</div>
      <div style="display:flex;gap:6px">
        <button type="button" class="btn-subtle" data-copy="stdio" style="flex:1">Copy Stdio Config</button>
        <button type="button" class="btn-ghost" data-copy="http">Copy HTTP URL</button>
      </div>
    `;
    status.querySelector('[data-copy="stdio"]').onclick = () => {
      navigator.clipboard?.writeText(JSON.stringify(d.client_configs.claude_desktop, null, 2)).catch(() => {});
      toast('Copied MCP Stdio config JSON', 'mcp');
    };
    status.querySelector('[data-copy="http"]').onclick = () => {
      navigator.clipboard?.writeText(d.http_endpoint).catch(() => {});
      toast(`Copied ${d.http_endpoint}`, 'mcp');
    };
    this.bodyEl.appendChild(status);

    // Quick Live MCP Self-Test
    const testCard = document.createElement('div');
    testCard.className = 'insp-card';
    testCard.innerHTML = `
      <div class="insp-card-head"><span>QUICK AI DEMO ACTION</span></div>
      <div style="font-size:11px;color:var(--ink-muted)">Test the live JSON-RPC 2.0 MCP endpoint right inside Kinoform:</div>
      <button type="button" class="btn-subtle" id="btn-mcp-test-title">Run MCP: add_text_clip</button>
    `;
    testCard.querySelector('#btn-mcp-test-title').onclick = async () => {
      try {
        await api.mcpRpc({
          jsonrpc: '2.0',
          id: Date.now(),
          method: 'tools/call',
          params: {
            name: 'add_text_clip',
            arguments: {
              content: 'Directed via MCP',
              start: 0.4,
              duration: 3.2,
              animation_in: 'slide_up',
              color: '#f0a458',
            },
          },
        });
        toast('MCP tool executed live on timeline', 'mcp');
        this.refreshMcp();
      } catch (e) {
        toast(e.message, 'error');
      }
    };
    this.bodyEl.appendChild(testCard);

    // Live AI Activity Feed
    const h = document.createElement('div');
    h.className = 'section-heading';
    h.textContent = 'LIVE AI ACTIVITY LOG';
    this.bodyEl.appendChild(h);

    const logList = document.createElement('div');
    logList.className = 'mcp-log-list';
    const logs = d.recent_actions || [];
    if (logs.length === 0) {
      logList.innerHTML = `<div style="font-size:11.5px;color:var(--ink-muted)">Waiting for AI MCP tool calls...</div>`;
    } else {
      for (const item of logs.slice(0, 15)) {
        const el = document.createElement('div');
        el.className = `mcp-log-item ${item.ok ? '' : 'fail'}`;
        el.innerHTML = `
          <div class="mcp-log-head"><span>${escapeHtml(item.tool)}</span><span>${item.timestamp}</span></div>
          <div>${escapeHtml(item.summary)}</div>
        `;
        logList.appendChild(el);
      }
    }
    this.bodyEl.appendChild(logList);
  }
}

function escapeHtml(s) {
  return String(s || '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;');
}
