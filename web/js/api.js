// Kinoform HTTP REST + SSE Live Sync client

async function req(method, url, body) {
  const opts = { method, headers: {} };
  if (body !== undefined) {
    opts.headers['Content-Type'] = 'application/json';
    opts.body = JSON.stringify(body);
  }
  const res = await fetch(url, opts);
  const text = await res.text();
  let data = null;
  try { data = text ? JSON.parse(text) : null; } catch { data = text; }
  if (!res.ok) {
    const msg = (data && data.error) ? data.error : `Request failed (${res.status})`;
    throw new Error(msg);
  }
  return data;
}

export const api = {
  getState: () => req('GET', '/api/state'),
  newProject: (payload) => req('POST', '/api/project/new', payload),
  openProject: (path) => req('POST', '/api/project/open', { path }),
  saveProject: (path) => req('POST', '/api/project/save', { path }),
  setCanvas: (payload) => req('PUT', '/api/project/canvas', payload),
  renameProject: (name) => req('PUT', '/api/project/name', { name }),
  undo: () => req('POST', '/api/undo'),
  redo: () => req('POST', '/api/redo'),

  importMedia: (paths, add_to_timeline = false) =>
    req('POST', '/api/media/import', { paths, add_to_timeline }),
  deleteMedia: (id) => req('DELETE', `/api/media/${id}`),
  detectBeats: (id, sensitivity = 0.6) =>
    req('POST', `/api/media/${id}/beats`, { sensitivity, add_markers: true }),
  transcribeMedia: (id, language = '') =>
    req('POST', `/api/media/${id}/transcribe`, { language: language || null }),

  addTrack: (name, kind) => req('POST', '/api/tracks', { name, kind }),
  updateTrack: (id, patch) => req('PUT', `/api/tracks/${id}`, patch),
  removeTrack: (id) => req('DELETE', `/api/tracks/${id}`),

  addClip: (media_id, track_id = null, start = 0) =>
    req('POST', '/api/clips', { media_id, track_id, start }),
  addTextClip: (text, start, duration, track_id = null, y = 0) =>
    req('POST', '/api/clips/text', { text, start, duration, track_id, y }),
  addStickerClip: (sticker, start, duration, track_id = null) =>
    req('POST', '/api/clips/sticker', { sticker, start, duration, track_id }),
  addAdjustmentClip: (payload) => req('POST', '/api/clips/adjustment', payload),
  updateClip: (id, clip) => req('PUT', `/api/clips/${id}`, clip),
  deleteClip: (id, ripple = false) =>
    req('DELETE', `/api/clips/${id}?ripple=${ripple ? 'true' : 'false'}`),
  splitClip: (id, at_time) => req('POST', `/api/clips/${id}/split`, { at_time }),
  moveClip: (id, start, track_id = null) =>
    req('POST', `/api/clips/${id}/move`, { start, track_id }),
  duplicateClip: (id) => req('POST', `/api/clips/${id}/duplicate`),
  detachAudio: (id) => req('POST', `/api/clips/${id}/detach-audio`),
  freezeFrame: (id, at_time, duration = 2.5) =>
    req('POST', `/api/clips/${id}/freeze-frame`, { at_time, duration }),
  autoCutSilences: (id) =>
    req('POST', `/api/clips/${id}/auto-cut-silences`, { noise_db: -35, min_duration: 0.45, ripple: true }),
  addKeyframe: (id, payload) => req('POST', `/api/clips/${id}/keyframes`, payload),
  deleteKeyframe: (id, kfId) => req('DELETE', `/api/clips/${id}/keyframes/${kfId}`),

  addMarker: (time, label, color = '#e08a3c', kind = 'manual') =>
    req('POST', '/api/markers', { time, label, color, kind }),
  deleteMarker: (id) => req('DELETE', `/api/markers/${id}`),

  importSrt: (srt_text) => req('POST', '/api/subtitles/import', { srt_text }),
  exportSrt: async () => {
    const res = await fetch('/api/subtitles/export');
    return res.text();
  },

  startExport: (settings) => req('POST', '/api/export', settings),
  mcpInfo: () => req('GET', '/api/mcp/info'),
  mcpRpc: (rpcBody) => req('POST', '/mcp', rpcBody),

  dialogOpenMedia: () => req('POST', '/api/dialog/open-media'),
  dialogOpenProject: () => req('POST', '/api/dialog/open-project'),
  dialogSaveProject: () => req('POST', '/api/dialog/save-project'),
  dialogSaveExport: () => req('POST', '/api/dialog/save-export'),
  dialogOpenLut: () => req('POST', '/api/dialog/open-lut'),
};

export function subscribeEvents(onEvent) {
  const es = new EventSource('/api/events');
  es.onmessage = (ev) => {
    try {
      const parsed = JSON.parse(ev.data);
      onEvent(parsed);
    } catch { /* ignore heartbeat */ }
  };
  return es;
}

export function toast(message, kind = 'info') {
  const stack = document.getElementById('toast-stack');
  if (!stack) return;
  const el = document.createElement('div');
  el.className = `toast-item ${kind}`;
  el.textContent = message;
  stack.appendChild(el);
  setTimeout(() => {
    el.style.opacity = '0';
    el.style.transform = 'translateY(6px)';
    setTimeout(() => el.remove(), 220);
  }, 3400);
}

export function formatTimecode(secs, fps = 30) {
  const s = Math.max(0, secs || 0);
  const whole = Math.floor(s);
  const frames = Math.floor((s - whole) * fps);
  const h = Math.floor(whole / 3600);
  const m = Math.floor((whole % 3600) / 60);
  const sec = whole % 60;
  const pad = (n) => String(n).padStart(2, '0');
  return `${pad(h)}:${pad(m)}:${pad(sec)}:${pad(frames)}`;
}
