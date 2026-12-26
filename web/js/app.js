// Kinoform Main Studio Orchestrator
import { ICONS, hydrateIcons } from './icons.js';
import { api, subscribeEvents, toast, formatTimecode } from './api.js';
import { PreviewEngine } from './engine.js';
import { TimelineController } from './timeline.js';
import { InspectorController } from './inspector.js';
import { PanelsController } from './panels.js';

let snapshot = null;
let selectedClipId = null;

const previewCanvas = document.getElementById('preview-canvas');
const guidesCanvas = document.getElementById('guides-canvas');
const scopeCanvas = document.getElementById('scope-canvas');
const vuCanvas = document.getElementById('vu-canvas');

const engine = new PreviewEngine(previewCanvas, guidesCanvas, scopeCanvas, vuCanvas);

const timeline = new TimelineController({
  onSelectClip: (id) => selectClip(id),
  onSeek: (t) => engine.setPlayhead(t, true),
  onMoveClip: async (id, start, trackId) => {
    try {
      const res = await api.moveClip(id, start, trackId);
      applyState(res.state);
    } catch (e) { toast(e.message, 'error'); }
  },
  onTrimClip: async (clip, start, duration, source_in) => {
    try {
      const updated = { ...clip, start, duration, source_in, source_out: source_in + duration * (clip.speed || 1) };
      applyState(await api.updateClip(clip.id, updated));
    } catch (e) { toast(e.message, 'error'); }
  },
  onSplitClip: async (id, atTime) => {
    try {
      const res = await api.splitClip(id, atTime);
      applyState(res.state);
      toast(`Split clip at ${atTime.toFixed(2)}s`);
    } catch (e) { toast(e.message, 'error'); }
  },
  onTrackUpdate: async (id, patch) => {
    try { applyState(await api.updateTrack(id, patch)); } catch (e) { toast(e.message, 'error'); }
  },
  onRemoveTrack: async (id) => {
    try { applyState(await api.removeTrack(id)); } catch (e) { toast(e.message, 'error'); }
  },
  onDeleteMarker: async (id) => {
    try { applyState(await api.deleteMarker(id)); } catch (e) { toast(e.message, 'error'); }
  },
});

const inspector = new InspectorController({
  onUpdateClip: async (clip) => {
    try {
      applyState(await api.updateClip(clip.id, clip));
    } catch (e) { toast(e.message, 'error'); }
  },
  onAddKeyframe: async (clipId, payload) => {
    try {
      const res = await api.addKeyframe(clipId, payload);
      applyState(res.state);
      toast(`Added ${payload.property} keyframe @ ${payload.time.toFixed(2)}s`);
    } catch (e) { toast(e.message, 'error'); }
  },
  onDeleteKeyframe: async (clipId, kfId) => {
    try { applyState(await api.deleteKeyframe(clipId, kfId)); } catch (e) { toast(e.message, 'error'); }
  },
  onBrowseLut: async (clip) => {
    try {
      const { path } = await api.dialogOpenLut();
      if (path) {
        const updated = { ...clip, color: { ...clip.color, lut_path: path } };
        applyState(await api.updateClip(clip.id, updated));
        toast(`Loaded 3D LUT: ${path.split('/').pop()}`);
      }
    } catch (e) { toast(e.message, 'error'); }
  },
  onAutoSilence: async (clipId) => {
    try {
      toast('Analyzing audio silences...');
      applyState(await api.autoCutSilences(clipId));
      toast('Silences removed cleanly');
    } catch (e) { toast(e.message, 'error'); }
  },
  onDetachAudio: async (clipId) => {
    try {
      const res = await api.detachAudio(clipId);
      applyState(res.state);
      selectClip(res.clip.id);
      toast('Detached audio onto separate track');
    } catch (e) { toast(e.message, 'error'); }
  },
  onDetectBeats: async (mediaId) => {
    try {
      toast('Detecting musical beats...');
      const res = await api.detectBeats(mediaId);
      applyState(res.state);
      toast(`Added ${res.beats.length} beat markers`);
    } catch (e) { toast(e.message, 'error'); }
  },
});

