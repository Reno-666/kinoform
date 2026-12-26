// Kinoform Real-time Canvas2D Compositor, Audio Sync & Live Scopes Engine

const LUT_TINTS = {
  kodak_2383: { warm: 0.14, tint: 0.02, contrast: 1.15, sat: 1.12 },
  fuji_eterna: { warm: -0.05, tint: 0.07, contrast: 0.95, sat: 0.86 },
  nocturne_teal_orange: { warm: -0.1, tint: -0.02, contrast: 1.24, sat: 1.18 },
  bleach_bypass: { warm: 0, tint: 0, contrast: 1.38, sat: 0.42 },
  warm_16mm: { warm: 0.24, tint: 0.04, contrast: 1.08, sat: 0.96 },
  monochrome_trix: { warm: 0, tint: 0, contrast: 1.32, sat: 0.0 },
  pastel_kyoto: { warm: 0.08, tint: -0.05, contrast: 0.9, sat: 0.82 },
  cyber_dusk: { warm: -0.2, tint: -0.14, contrast: 1.26, sat: 1.3 },
};

export function applyEasing(t, easing) {
  const x = Math.max(0, Math.min(1, t));
  switch (easing) {
    case 'linear': return x;
    case 'ease_in': return x * x * x;
    case 'ease_out': return 1 - Math.pow(1 - x, 3);
    case 'ease_in_out': return x < 0.5 ? 4 * x * x * x : 1 - Math.pow(-2 * x + 2, 3) / 2;
    case 'cinematic':
    default: return 1 - Math.pow(1 - x, 4);
  }
}

export function evalKeyframe(clip, prop, localT, fallback) {
  const list = (clip.keyframes || [])
    .filter((k) => k.property === prop)
    .sort((a, b) => a.time - b.time);
  if (!list.length) return fallback;
  if (localT <= list[0].time) return list[0].value;
  if (localT >= list[list.length - 1].time) return list[list.length - 1].value;
  for (let i = 0; i < list.length - 1; i++) {
    const a = list[i];
    const b = list[i + 1];
    if (localT >= a.time && localT <= b.time) {
      const span = Math.max(1e-5, b.time - a.time);
      const p = applyEasing((localT - a.time) / span, b.easing);
      return a.value + (b.value - a.value) * p;
    }
  }
  return fallback;
}

export class PreviewEngine {
  constructor(canvas, guidesCanvas, scopeCanvas, vuCanvas) {
    this.canvas = canvas;
    this.ctx = canvas.getContext('2d', { willReadFrequently: true });
    this.guidesCanvas = guidesCanvas;
    this.gctx = guidesCanvas.getContext('2d');
    this.scopeCanvas = scopeCanvas;
    this.sctx = scopeCanvas ? scopeCanvas.getContext('2d') : null;
    this.vuCanvas = vuCanvas;
    this.vctx = vuCanvas ? vuCanvas.getContext('2d') : null;

    this.offscreen = document.createElement('canvas');
    this.octx = this.offscreen.getContext('2d', { willReadFrequently: true });

    this.mediaElements = new Map(); // clip_id -> HTMLVideoElement | HTMLAudioElement | HTMLImageElement
    this.project = null;
    this.playhead = 0;
    this.playing = false;
    this.loop = false;
    this.playbackRate = 1.0;
    this.showGuides = false;
    this.showScopes = false;
    this.rafId = null;
    this.lastFrameTs = 0;
    this.onTimeUpdate = null;
    this.onPlayStateChange = null;
    this.vuLevelL = 0.05;
    this.vuLevelR = 0.05;
  }

  setProject(project) {
    this.project = project;
    this.syncCanvasSize();
    this.syncMediaElements();
    this.renderFrame();
  }

  syncCanvasSize() {
    if (!this.project) return;
    const cw = this.project.canvas.width || 1920;
    const ch = this.project.canvas.height || 1080;
    // Scale preview render buffer cleanly up to 1280px max edge for crisp 60fps performance
    const maxEdge = 1280;
    const scale = Math.min(1, maxEdge / Math.max(cw, ch));
    const rw = Math.max(160, Math.round(cw * scale));
    const rh = Math.max(160, Math.round(ch * scale));
    if (this.canvas.width !== rw || this.canvas.height !== rh) {
      this.canvas.width = rw;
      this.canvas.height = rh;
      this.guidesCanvas.width = rw;
      this.guidesCanvas.height = rh;
      this.offscreen.width = rw;
      this.offscreen.height = rh;
    }
    this.drawGuides();
  }

