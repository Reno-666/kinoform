// Kinoform Multi-Track Interactive Timeline (Magnetic Snap, Razor, Trim, Waveforms, Keyframes)
import { ICONS } from './icons.js';
import { formatTimecode } from './api.js';

export class TimelineController {
  constructor(opts) {
    this.opts = opts; // { onSelectClip, onSeek, onMoveClip, onTrimClip, onSplitClip, onTrackUpdate, onRemoveTrack, onDeleteMarker }
    this.pxPerSec = 80;
    this.snapEnabled = true;
    this.tool = 'select'; // select | razor
    this.project = null;
    this.selectedClipId = null;
    this.playhead = 0;

    this.headersList = document.getElementById('track-headers-list');
    this.scrollEl = document.getElementById('timeline-scroll');
    this.innerEl = document.getElementById('timeline-canvas-inner');
    this.rulerBar = document.getElementById('ruler-bar');
    this.rulerCanvas = document.getElementById('ruler-canvas');
    this.markersLayer = document.getElementById('markers-layer');
    this.lanesEl = document.getElementById('tracks-lanes');
    this.playheadEl = document.getElementById('playhead-line');
    this.snapLineEl = document.getElementById('snap-guide-line');

    this.bindScrollAndRuler();
  }

  bindScrollAndRuler() {
    this.scrollEl.addEventListener('scroll', () => {
      this.headersList.scrollTop = this.scrollEl.scrollTop;
    });

    // Ctrl+Wheel zoom timeline smoothly
    this.scrollEl.addEventListener('wheel', (e) => {
      if (e.ctrlKey || e.metaKey) {
        e.preventDefault();
        const factor = e.deltaY < 0 ? 1.15 : 0.87;
        this.setZoom(this.pxPerSec * factor);
      }
    }, { passive: false });

    const scrubFromEvent = (e) => {
      const rect = this.rulerBar.getBoundingClientRect();
      const x = Math.max(0, e.clientX - rect.left);
      const t = x / this.pxPerSec;
      this.opts.onSeek(t);
    };

    let scrubbing = false;
    this.rulerBar.addEventListener('pointerdown', (e) => {
      if (e.target.classList.contains('marker-flag')) return;
      scrubbing = true;
      this.rulerBar.setPointerCapture(e.pointerId);
      scrubFromEvent(e);
    });
    this.rulerBar.addEventListener('pointermove', (e) => {
      if (scrubbing) scrubFromEvent(e);
    });
    this.rulerBar.addEventListener('pointerup', () => { scrubbing = false; });
  }

  setZoom(px) {
    this.pxPerSec = Math.max(20, Math.min(280, Math.round(px)));
    const slider = document.getElementById('timeline-zoom');
    if (slider) slider.value = String(this.pxPerSec);
    this.render();
  }

  fitToView() {
    if (!this.project) return;
    let dur = 10;
    for (const t of this.project.tracks) {
      for (const c of t.clips) dur = Math.max(dur, c.start + c.duration);
    }
    const avail = Math.max(300, this.scrollEl.clientWidth - 60);
    this.setZoom(avail / (dur * 1.15));
  }

  setTool(tool) {
    this.tool = tool;
    document.querySelectorAll('.tl-clip').forEach((el) => {
      el.classList.toggle('razor-mode', tool === 'razor');
    });
  }

  updatePlayhead(t) {
    this.playhead = Math.max(0, t);
    const x = this.playhead * this.pxPerSec;
    this.playheadEl.style.transform = `translate3d(${x.toFixed(1)}px, 0, 0)`;
  }

  render(project = this.project, selectedClipId = this.selectedClipId) {
    this.project = project;
    this.selectedClipId = selectedClipId;
    if (!project) return;

    let maxDur = 24;
    for (const t of project.tracks) {
      for (const c of t.clips) maxDur = Math.max(maxDur, c.start + c.duration + 10);
    }
    const totalW = Math.max(this.scrollEl.clientWidth, Math.ceil(maxDur * this.pxPerSec));
    this.innerEl.style.width = `${totalW}px`;

    this.drawRuler(totalW, maxDur);
    this.renderMarkers();
    this.renderHeaders();
    this.renderLanes(totalW);
    this.updatePlayhead(this.playhead);
  }