const panels = new PanelsController({
  onBrowseMedia: async () => {
    try {
      const { paths } = await api.dialogOpenMedia();
      if (paths && paths.length > 0) {
        await importMediaPaths(paths, true);
      }
    } catch (e) { toast(e.message, 'error'); }
  },
  onImportPaths: (paths, addTl) => importMediaPaths(paths, addTl),
  onAddMediaToTimeline: async (mediaId) => {
    try {
      const res = await api.addClip(mediaId, null, engine.playhead);
      applyState(res.state);
      selectClip(res.clip.id);
    } catch (e) { toast(e.message, 'error'); }
  },
  onDetectBeats: async (mediaId) => {
    try {
      toast('Detecting beats...');
      const res = await api.detectBeats(mediaId);
      applyState(res.state);
      toast(`Placed ${res.beats.length} beat markers`);
    } catch (e) { toast(e.message, 'error'); }
  },
  onAddTitle: async (tpl) => {
    try {
      const res = await api.addTextClip(tpl.text, engine.playhead, 3.5, null, tpl.y || 0);
      applyState(res.state);
      selectClip(res.clip.id);
      inspector.setTab('text');
    } catch (e) { toast(e.message, 'error'); }
  },
  onImportSrt: async (srtText) => {
    try {
      const res = await api.importSrt(srtText);
      applyState(res.state);
      toast(`Imported ${res.count} subtitle cues`);
    } catch (e) { toast(e.message, 'error'); }
  },
  onApplyLut: async (lutId, lutName) => {
    const clip = findSelectedClip();
    try {
      if (clip) {
        await api.mcpRpc({
          jsonrpc: '2.0', id: Date.now(), method: 'tools/call',
          params: { name: 'set_clip_color', arguments: { clip_id: clip.id, lut_preset: lutId } },
        });
        applyState(await api.getState());
        toast(`Applied ${lutName} look`);
      } else {
        const res = await api.addAdjustmentClip({
          name: `Grade · ${lutName}`, lut_preset: lutId, start: engine.playhead, duration: 5.0,
        });
        applyState(res.state);
        selectClip(res.clip.id);
        toast(`Added ${lutName} adjustment layer`);
      }
    } catch (e) { toast(e.message, 'error'); }
  },
  onApplyEffect: async (kind, name) => {
    const clip = findSelectedClip();
    try {
      if (clip) {
        const updated = structuredClone(clip);
        updated.effects.push({ id: crypto.randomUUID(), kind, intensity: 0.55, enabled: true });
        applyState(await api.updateClip(clip.id, updated));
        inspector.setTab('fx');
        toast(`Attached ${name} effect`);
      } else {
        const res = await api.addAdjustmentClip({
          name: `FX · ${name}`, effect_kind: kind, start: engine.playhead, duration: 4.0,
        });
        applyState(res.state);
        selectClip(res.clip.id);
      }
    } catch (e) { toast(e.message, 'error'); }
  },
  onApplyTransition: async (kind, bothEdges) => {
    const clip = findSelectedClip();
    if (!clip) return toast('Select a clip on the timeline first', 'error');
    const updated = structuredClone(clip);
    updated.transition_in = { kind, duration: 0.5 };
    if (bothEdges) updated.transition_out = { kind, duration: 0.5 };
    try {
      applyState(await api.updateClip(clip.id, updated));
      toast(`Applied ${kind.replace('_', ' ')} transition`);
    } catch (e) { toast(e.message, 'error'); }
  },
  onAddSticker: async (s) => {
    try {
      const res = await api.addStickerClip(
        { kind: s.kind, primary_color: '#e08a3c', secondary_color: '#f2ece3', label: s.label, stroke_width: 3 },
        engine.playhead,
        4.0
      );
      applyState(res.state);
      selectClip(res.clip.id);
      inspector.setTab('text');
    } catch (e) { toast(e.message, 'error'); }
  },
});

async function importMediaPaths(paths, addToTimeline) {
  try {
    toast(`Importing ${paths.length} file(s)...`);
    const res = await api.importMedia(paths, addToTimeline);
    if (res.errors && res.errors.length > 0) {
      toast(res.errors[0], 'error');
    }
    if (res.state) applyState(res.state);
    if (res.imported && res.imported.length > 0) {
      toast(`Imported ${res.imported.length} media asset(s)`);
    }
  } catch (e) { toast(e.message, 'error'); }
}

function findSelectedClip() {
  if (!snapshot || !selectedClipId) return null;
  for (const t of snapshot.project.tracks) {
    const c = t.clips.find((x) => x.id === selectedClipId);
    if (c) return c;
  }
  return null;
}