  syncMediaElements() {
    if (!this.project) return;
    const liveIds = new Set();
    for (const track of this.project.tracks) {
      for (const clip of track.clips) {
        if (!clip.media_id) continue;
        liveIds.add(clip.id);
        if (!this.mediaElements.has(clip.id)) {
          const asset = this.project.media.find((m) => m.id === clip.media_id);
          if (!asset) continue;
          const url = `/api/media/${asset.id}/stream`;
          if (asset.kind === 'video') {
            const v = document.createElement('video');
            v.src = url;
            v.preload = 'auto';
            v.playsInline = true;
            v.crossOrigin = 'anonymous';
            v.addEventListener('loadeddata', () => this.renderFrame());
            this.mediaElements.set(clip.id, v);
          } else if (asset.kind === 'audio') {
            const a = document.createElement('audio');
            a.src = url;
            a.preload = 'auto';
            this.mediaElements.set(clip.id, a);
          } else if (asset.kind === 'image') {
            const img = new Image();
            img.src = url;
            img.onload = () => this.renderFrame();
            this.mediaElements.set(clip.id, img);
          }
        }
      }
    }
    for (const [id, el] of this.mediaElements.entries()) {
      if (!liveIds.has(id)) {
        if (el.pause) el.pause();
        this.mediaElements.delete(id);
      }
    }
  }

  setPlayhead(t, seekMedia = true) {
    this.playhead = Math.max(0, t);
    if (seekMedia) this.syncPlaybackPositions(true);
    this.renderFrame();
    if (this.onTimeUpdate) this.onTimeUpdate(this.playhead);
  }

  play() {
    if (this.playing) return;
    const dur = this.projectDuration();
    if (dur > 0 && this.playhead >= dur - 0.03) {
      this.playhead = 0;
    }
    this.playing = true;
    this.lastFrameTs = performance.now();
    this.syncPlaybackPositions(true);
    if (this.onPlayStateChange) this.onPlayStateChange(true);
    const loopFn = (now) => {
      if (!this.playing) return;
      const dt = Math.min(0.1, (now - this.lastFrameTs) / 1000);
      this.lastFrameTs = now;
      this.playhead += dt * this.playbackRate;
      const total = this.projectDuration();
      if (total > 0 && this.playhead >= total) {
        if (this.loop) {
          this.playhead = 0;
          this.syncPlaybackPositions(true);
        } else {
          this.playhead = total;
          this.pause();
          if (this.onTimeUpdate) this.onTimeUpdate(this.playhead);
          return;
        }
      }
      this.syncPlaybackPositions(false);
      this.renderFrame();
      if (this.onTimeUpdate) this.onTimeUpdate(this.playhead);
      this.rafId = requestAnimationFrame(loopFn);
    };
    this.rafId = requestAnimationFrame(loopFn);
  }

  pause() {
    this.playing = false;
    if (this.rafId) cancelAnimationFrame(this.rafId);
    this.rafId = null;
    for (const el of this.mediaElements.values()) {
      if (el.pause) el.pause();
    }
    if (this.onPlayStateChange) this.onPlayStateChange(false);
  }

  togglePlay() {
    if (this.playing) this.pause();
    else this.play();
  }

  projectDuration() {
    if (!this.project) return 0;
    let maxEnd = 0;
    for (const t of this.project.tracks) {
      for (const c of t.clips) {
        maxEnd = Math.max(maxEnd, c.start + c.duration);
      }
    }
    return maxEnd;
  }

  syncPlaybackPositions(forceSeek) {
    if (!this.project) return;
    const anySolo = this.project.tracks.some((t) => t.solo);
    let activeAudioEnergy = 0;

    for (const track of this.project.tracks) {
      const trackAudible = !track.muted && (!anySolo || track.solo);
      for (const clip of track.clips) {
        const el = this.mediaElements.get(clip.id);
        if (!el || !(el instanceof HTMLMediaElement)) continue;
        const active = !clip.disabled && this.playhead >= clip.start && this.playhead < clip.start + clip.duration;
        if (!active) {
          if (!el.paused) el.pause();
          continue;
        }

        const localT = this.playhead - clip.start;
        const speed = Math.max(0.1, Math.min(16, clip.speed || 1));
        const desiredSrc = clip.reversed
          ? Math.max(0, (clip.source_out || clip.duration) - localT * speed)
          : Math.max(0, (clip.source_in || 0) + localT * speed);

        const drift = Math.abs((el.currentTime || 0) - desiredSrc);
        if (forceSeek || drift > 0.22 || clip.reversed) {
          try { el.currentTime = desiredSrc; } catch { /* seeking before metadata */ }
        }

        // Audio gain with fades & keyframes
        let vol = evalKeyframe(clip, 'volume', localT, clip.audio?.volume ?? 1.0);
        const fi = clip.audio?.fade_in || 0;
        const fo = clip.audio?.fade_out || 0;
        if (fi > 0 && localT < fi) vol *= localT / fi;
        if (fo > 0 && clip.duration - localT < fo) vol *= Math.max(0, (clip.duration - localT) / fo);
        const audible = trackAudible && !clip.audio?.muted && clip.kind !== 'image';
        el.muted = !audible;
        el.volume = Math.max(0, Math.min(1, vol));
        if (audible && this.playing) {
          activeAudioEnergy = Math.max(activeAudioEnergy, vol * (0.55 + Math.random() * 0.35));
        }

        const rate = Math.max(0.25, Math.min(4.0, speed * this.playbackRate));
        if (Math.abs(el.playbackRate - rate) > 0.02) {
          el.playbackRate = rate;
        }
        if (this.playing && !clip.reversed) {
          if (el.paused && el.readyState >= 2) {
            el.play().catch(() => {});
          }
        } else if (!el.paused) {
          el.pause();
        }
      }
    }
    this.vuLevelL = this.vuLevelL * 0.72 + activeAudioEnergy * 0.28;
    this.vuLevelR = this.vuLevelR * 0.72 + activeAudioEnergy * (0.25 + Math.random() * 0.06);
  }