  drawRuler(width, maxDur) {
    const canvas = this.rulerCanvas;
    canvas.width = width;
    canvas.height = 30;
    const ctx = canvas.getContext('2d');
    ctx.clearRect(0, 0, width, 30);

    const step = this.pxPerSec >= 140 ? 1 : this.pxPerSec >= 65 ? 2 : this.pxPerSec >= 35 ? 5 : 10;
    const subDiv = step === 1 ? 4 : 5;
    const fps = this.project?.canvas?.fps || 30;

    ctx.strokeStyle = 'rgba(181, 171, 160, 0.28)';
    ctx.fillStyle = '#8a8075';
    ctx.font = '10px "Hack", "Adwaita Mono", monospace';

    for (let s = 0; s <= maxDur; s += step) {
      const x = Math.round(s * this.pxPerSec) + 0.5;
      ctx.beginPath();
      ctx.moveTo(x, 16);
      ctx.lineTo(x, 30);
      ctx.stroke();

      const label = formatTimecode(s, fps).slice(3, 8);
      ctx.fillText(label, x + 4, 12);

      for (let sub = 1; sub < subDiv; sub++) {
        const sx = Math.round((s + (step * sub) / subDiv) * this.pxPerSec) + 0.5;
        ctx.beginPath();
        ctx.moveTo(sx, 23);
        ctx.lineTo(sx, 30);
        ctx.stroke();
      }
    }
  }

  renderMarkers() {
    this.markersLayer.innerHTML = '';
    for (const m of (this.project.markers || [])) {
      const flag = document.createElement('div');
      flag.className = 'marker-flag';
      flag.style.left = `${m.time * this.pxPerSec}px`;
      flag.style.background = m.color || '#e08a3c';
      flag.title = `${m.label} (${m.time.toFixed(2)}s) — Right-click to remove`;
      flag.addEventListener('click', (e) => {
        e.stopPropagation();
        this.opts.onSeek(m.time);
      });
      flag.addEventListener('contextmenu', (e) => {
        e.preventDefault();
        this.opts.onDeleteMarker(m.id);
      });
      this.markersLayer.appendChild(flag);
    }
  }

  renderHeaders() {
    this.headersList.innerHTML = '';
    for (const track of this.project.tracks) {
      const row = document.createElement('div');
      row.className = 'track-header-row';
      row.style.height = `${track.height || 56}px`;
      row.innerHTML = `
        <span class="track-badge ${track.kind}"></span>
        <span class="track-name-col" title="${escapeHtml(track.name)}">${escapeHtml(track.name)}</span>
        <div class="track-btns">
          <button class="track-tiny-btn ${track.muted ? 'on' : ''}" data-act="mute" aria-label="Mute track" title="Mute">${track.muted ? ICONS.volumeOff : ICONS.volume}</button>
          <button class="track-tiny-btn ${track.solo ? 'on' : ''}" data-act="solo" aria-label="Solo track" title="Solo">S</button>
          ${track.kind !== 'audio' ? `<button class="track-tiny-btn ${!track.visible ? 'on' : ''}" data-act="vis" aria-label="Toggle track visibility" title="Visibility">${track.visible ? ICONS.eye : ICONS.eyeOff}</button>` : ''}
          <button class="track-tiny-btn ${track.locked ? 'on' : ''}" data-act="lock" aria-label="Lock track" title="Lock">${ICONS.lock}</button>
        </div>
      `;
      row.querySelector('[data-act="mute"]').onclick = () => this.opts.onTrackUpdate(track.id, { muted: !track.muted });
      row.querySelector('[data-act="solo"]').onclick = () => this.opts.onTrackUpdate(track.id, { solo: !track.solo });
      const visBtn = row.querySelector('[data-act="vis"]');
      if (visBtn) visBtn.onclick = () => this.opts.onTrackUpdate(track.id, { visible: !track.visible });
      row.querySelector('[data-act="lock"]').onclick = () => this.opts.onTrackUpdate(track.id, { locked: !track.locked });
      this.headersList.appendChild(row);
    }
  }

  renderLanes(totalW) {
    this.lanesEl.innerHTML = '';
    for (const track of this.project.tracks) {
      const lane = document.createElement('div');
      lane.className = `track-lane ${track.locked ? 'locked' : ''}`;
      lane.dataset.trackId = track.id;
      lane.style.height = `${track.height || 56}px`;
      lane.style.width = `${totalW}px`;

      for (const clip of track.clips) {
        const el = this.createClipElement(clip, track);
        lane.appendChild(el);
      }
      this.lanesEl.appendChild(lane);
    }
  }