function selectClip(id) {
  selectedClipId = id;
  timeline.render(snapshot?.project, selectedClipId);
  inspector.setClip(findSelectedClip(), engine.playhead);
}

function applyState(newSnap) {
  snapshot = newSnap;
  const p = snapshot.project;

  const nameInput = document.getElementById('project-name-input');
  if (document.activeElement !== nameInput) nameInput.value = p.name;
  document.getElementById('dirty-indicator').hidden = !snapshot.dirty;
  document.getElementById('btn-undo').disabled = !snapshot.can_undo;
  document.getElementById('btn-redo').disabled = !snapshot.can_redo;

  // Aspect highlight
  document.querySelectorAll('.seg-btn').forEach((btn) => {
    btn.classList.toggle('active', btn.dataset.aspect === p.canvas.aspect_label);
  });
  const fpsSel = document.getElementById('fps-select');
  fpsSel.value = String(Math.round(p.canvas.fps));

  document.getElementById('tc-total').textContent = formatTimecode(snapshot.duration, p.canvas.fps);

  engine.setProject(p);
  timeline.render(p, selectedClipId);
  panels.setProject(p);
  inspector.setClip(findSelectedClip(), engine.playhead);
}

// Engine playback callbacks
engine.onTimeUpdate = (t) => {
  const fps = snapshot?.project?.canvas?.fps || 30;
  document.getElementById('tc-current').textContent = formatTimecode(t, fps);
  timeline.updatePlayhead(t);
};

engine.onPlayStateChange = (playing) => {
  const btn = document.getElementById('btn-play');
  btn.innerHTML = playing ? ICONS.pause : ICONS.play;
  btn.setAttribute('aria-label', playing ? 'Pause' : 'Play');
};