  renderFrame() {
    const ctx = this.ctx;
    const w = this.canvas.width;
    const h = this.canvas.height;
    if (!this.project) return;

    ctx.save();
    ctx.globalCompositeOperation = 'source-over';
    ctx.globalAlpha = 1;
    ctx.filter = 'none';
    ctx.fillStyle = this.project.canvas.background || '#0b0a09';
    ctx.fillRect(0, 0, w, h);

    const visualTracks = this.project.tracks
      .filter((t) => t.visible && t.kind !== 'audio')
      .slice()
      .reverse();

    let drewSomething = false;

    for (const track of visualTracks) {
      for (const clip of track.clips) {
        if (clip.disabled) continue;
        if (this.playhead < clip.start || this.playhead > clip.start + clip.duration) continue;
        const localT = this.playhead - clip.start;
        drewSomething = true;

        if (clip.kind === 'video' || clip.kind === 'image') {
          this.drawVisualClip(ctx, clip, localT, w, h);
        } else if (clip.kind === 'adjustment') {
          this.applyAdjustmentLayer(ctx, clip, localT, w, h);
        } else if (clip.kind === 'text' && clip.text) {
          this.drawTextClip(ctx, clip, localT, w, h);
        } else if (clip.kind === 'sticker' && clip.sticker) {
          this.drawStickerClip(ctx, clip, localT, w, h);
        }
      }
    }

    ctx.restore();

    const emptyEl = document.getElementById('stage-empty');
    if (emptyEl) {
      const hasAnyClip = this.project.tracks.some((t) => t.clips.length > 0);
      emptyEl.hidden = hasAnyClip || drewSomething;
    }

    if (this.showScopes) {
      this.drawScopes();
    }
  }