  createClipElement(clip, track) {
    const el = document.createElement('div');
    const leftPx = clip.start * this.pxPerSec;
    const widthPx = Math.max(16, clip.duration * this.pxPerSec);
    el.className = `tl-clip kind-${clip.kind} ${clip.id === this.selectedClipId ? 'selected' : ''} ${clip.disabled ? 'disabled' : ''} ${this.tool === 'razor' ? 'razor-mode' : ''}`;
    el.style.left = `${leftPx}px`;
    el.style.width = `${widthPx}px`;
    el.dataset.clipId = clip.id;

    // Audio waveform peaks canvas
    const asset = clip.media_id ? this.project.media.find((m) => m.id === clip.media_id) : null;
    if (asset && asset.waveform && asset.waveform.length > 0 && (clip.kind === 'audio' || clip.kind === 'video')) {
      const wc = document.createElement('canvas');
      wc.className = 'clip-wave-canvas';
      wc.width = Math.min(800, Math.max(40, Math.round(widthPx)));
      wc.height = 48;
      drawWaveformCanvas(wc, asset.waveform, clip.kind === 'audio' ? '#9ce6cb' : '#c6dfee');
      el.appendChild(wc);
    }

    // Fade / transition triangles
    if (clip.transition_in) {
      const fi = document.createElement('div');
      fi.className = 'clip-fade-in';
      fi.style.width = `${Math.min(widthPx * 0.45, clip.transition_in.duration * this.pxPerSec)}px`;
      el.appendChild(fi);
    }
    if (clip.transition_out) {
      const fo = document.createElement('div');
      fo.className = 'clip-fade-out';
      fo.style.width = `${Math.min(widthPx * 0.45, clip.transition_out.duration * this.pxPerSec)}px`;
      el.appendChild(fo);
    }

    const pills = [];
    if (Math.abs((clip.speed || 1) - 1) > 0.02) pills.push(`${clip.speed.toFixed(1)}×`);
    if (clip.reversed) pills.push('REV');
    if (clip.chroma_key?.enabled) pills.push('KEY');
    if (clip.color?.lut_preset && clip.color.lut_preset !== 'none') pills.push('LUT');
    if ((clip.effects || []).length > 0) pills.push(`FX·${clip.effects.length}`);

    const top = document.createElement('div');
    top.className = 'clip-top-strip';
    top.innerHTML = `
      <span class="clip-title">${escapeHtml(clip.name)}</span>
      <span class="clip-pills">${pills.map((p) => `<span class="clip-pill">${p}</span>`).join('')}</span>
    `;
    el.appendChild(top);

    // Keyframe diamonds bar
    if (clip.keyframes && clip.keyframes.length > 0) {
      const kfRow = document.createElement('div');
      kfRow.className = 'clip-kf-row';
      for (const kf of clip.keyframes) {
        const d = document.createElement('div');
        d.className = 'clip-kf-diamond';
        d.style.left = `${Math.max(2, Math.min(widthPx - 2, kf.time * this.pxPerSec))}px`;
        d.title = `${kf.property} = ${kf.value.toFixed(2)} @ ${kf.time.toFixed(2)}s`;
        kfRow.appendChild(d);
      }
      el.appendChild(kfRow);
    }

    if (!track.locked) {
      const hLeft = document.createElement('div');
      hLeft.className = 'clip-trim-handle left';
      const hRight = document.createElement('div');
      hRight.className = 'clip-trim-handle right';
      el.appendChild(hLeft);
      el.appendChild(hRight);

      this.bindTrimHandle(hLeft, clip, 'left', el);
      this.bindTrimHandle(hRight, clip, 'right', el);
      this.bindClipDrag(el, clip, track);
    } else {
      el.addEventListener('click', () => this.opts.onSelectClip(clip.id));
    }

    return el;
  }

  collectSnapPoints(excludeClipId) {
    const pts = [0, this.playhead];
    for (const m of (this.project.markers || [])) pts.push(m.time);
    for (const t of this.project.tracks) {
      for (const c of t.clips) {
        if (c.id === excludeClipId) continue;
        pts.push(c.start, c.start + c.duration);
      }
    }
    return pts;
  }

  applySnap(rawTime, snapPoints) {
    if (!this.snapEnabled) {
      this.snapLineEl.hidden = true;
      return Math.max(0, rawTime);
    }
    const tolSecs = 9 / this.pxPerSec;
    let best = rawTime;
    let bestDist = tolSecs;
    let snapped = null;
    for (const p of snapPoints) {
      const d = Math.abs(rawTime - p);
      if (d < bestDist) {
        bestDist = d;
        best = p;
        snapped = p;
      }
    }
    if (snapped !== null) {
      this.snapLineEl.hidden = false;
      this.snapLineEl.style.left = `${snapped * this.pxPerSec}px`;
    } else {
      this.snapLineEl.hidden = true;
    }
    return Math.max(0, best);
  }