// Topbar & Transport Controls Wiring
function bindUI() {
  hydrateIcons();

  // Project file controls
  document.getElementById('project-name-input').addEventListener('change', async (e) => {
    const name = e.target.value.trim() || 'Untitled Film';
    applyState(await api.renameProject(name));
  });

  document.getElementById('btn-new-project').onclick = async () => {
    selectedClipId = null;
    applyState(await api.newProject({ name: 'Untitled Film', width: 1920, height: 1080, fps: 30 }));
    engine.setPlayhead(0);
    toast('Created blank project');
  };

  document.getElementById('btn-open-project').onclick = async () => {
    const { path } = await api.dialogOpenProject();
    if (path) {
      try {
        applyState(await api.openProject(path));
        toast('Project loaded');
      } catch (e) { toast(e.message, 'error'); }
    }
  };

  const saveFlow = async () => {
    let dest = snapshot?.project?.project_path;
    if (!dest) {
      const res = await api.dialogSaveProject();
      dest = res.path;
    }
    if (!dest) return;
    try {
      applyState(await api.saveProject(dest));
      toast(`Saved ${dest.split('/').pop()}`);
    } catch (e) { toast(e.message, 'error'); }
  };
  document.getElementById('btn-save-project').onclick = saveFlow;

  document.getElementById('btn-undo').onclick = async () => applyState(await api.undo());
  document.getElementById('btn-redo').onclick = async () => applyState(await api.redo());

  // Aspect & FPS
  document.querySelectorAll('.seg-btn').forEach((btn) => {
    btn.onclick = async () => {
      const w = parseInt(btn.dataset.w, 10);
      const h = parseInt(btn.dataset.h, 10);
      const fps = snapshot?.project?.canvas?.fps || 30;
      applyState(await api.setCanvas({ width: w, height: h, fps }));
      toast(`Canvas ${btn.dataset.aspect} (${w}×${h})`);
    };
  });

  document.getElementById('fps-select').onchange = async (e) => {
    const fps = parseFloat(e.target.value);
    const c = snapshot.project.canvas;
    applyState(await api.setCanvas({ width: c.width, height: c.height, fps }));
  };

  // Theme switch (Atelier Dark / Paper Light)
  const themeBtn = document.getElementById('btn-theme-toggle');
  themeBtn.onclick = () => {
    const html = document.documentElement;
    const next = html.getAttribute('data-theme') === 'atelier' ? 'paper' : 'atelier';
    html.setAttribute('data-theme', next);
    themeBtn.innerHTML = next === 'atelier' ? ICONS.sun : ICONS.moon;
    toast(next === 'paper' ? 'Daylight Paper theme' : 'Darkroom Atelier theme');
  };

  // Empty stage shortcuts
  document.getElementById('btn-empty-import').onclick = () => panels.opts.onBrowseMedia();
  document.getElementById('btn-empty-title').onclick = () => {
    panels.openPanel('titles');
    panels.opts.onAddTitle({
      y: 0,
      text: {
        content: 'KINOFORM\nAtelier Cut',
        font_family: 'Liberation Serif',
        font_size: 76,
        font_weight: 600,
        color: '#f2ece3',
        animation_in: 'blur_reveal',
        animation_out: 'fade',
      },
    });
  };

  // MCP shortcut pill
  document.getElementById('btn-mcp-status').onclick = () => {
    panels.openPanel('mcp');
    panels.refreshMcp();
  };

  // Playback transport
  document.getElementById('btn-play').onclick = () => engine.togglePlay();
  document.getElementById('btn-jump-start').onclick = () => engine.setPlayhead(0);
  document.getElementById('btn-jump-end').onclick = () => engine.setPlayhead(engine.projectDuration());
  document.getElementById('btn-prev-frame').onclick = () => {
    const fps = snapshot?.project?.canvas?.fps || 30;
    engine.setPlayhead(engine.playhead - 1 / fps);
  };
  document.getElementById('btn-next-frame').onclick = () => {
    const fps = snapshot?.project?.canvas?.fps || 30;
    engine.setPlayhead(engine.playhead + 1 / fps);
  };
  document.getElementById('btn-loop').onclick = (e) => {
    engine.loop = !engine.loop;
    e.currentTarget.setAttribute('aria-pressed', String(engine.loop));
  };
  document.getElementById('btn-guides').onclick = (e) => {
    engine.showGuides = !engine.showGuides;
    guidesCanvas.hidden = !engine.showGuides;
    e.currentTarget.setAttribute('aria-pressed', String(engine.showGuides));
    engine.drawGuides();
  };
  document.getElementById('btn-scopes').onclick = (e) => {
    engine.showScopes = !engine.showScopes;
    document.getElementById('scopes-drawer').hidden = !engine.showScopes;
    e.currentTarget.setAttribute('aria-pressed', String(engine.showScopes));
    if (engine.showScopes) engine.drawScopes();
  };
  document.getElementById('playback-rate').onchange = (e) => {
    engine.playbackRate = parseFloat(e.target.value) || 1;
  };

  // Timeline toolbar
  const setTool = (t) => {
    timeline.setTool(t);
    document.querySelectorAll('[data-tool]').forEach((b) => {
      const on = b.dataset.tool === t;
      b.classList.toggle('active', on);
      b.setAttribute('aria-pressed', String(on));
    });
  };
  document.getElementById('tool-select').onclick = () => setTool('select');
  document.getElementById('tool-razor').onclick = () => setTool('razor');

  document.getElementById('btn-split-playhead').onclick = () => splitAtPlayhead();
  document.getElementById('btn-duplicate-clip').onclick = async () => {
    if (!selectedClipId) return toast('Select a clip first', 'error');
    const res = await api.duplicateClip(selectedClipId);
    applyState(res.state);
    selectClip(res.clip.id);
  };
  document.getElementById('btn-detach-audio').onclick = () => {
    if (!selectedClipId) return toast('Select a video clip first', 'error');
    inspector.opts.onDetachAudio(selectedClipId);
  };
  document.getElementById('btn-freeze-frame').onclick = async () => {
    if (!selectedClipId) return toast('Select a video clip first', 'error');
    try {
      const res = await api.freezeFrame(selectedClipId, engine.playhead);
      applyState(res.state);
      selectClip(res.clip.id);
      toast('Inserted 2.5s freeze frame');
    } catch (e) { toast(e.message, 'error'); }
  };
  document.getElementById('btn-auto-silence').onclick = () => {
    if (!selectedClipId) return toast('Select a clip first', 'error');
    inspector.opts.onAutoSilence(selectedClipId);
  };
  document.getElementById('btn-delete-clip').onclick = (e) => deleteSelectedClip(e.shiftKey);
  document.getElementById('btn-add-marker').onclick = async () => {
    applyState(await api.addMarker(engine.playhead, `Mark @ ${engine.playhead.toFixed(1)}s`));
    toast('Marker added');
  };
  document.getElementById('btn-snap-toggle').onclick = (e) => {
    timeline.snapEnabled = !timeline.snapEnabled;
    e.currentTarget.setAttribute('aria-pressed', String(timeline.snapEnabled));
    e.currentTarget.classList.toggle('active', timeline.snapEnabled);
  };

  document.getElementById('btn-add-vtrack').onclick = async () =>
    applyState(await api.addTrack(`V${snapshot.project.tracks.length} · Overlay`, 'overlay'));
  document.getElementById('btn-add-ttrack').onclick = async () =>
    applyState(await api.addTrack(`T${snapshot.project.tracks.length} · Titles`, 'text'));
  document.getElementById('btn-add-atrack').onclick = async () =>
    applyState(await api.addTrack(`A${snapshot.project.tracks.length} · Audio`, 'audio'));

  document.getElementById('timeline-zoom').oninput = (e) => timeline.setZoom(parseFloat(e.target.value));
  document.getElementById('btn-zoom-in').onclick = () => timeline.setZoom(timeline.pxPerSec * 1.25);
  document.getElementById('btn-zoom-out').onclick = () => timeline.setZoom(timeline.pxPerSec * 0.8);
  document.getElementById('btn-zoom-fit').onclick = () => timeline.fitToView();

  // Horizontal timeline height resizer
  const resizer = document.getElementById('timeline-resizer');
  resizer.addEventListener('pointerdown', (e) => {
    const startY = e.clientY;
    const startH = document.getElementById('timeline-dock').getBoundingClientRect().height;
    const onMove = (ev) => {
      const nextH = Math.max(170, Math.min(window.innerHeight * 0.65, startH + (startY - ev.clientY)));
      document.documentElement.style.setProperty('--timeline-h', `${nextH}px`);
    };
    const onUp = () => {
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
    };
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
  });

  // Modals (Export & Shortcuts)
  const closeModal = (id) => { document.getElementById(id).hidden = true; };
  document.querySelectorAll('[data-close-modal]').forEach((b) => {
    b.onclick = () => closeModal(b.dataset.closeModal);
  });
  document.getElementById('btn-shortcuts').onclick = () => {
    document.getElementById('shortcuts-modal').hidden = false;
  };
  document.getElementById('btn-export-open').onclick = () => {
    document.getElementById('export-progress-box').hidden = true;
    document.getElementById('export-modal').hidden = false;
  };
  document.getElementById('exp-crf').oninput = (e) => {
    document.getElementById('exp-crf-val').textContent = e.target.value;
  };
  document.getElementById('btn-browse-export').onclick = async () => {
    const { path } = await api.dialogSaveExport();
    if (path) document.getElementById('exp-path').value = path;
  };
  document.getElementById('export-form').onsubmit = async (e) => {
    e.preventDefault();
    const resVal = document.getElementById('exp-res').value;
    let w = snapshot.project.canvas.width;
    let h = snapshot.project.canvas.height;
    if (resVal !== 'canvas') {
      const [rw, rh] = resVal.split('x').map(Number);
      w = rw; h = rh;
    }
    const payload = {
      output_path: document.getElementById('exp-path').value.trim(),
      format: document.getElementById('exp-format').value,
      codec: document.getElementById('exp-codec').value,
      width: w,
      height: h,
      fps: parseFloat(document.getElementById('exp-fps').value),
      crf: parseInt(document.getElementById('exp-crf').value, 10),
      audio_bitrate: '192k',
      hw_accel: document.getElementById('exp-hw').value,
    };
    document.getElementById('export-progress-box').hidden = false;
    document.getElementById('export-progress-fill').style.width = '2%';
    document.getElementById('export-status-text').textContent = 'Encoding via FFmpeg...';
    try {
      await api.startExport(payload);
    } catch (err) {
      toast(err.message, 'error');
    }
  };

  // NLE Global Keyboard Shortcuts
  window.addEventListener('keydown', async (e) => {
    if (['INPUT', 'TEXTAREA', 'SELECT'].includes(document.activeElement?.tagName)) return;
    if (e.key === 'Escape') {
      closeModal('export-modal');
      closeModal('shortcuts-modal');
      return;
    }
    if (e.code === 'Space') { e.preventDefault(); engine.togglePlay(); }
    else if (e.key === 'k' || e.key === 'K') engine.pause();
    else if (e.key === 'l' || e.key === 'L') { engine.playbackRate = Math.min(2, engine.playbackRate + 0.5); engine.play(); }
    else if (e.key === 'j' || e.key === 'J') engine.setPlayhead(engine.playhead - 1.0);
    else if (e.key === 'ArrowLeft') { e.preventDefault(); engine.setPlayhead(engine.playhead - 1 / (snapshot?.project?.canvas?.fps || 30)); }
    else if (e.key === 'ArrowRight') { e.preventDefault(); engine.setPlayhead(engine.playhead + 1 / (snapshot?.project?.canvas?.fps || 30)); }
    else if (e.key === 'Home') engine.setPlayhead(0);
    else if (e.key === 'End') engine.setPlayhead(engine.projectDuration());
    else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z') {
      e.preventDefault();
      applyState(e.shiftKey ? await api.redo() : await api.undo());
    } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's') {
      e.preventDefault();
      saveFlow();
    } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'd') {
      e.preventDefault();
      if (selectedClipId) {
        const res = await api.duplicateClip(selectedClipId);
        applyState(res.state);
      }
    } else if (e.key === 's' || e.key === 'S') splitAtPlayhead();
    else if (e.key === 'v' || e.key === 'V') setTool('select');
    else if (e.key === 'b' || e.key === 'B') setTool('razor');
    else if (e.key === 'm' || e.key === 'M') applyState(await api.addMarker(engine.playhead, `Mark @ ${engine.playhead.toFixed(1)}s`));
    else if (e.key === 'n' || e.key === 'N') document.getElementById('btn-snap-toggle').click();
    else if (e.key === 'Delete' || e.key === 'Backspace') deleteSelectedClip(e.shiftKey);
    else if (e.key === '=' || e.key === '+') timeline.setZoom(timeline.pxPerSec * 1.25);
    else if (e.key === '-') timeline.setZoom(timeline.pxPerSec * 0.8);
    else if (e.key === 'z' || e.key === 'Z') timeline.fitToView();
    else if (e.key === '?') document.getElementById('shortcuts-modal').hidden = false;
  });
}