  drawVisualClip(ctx, clip, localT, w, h) {
    const el = this.mediaElements.get(clip.id);
    if (!el) return;
    const isVideo = el instanceof HTMLVideoElement;
    if (isVideo && el.readyState < 2) return;
    const srcW = isVideo ? el.videoWidth : el.naturalWidth;
    const srcH = isVideo ? el.videoHeight : el.naturalHeight;
    if (!srcW || !srcH) return;

    const tr = clip.transform || {};
    const x = evalKeyframe(clip, 'x', localT, tr.x || 0);
    const y = evalKeyframe(clip, 'y', localT, tr.y || 0);
    const sx = evalKeyframe(clip, 'scale_x', localT, tr.scale_x ?? 1);
    const sy = evalKeyframe(clip, 'scale_y', localT, tr.scale_y ?? 1);
    const rot = evalKeyframe(clip, 'rotation', localT, tr.rotation || 0);
    let opacity = evalKeyframe(clip, 'opacity', localT, tr.opacity ?? 1);

    // Transition envelopes
    let trSlideX = 0;
    let trScale = 1;
    let wipeClip = null;
    if (clip.transition_in && localT < clip.transition_in.duration) {
      const p = applyEasing(localT / Math.max(0.05, clip.transition_in.duration), 'cinematic');
      const k = clip.transition_in.kind;
      if (k === 'fade' || k === 'dissolve' || k === 'dip_black' || k === 'dip_white') opacity *= p;
      else if (k === 'slide_left') trSlideX = (1 - p) * w;
      else if (k === 'slide_right') trSlideX = -(1 - p) * w;
      else if (k === 'zoom_in') { trScale = 0.65 + 0.35 * p; opacity *= p; }
      else if (k === 'wipe_left') wipeClip = { x: 0, y: 0, w: w * p, h };
      else if (k === 'wipe_right') wipeClip = { x: w * (1 - p), y: 0, w: w * p, h };
      else if (k === 'wipe_up') wipeClip = { x: 0, y: 0, w, h: h * p };
      else if (k === 'wipe_down') wipeClip = { x: 0, y: h * (1 - p), w, h: h * p };
      else if (k === 'circle_open') wipeClip = { circle: p };
    }
    const rem = clip.duration - localT;
    if (clip.transition_out && rem < clip.transition_out.duration) {
      const p = applyEasing(rem / Math.max(0.05, clip.transition_out.duration), 'cinematic');
      opacity *= p;
    }

    // Crop source rect
    const cl = (tr.crop_left || 0) * srcW;
    const cr = (tr.crop_right || 0) * srcW;
    const ct = (tr.crop_top || 0) * srcH;
    const cb = (tr.crop_bottom || 0) * srcH;
    const cw = Math.max(8, srcW - cl - cr);
    const ch = Math.max(8, srcH - ct - cb);

    // Fit aspect inside canvas
    const fit = Math.min(w / cw, h / ch);
    const dw = cw * fit;
    const dh = ch * fit;

    // Effect helpers
    const blurKf = evalKeyframe(clip, 'blur', localT, 0);
    let extraBlur = blurKf;
    let shakeX = 0;
    let shakeY = 0;
    let pulseScale = 1;
    let chromaShift = 0;
    let hasVhs = false;
    for (const fx of (clip.effects || [])) {
      if (!fx.enabled) continue;
      if (fx.kind === 'blur') extraBlur += fx.intensity * 14;
      if (fx.kind === 'camera_shake') {
        shakeX += Math.sin(localT * 26) * fx.intensity * 14;
        shakeY += Math.cos(localT * 21) * fx.intensity * 10;
      }
      if (fx.kind === 'zoom_pulse') {
        pulseScale *= 1 + Math.abs(Math.sin(localT * 4.5)) * fx.intensity * 0.14;
      }
      if (fx.kind === 'chromatic_aberration' || fx.kind === 'glitch') {
        chromaShift = Math.max(chromaShift, fx.intensity * 9);
      }
      if (fx.kind === 'vhs') hasVhs = true;
    }

    // Optional Chroma Key via offscreen canvas pixel pass
    let drawSource = el;
    let srcRect = [cl, ct, cw, ch];
    if (clip.chroma_key?.enabled) {
      const kw = Math.min(640, Math.round(dw));
      const kh = Math.min(360, Math.round(dh));
      this.offscreen.width = kw;
      this.offscreen.height = kh;
      this.octx.clearRect(0, 0, kw, kh);
      this.octx.drawImage(el, cl, ct, cw, ch, 0, 0, kw, kh);
      const imgData = this.octx.getImageData(0, 0, kw, kh);
      applyChromaKey(imgData.data, clip.chroma_key);
      this.octx.putImageData(imgData, 0, 0);
      drawSource = this.offscreen;
      srcRect = [0, 0, kw, kh];
    }

    ctx.save();
    ctx.globalAlpha = Math.max(0, Math.min(1, opacity));
    ctx.globalCompositeOperation = mapBlendMode(tr.blend_mode);

    if (wipeClip) {
      ctx.beginPath();
      if (wipeClip.circle !== undefined) {
        ctx.arc(w / 2, h / 2, Math.hypot(w, h) * 0.55 * wipeClip.circle, 0, Math.PI * 2);
      } else {
        ctx.rect(wipeClip.x, wipeClip.y, wipeClip.w, wipeClip.h);
      }
      ctx.clip();
    }

    // Apply Masking
    if (clip.mask && clip.mask.kind && clip.mask.kind !== 'none') {
      const mx = (clip.mask.x ?? 0.5) * w;
      const my = (clip.mask.y ?? 0.5) * h;
      const mw = (clip.mask.width ?? 0.6) * w;
      const mh = (clip.mask.height ?? 0.6) * h;
      ctx.beginPath();
      if (clip.mask.kind === 'circle') {
        ctx.ellipse(mx, my, mw / 2, mh / 2, ((clip.mask.rotation || 0) * Math.PI) / 180, 0, Math.PI * 2);
      } else if (clip.mask.kind === 'rectangle') {
        ctx.rect(mx - mw / 2, my - mh / 2, mw, mh);
      } else if (clip.mask.kind === 'linear') {
        ctx.rect(0, 0, mx, h);
      }
      if (clip.mask.kind !== 'vignette') ctx.clip();
    }

    ctx.filter = buildCssFilter(clip.color, extraBlur);

    ctx.translate(w / 2 + x * w + trSlideX + shakeX, h / 2 + y * h + shakeY);
    if (rot) ctx.rotate((rot * Math.PI) / 180);
    ctx.scale(
      sx * trScale * pulseScale * (tr.flip_h ? -1 : 1),
      sy * trScale * pulseScale * (tr.flip_v ? -1 : 1)
    );

    ctx.drawImage(drawSource, srcRect[0], srcRect[1], srcRect[2], srcRect[3], -dw / 2, -dh / 2, dw, dh);

    if (chromaShift > 0.5) {
      ctx.globalCompositeOperation = 'screen';
      ctx.globalAlpha = 0.28;
      ctx.drawImage(drawSource, srcRect[0], srcRect[1], srcRect[2], srcRect[3], -dw / 2 + chromaShift, -dh / 2, dw, dh);
      ctx.drawImage(drawSource, srcRect[0], srcRect[1], srcRect[2], srcRect[3], -dw / 2 - chromaShift, -dh / 2, dw, dh);
    }
    ctx.restore();

    // Temperature, Vignette, Grain & VHS Overlays
    this.drawColorFinishOverlays(ctx, clip.color, hasVhs, w, h);
  }