  bindClipDrag(el, clip, track) {
    el.addEventListener('pointerdown', (e) => {
      if (e.target.classList.contains('clip-trim-handle')) return;
      e.stopPropagation();

      if (this.tool === 'razor') {
        const rect = this.lanesEl.getBoundingClientRect();
        const atTime = (e.clientX - rect.left) / this.pxPerSec;
        this.opts.onSplitClip(clip.id, atTime);
        return;
      }

      this.opts.onSelectClip(clip.id);
      const startX = e.clientX;
      const origStart = clip.start;
      const snapPoints = this.collectSnapPoints(clip.id);
      let moved = false;
      let targetStart = origStart;
      let targetTrackId = track.id;

      const onMove = (ev) => {
        const dx = ev.clientX - startX;
        if (!moved && Math.abs(dx) < 4 && Math.abs(ev.clientY - e.clientY) < 4) return;
        moved = true;
        const candidate = origStart + dx / this.pxPerSec;
        targetStart = this.applySnap(candidate, snapPoints);
        el.style.left = `${targetStart * this.pxPerSec}px`;

        // Detect lane under cursor
        const lanes = Array.from(this.lanesEl.querySelectorAll('.track-lane'));
        for (const l of lanes) {
          const r = l.getBoundingClientRect();
          if (ev.clientY >= r.top && ev.clientY <= r.bottom && !l.classList.contains('locked')) {
            targetTrackId = l.dataset.trackId;
            break;
          }
        }
      };

      const onUp = () => {
        window.removeEventListener('pointermove', onMove);
        window.removeEventListener('pointerup', onUp);
        this.snapLineEl.hidden = true;
        if (moved) {
          this.opts.onMoveClip(clip.id, targetStart, targetTrackId);
        }
      };
      window.addEventListener('pointermove', onMove);
      window.addEventListener('pointerup', onUp);
    });
  }

  bindTrimHandle(handle, clip, side, clipEl) {
    handle.addEventListener('pointerdown', (e) => {
      e.stopPropagation();
      this.opts.onSelectClip(clip.id);
      const startX = e.clientX;
      const origStart = clip.start;
      const origDur = clip.duration;
      const origSrcIn = clip.source_in || 0;
      const snapPoints = this.collectSnapPoints(clip.id);
      let newStart = origStart;
      let newDur = origDur;
      let newSrcIn = origSrcIn;

      const onMove = (ev) => {
        const dt = (ev.clientX - startX) / this.pxPerSec;
        if (side === 'right') {
          const snappedEnd = this.applySnap(origStart + origDur + dt, snapPoints);
          newDur = Math.max(0.12, snappedEnd - origStart);
          clipEl.style.width = `${newDur * this.pxPerSec}px`;
        } else {
          const snappedStart = this.applySnap(origStart + dt, snapPoints);
          const maxStart = origStart + origDur - 0.12;
          newStart = Math.max(0, Math.min(maxStart, snappedStart));
          const delta = newStart - origStart;
          newDur = Math.max(0.12, origDur - delta);
          newSrcIn = Math.max(0, origSrcIn + delta * (clip.speed || 1));
          clipEl.style.left = `${newStart * this.pxPerSec}px`;
          clipEl.style.width = `${newDur * this.pxPerSec}px`;
        }
      };

      const onUp = () => {
        window.removeEventListener('pointermove', onMove);
        window.removeEventListener('pointerup', onUp);
        this.snapLineEl.hidden = true;
        if (Math.abs(newStart - origStart) > 0.005 || Math.abs(newDur - origDur) > 0.005) {
          this.opts.onTrimClip(clip, newStart, newDur, newSrcIn);
        }
      };
      window.addEventListener('pointermove', onMove);
      window.addEventListener('pointerup', onUp);
    });
  }
}

function drawWaveformCanvas(canvas, peaks, color) {
  const ctx = canvas.getContext('2d');
  const w = canvas.width;
  const h = canvas.height;
  ctx.clearRect(0, 0, w, h);
  ctx.fillStyle = color;
  const barW = Math.max(1.5, w / peaks.length);
  for (let i = 0; i < peaks.length; i++) {
    const bh = Math.max(2, peaks[i] * (h * 0.72));
    const x = (i / peaks.length) * w;
    ctx.fillRect(x, h - bh, Math.max(1, barW - 0.8), bh);
  }
}

function escapeHtml(s) {
  return String(s || '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}