async function splitAtPlayhead() {
  const clip = findSelectedClip();
  if (!clip) return toast('Select a clip intersecting the playhead to split', 'error');
  try {
    const res = await api.splitClip(clip.id, engine.playhead);
    applyState(res.state);
    selectClip(res.right.id);
    toast(`Split at ${engine.playhead.toFixed(2)}s`);
  } catch (e) { toast(e.message, 'error'); }
}

async function deleteSelectedClip(ripple = false) {
  if (!selectedClipId) return;
  const id = selectedClipId;
  selectedClipId = null;
  try {
    applyState(await api.deleteClip(id, ripple));
    toast(ripple ? 'Ripple deleted clip' : 'Deleted clip');
  } catch (e) { toast(e.message, 'error'); }
}

// Live SSE Subscription (keeps GUI 100% synced whenever MCP AI edits the timeline!)
function bindLiveEvents() {
  subscribeEvents(async (ev) => {
    if (ev.type === 'project_updated') {
      const fresh = await api.getState();
      applyState(fresh);
      if (ev.payload?.source === 'mcp') {
        toast(`MCP AI: ${ev.payload.summary}`, 'mcp');
        panels.refreshMcp();
      } else if (ev.payload?.source === 'drop') {
        toast(ev.payload.summary);
      }
    } else if (ev.type === 'mcp_action') {
      panels.refreshMcp();
    } else if (ev.type === 'export_progress') {
      const p = ev.payload;
      const box = document.getElementById('export-progress-box');
      if (box) box.hidden = false;
      const pct = Math.round((p.progress || 0) * 100);
      document.getElementById('export-progress-fill').style.width = `${pct}%`;
      document.getElementById('export-speed-text').textContent = `${pct}% (${p.speed || ''})`;
      if (p.status === 'completed') {
        document.getElementById('export-status-text').textContent = `Rendered cleanly → ${p.output_path}`;
        toast(`Export finished: ${p.output_path}`);
      } else if (p.status === 'failed') {
        document.getElementById('export-status-text').textContent = `Error: ${p.error || 'FFmpeg error'}`;
        toast(`Export failed: ${p.error || ''}`, 'error');
      }
    }
  });
}

async function boot() {
  bindUI();
  bindLiveEvents();
  const initial = await api.getState();
  applyState(initial);
  panels.refreshMcp();
}

boot();