  applyAdjustmentLayer(ctx, clip, localT, w, h) {
    this.drawColorFinishOverlays(ctx, clip.color, false, w, h);
  }

  drawColorFinishOverlays(ctx, color, hasVhs, w, h) {
    if (!color) return;
    if (Math.abs(color.temperature || 0) > 0.02) {
      ctx.save();
      ctx.globalCompositeOperation = 'soft-light';
      ctx.fillStyle = color.temperature > 0
        ? `rgba(255, 168, 76, ${Math.min(0.45, color.temperature * 0.45)})`
        : `rgba(74, 152, 255, ${Math.min(0.45, -color.temperature * 0.45)})`;
      ctx.fillRect(0, 0, w, h);
      ctx.restore();
    }
    if ((color.vignette || 0) > 0.02) {
      ctx.save();
      const grad = ctx.createRadialGradient(w / 2, h / 2, Math.min(w, h) * 0.28, w / 2, h / 2, Math.hypot(w, h) * 0.55);
      grad.addColorStop(0, 'rgba(0,0,0,0)');
      grad.addColorStop(1, `rgba(0,0,0,${Math.min(0.88, color.vignette * 0.85)})`);
      ctx.fillStyle = grad;
      ctx.fillRect(0, 0, w, h);
      ctx.restore();
    }
    if (hasVhs || (color.grain || 0) > 0.08) {
      ctx.save();
      ctx.fillStyle = `rgba(255, 248, 236, ${Math.min(0.08, (color.grain || 0.15) * 0.09)})`;
      for (let y = 0; y < h; y += hasVhs ? 4 : 9) {
        if (Math.random() > 0.55) ctx.fillRect(0, y, w, 1);
      }
      ctx.restore();
    }
  }

  drawTextClip(ctx, clip, localT, w, h) {
    const tc = clip.text;
    const tr = clip.transform || {};
    const animDur = Math.min(clip.duration * 0.45, Math.max(0.08, tc.anim_duration || 0.4));
    let alpha = evalKeyframe(clip, 'opacity', localT, tr.opacity ?? 1);
    let offsetY = 0;
    let scale = 1;
    let visibleChars = tc.content.length;
    let blurPx = 0;

    if (tc.animation_in && tc.animation_in !== 'none' && localT < animDur) {
      const p = applyEasing(localT / animDur, 'cinematic');
      if (tc.animation_in === 'fade') alpha *= p;
      if (tc.animation_in === 'slide_up') { alpha *= p; offsetY = (1 - p) * 38; }
      if (tc.animation_in === 'slide_down') { alpha *= p; offsetY = -(1 - p) * 38; }
      if (tc.animation_in === 'pop_spring') { alpha *= p; scale = 0.72 + 0.28 * p; }
      if (tc.animation_in === 'typewriter') { visibleChars = Math.max(1, Math.floor(tc.content.length * p)); }
      if (tc.animation_in === 'blur_reveal') { alpha *= p; blurPx = (1 - p) * 10; }
    }
    const rem = clip.duration - localT;
    if (tc.animation_out && tc.animation_out !== 'none' && rem < animDur) {
      const p = applyEasing(rem / animDur, 'cinematic');
      alpha *= p;
    }

    const displayStr = tc.content.slice(0, visibleChars);
    const lines = displayStr.split('\n');
    const fontPx = Math.max(12, (tc.font_size || 64) * (h / 1080));
    const lineH = fontPx * (tc.line_height || 1.25);

    ctx.save();
    ctx.globalAlpha = Math.max(0, Math.min(1, alpha));
    if (blurPx > 0.2) ctx.filter = `blur(${blurPx.toFixed(1)}px)`;

    const x = evalKeyframe(clip, 'x', localT, tr.x || 0);
    const y = evalKeyframe(clip, 'y', localT, tr.y || 0);
    const sx = evalKeyframe(clip, 'scale_x', localT, tr.scale_x ?? 1) * scale;
    const sy = evalKeyframe(clip, 'scale_y', localT, tr.scale_y ?? 1) * scale;
    const rot = evalKeyframe(clip, 'rotation', localT, tr.rotation || 0);

    ctx.translate(w / 2 + x * w, h / 2 + y * h + offsetY);
    if (rot) ctx.rotate((rot * Math.PI) / 180);
    ctx.scale(sx, sy);

    ctx.font = `${tc.italic ? 'italic ' : ''}${tc.font_weight || 600} ${fontPx}px "${tc.font_family || 'Liberation Serif'}", serif`;
    ctx.textAlign = tc.align || 'center';
    ctx.textBaseline = 'middle';

    const maxLineW = Math.max(...lines.map((l) => ctx.measureText(l).width), 20);
    const blockH = lines.length * lineH;

    if (tc.bg_color) {
      const pad = (tc.bg_padding || 14) * (h / 1080);
      const rad = (tc.bg_radius || 6) * (h / 1080);
      const bx = tc.align === 'left' ? -pad : tc.align === 'right' ? -maxLineW - pad : -maxLineW / 2 - pad;
      const by = -blockH / 2 - pad * 0.7;
      ctx.fillStyle = tc.bg_color;
      roundRect(ctx, bx, by, maxLineW + pad * 2, blockH + pad * 1.4, rad);
      ctx.fill();
    }

    if (tc.shadow_blur > 0 || tc.shadow_y) {
      ctx.shadowColor = tc.shadow_color || 'rgba(0,0,0,0.65)';
      ctx.shadowBlur = (tc.shadow_blur || 10) * (h / 1080);
      ctx.shadowOffsetX = (tc.shadow_x || 0) * (h / 1080);
      ctx.shadowOffsetY = (tc.shadow_y || 3) * (h / 1080);
    }

    lines.forEach((line, idx) => {
      const ly = -blockH / 2 + lineH * (idx + 0.5);
      if ((tc.stroke_width || 0) > 0.2) {
        ctx.lineWidth = tc.stroke_width * 2 * (h / 1080);
        ctx.strokeStyle = tc.stroke_color || '#0d0c0b';
        ctx.strokeText(line, 0, ly);
      }
      ctx.fillStyle = tc.color || '#f2ece3';
      ctx.fillText(line, 0, ly);
    });

    ctx.restore();
  }

  drawStickerClip(ctx, clip, localT, w, h) {
    const sc = clip.sticker;
    const tr = clip.transform || {};
    const primary = sc.primary_color || '#e08a3c';
    const secondary = sc.secondary_color || '#f2ece3';
    ctx.save();
    ctx.globalAlpha = evalKeyframe(clip, 'opacity', localT, tr.opacity ?? 1);
    ctx.strokeStyle = primary;
    ctx.fillStyle = primary;
    ctx.lineWidth = Math.max(2, (sc.stroke_width || 3) * (h / 1080));

    switch (sc.kind) {
      case 'frame35mm': {
        const m = h * 0.055;
        ctx.strokeRect(m, m, w - m * 2, h - m * 2);
        const tick = 18;
        ctx.strokeStyle = secondary;
        [[m, m, 1, 1], [w - m, m, -1, 1], [m, h - m, 1, -1], [w - m, h - m, -1, -1]].forEach(([x, y, dx, dy]) => {
          ctx.beginPath();
          ctx.moveTo(x, y + dy * tick); ctx.lineTo(x, y); ctx.lineTo(x + dx * tick, y);
          ctx.stroke();
        });
        break;
      }
      case 'rec_badge': {
        const bx = w * 0.06 + (tr.x || 0) * w;
        const by = h * 0.07 + (tr.y || 0) * h;
        ctx.fillStyle = 'rgba(13,12,11,0.72)';
        roundRect(ctx, bx, by, 126, 36, 6);
        ctx.fill();
        if (Math.floor(localT * 2) % 2 === 0) {
          ctx.fillStyle = '#d95a4e';
          ctx.beginPath(); ctx.arc(bx + 20, by + 18, 6, 0, Math.PI * 2); ctx.fill();
        }
        ctx.fillStyle = secondary;
        ctx.font = '600 15px monospace';
        ctx.fillText(sc.label || 'REC 24P', bx + 36, by + 23);
        break;
      }
      case 'lower_third_bar': {
        const p = applyEasing(Math.min(1, localT / 0.45), 'cinematic');
        const bw = w * 0.38 * p;
        const bh = h * 0.095;
        const bx = w * 0.06;
        const by = h * 0.78;
        ctx.fillStyle = 'rgba(13,12,11,0.82)';
        ctx.fillRect(bx, by, bw, bh);
        ctx.fillStyle = primary;
        ctx.fillRect(bx, by, 6, bh);
        if (p > 0.4) {
          ctx.fillStyle = secondary;
          ctx.font = `600 ${Math.round(h * 0.032)}px "Liberation Serif", serif`;
          ctx.fillText(sc.label || 'Director Cut · Scene 01', bx + 22, by + bh * 0.62);
        }
        break;
      }
      case 'progress_bar': {
        const frac = Math.max(0, Math.min(1, localT / Math.max(0.1, clip.duration)));
        const bh = Math.max(6, h * 0.012);
        ctx.fillStyle = 'rgba(255,255,255,0.18)';
        ctx.fillRect(0, h - bh, w, bh);
        ctx.fillStyle = primary;
        ctx.fillRect(0, h - bh, w * frac, bh);
        break;
      }
      case 'film_date_stamp': {
        ctx.font = `600 ${Math.round(h * 0.035)}px monospace`;
        ctx.fillStyle = '#ff9233';
        ctx.shadowColor = 'rgba(255, 110, 20, 0.8)';
        ctx.shadowBlur = 8;
        ctx.fillText(sc.label || "'26 12 26", w * 0.78, h * 0.9);
        break;
      }
      case 'circle_focus': {
        const cx = w * (0.5 + (tr.x || 0));
        const cy = h * (0.5 + (tr.y || 0));
        const r = Math.min(w, h) * 0.16 * (tr.scale_x ?? 1);
        ctx.beginPath(); ctx.arc(cx, cy, r, 0, Math.PI * 2); ctx.stroke();
        break;
      }
      case 'arrow': {
        const cx = w * (0.5 + (tr.x || 0));
        const cy = h * (0.5 + (tr.y || 0));
        ctx.beginPath();
        ctx.moveTo(cx - 80, cy); ctx.lineTo(cx + 60, cy);
        ctx.moveTo(cx + 32, cy - 26); ctx.lineTo(cx + 60, cy); ctx.lineTo(cx + 32, cy + 26);
        ctx.stroke();
        break;
      }
      default: {
        const cx = w * (0.5 + (tr.x || 0));
        const cy = h * (0.5 + (tr.y || 0));
        ctx.fillStyle = 'rgba(13,12,11,0.82)';
        roundRect(ctx, cx - 120, cy - 30, 240, 60, 8);
        ctx.fill();
        ctx.stroke();
        ctx.fillStyle = secondary;
        ctx.font = '600 18px sans-serif';
        ctx.textAlign = 'center';
        ctx.fillText(sc.label || 'Editorial Callout', cx, cy + 6);
      }
    }
    ctx.restore();
  }

  drawGuides() {
    const g = this.gctx;
    const w = this.guidesCanvas.width;
    const h = this.guidesCanvas.height;
    g.clearRect(0, 0, w, h);
    if (!this.showGuides) return;
    g.strokeStyle = 'rgba(240, 164, 88, 0.35)';
    g.lineWidth = 1;
    // Rule of thirds
    [1 / 3, 2 / 3].forEach((f) => {
      g.beginPath(); g.moveTo(w * f, 0); g.lineTo(w * f, h); g.stroke();
      g.beginPath(); g.moveTo(0, h * f); g.lineTo(w, h * f); g.stroke();
    });
    // Action / Title Safe 90% & 80%
    g.setLineDash([6, 4]);
    g.strokeStyle = 'rgba(242, 236, 227, 0.25)';
    g.strokeRect(w * 0.05, h * 0.05, w * 0.9, h * 0.9);
    g.strokeRect(w * 0.1, h * 0.1, w * 0.8, h * 0.8);
    g.setLineDash([]);
  }

  drawScopes() {
    if (!this.sctx || !this.vctx) return;
    const sw = this.scopeCanvas.width;
    const sh = this.scopeCanvas.height;
    const sctx = this.sctx;
    sctx.fillStyle = '#0a0908';
    sctx.fillRect(0, 0, sw, sh);

    // Sample preview canvas down to compute RGB histogram smoothly
    const bins = 64;
    const rHist = new Uint32Array(bins);
    const gHist = new Uint32Array(bins);
    const bHist = new Uint32Array(bins);
    try {
      const data = this.ctx.getImageData(0, 0, this.canvas.width, this.canvas.height).data;
      const step = Math.max(4, Math.floor(data.length / 4 / 3500)) * 4;
      let maxBin = 1;
      for (let i = 0; i < data.length; i += step) {
        const rb = data[i] >> 2;
        const gb = data[i + 1] >> 2;
        const bb = data[i + 2] >> 2;
        maxBin = Math.max(maxBin, ++rHist[rb], ++gHist[gb], ++bHist[bb]);
      }
      const drawCurve = (hist, col) => {
        sctx.beginPath();
        sctx.strokeStyle = col;
        sctx.lineWidth = 1.4;
        for (let i = 0; i < bins; i++) {
          const x = (i / (bins - 1)) * sw;
          const y = sh - (hist[i] / maxBin) * (sh - 8) - 4;
          if (i === 0) sctx.moveTo(x, y); else sctx.lineTo(x, y);
        }
        sctx.stroke();
      };
      drawCurve(rHist, 'rgba(232, 92, 74, 0.85)');
      drawCurve(gHist, 'rgba(72, 184, 134, 0.85)');
      drawCurve(bHist, 'rgba(92, 152, 224, 0.85)');
    } catch { /* ignore */ }

    // Stereo VU Meter
    const vw = this.vuCanvas.width;
    const vh = this.vuCanvas.height;
    const vctx = this.vctx;
    vctx.fillStyle = '#0a0908';
    vctx.fillRect(0, 0, vw, vh);
    const drawBar = (y, level, label) => {
      vctx.fillStyle = '#8a8075';
      vctx.font = '10px monospace';
      vctx.fillText(label, 6, y + 11);
      const bx = 22;
      const bw = vw - 30;
      vctx.fillStyle = '#1d1b18';
      vctx.fillRect(bx, y + 2, bw, 10);
      const fillW = Math.max(2, Math.min(bw, bw * level));
      const grad = vctx.createLinearGradient(bx, 0, bx + bw, 0);
      grad.addColorStop(0, '#3da884');
      grad.addColorStop(0.72, '#e08a3c');
      grad.addColorStop(1, '#d95a4e');
      vctx.fillStyle = grad;
      vctx.fillRect(bx, y + 2, fillW, 10);
    };
    drawBar(5, this.vuLevelL, 'L');
    drawBar(23, this.vuLevelR, 'R');
  }
}

function buildCssFilter(c, extraBlur = 0) {
  if (!c && !extraBlur) return 'none';
  const bright = Math.max(0.1, 1 + (c?.brightness || 0) + (c?.exposure || 0) * 0.35);
  const contrast = Math.max(0.1, c?.contrast ?? 1);
  const sat = Math.max(0, (c?.saturation ?? 1) + (c?.vibrance || 0) * 0.35);
  const hue = (c?.tint || 0) * 35;
  const parts = [];
  if (Math.abs(bright - 1) > 0.01) parts.push(`brightness(${bright.toFixed(2)})`);
  if (Math.abs(contrast - 1) > 0.01) parts.push(`contrast(${contrast.toFixed(2)})`);
  if (Math.abs(sat - 1) > 0.01) parts.push(`saturate(${sat.toFixed(2)})`);
  if (Math.abs(hue) > 0.5) parts.push(`hue-rotate(${hue.toFixed(1)}deg)`);
  if (extraBlur > 0.2) parts.push(`blur(${extraBlur.toFixed(1)}px)`);
  return parts.length ? parts.join(' ') : 'none';
}

function mapBlendMode(mode) {
  const map = {
    normal: 'source-over',
    screen: 'screen',
    multiply: 'multiply',
    overlay: 'overlay',
    soft_light: 'soft-light',
    lighten: 'lighten',
    darken: 'darken',
  };
  return map[mode] || 'source-over';
}

function applyChromaKey(data, ck) {
  const hex = (ck.color || '#00b140').replace('#', '');
  const kr = parseInt(hex.slice(0, 2), 16) || 0;
  const kg = parseInt(hex.slice(2, 4), 16) || 177;
  const kb = parseInt(hex.slice(4, 6), 16) || 64;
  const thresh = (ck.similarity || 0.22) * 441.67;
  const smooth = Math.max(1, (ck.smoothness || 0.08) * 260);
  const spill = ck.spill || 0.35;

  for (let i = 0; i < data.length; i += 4) {
    const dr = data[i] - kr;
    const dg = data[i + 1] - kg;
    const db = data[i + 2] - kb;
    const dist = Math.sqrt(dr * dr + dg * dg + db * db);
    if (dist < thresh) {
      data[i + 3] = 0;
    } else if (dist < thresh + smooth) {
      const a = (dist - thresh) / smooth;
      data[i + 3] = Math.round(data[i + 3] * a);
      if (spill > 0 && kg > kr && kg > kb) {
        data[i + 1] = Math.round(data[i + 1] * (1 - spill * (1 - a)));
      }
    }
  }
}

function roundRect(ctx, x, y, w, h, r) {
  ctx.beginPath();
  ctx.moveTo(x + r, y);
  ctx.arcTo(x + w, y, x + w, y + h, r);
  ctx.arcTo(x + w, y + h, x, y + h, r);
  ctx.arcTo(x, y + h, x, y, r);
  ctx.arcTo(x, y, x + w, y, r);
  ctx.closePath();
}
