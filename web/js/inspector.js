// Kinoform Right Precision Inspector (Transform, Color/LUT, FX/ChromaKey, Speed/Keyframes, Audio, Text)

const LUT_PRESETS = [
  ['none', 'Neutral (Rec.709)'],
  ['kodak_2383', 'Kodak 2383 Print'],
  ['fuji_eterna', 'Fuji Eterna Soft'],
  ['nocturne_teal_orange', 'Nocturne Teal & Amber'],
  ['bleach_bypass', 'Bleach Bypass'],
  ['warm_16mm', 'Warm 16mm Stock'],
  ['monochrome_trix', 'Monochrome Tri-X'],
  ['pastel_kyoto', 'Pastel Kyoto'],
  ['cyber_dusk', 'Cyber Dusk'],
];

const TRANSITIONS = [
  'none', 'fade', 'dissolve', 'dip_black', 'dip_white',
  'wipe_left', 'wipe_right', 'wipe_up', 'wipe_down',
  'slide_left', 'slide_right', 'zoom_in', 'circle_open', 'glitch_cut',
];

const SPEED_CURVES = [
  { id: 'uniform', label: 'Linear', path: 'M4 22 L44 22' },
  { id: 'montage', label: 'Montage', path: 'M4 26 Q14 6 24 18 T44 10' },
  { id: 'hero', label: 'Hero Slow', path: 'M4 10 Q18 10 24 28 Q30 10 44 10' },
  { id: 'bullet', label: 'Bullet', path: 'M4 8 L14 28 L34 28 L44 8' },
  { id: 'jump_cut', label: 'Jump', path: 'M4 24 L18 10 L26 24 L44 8' },
  { id: 'flash_in', label: 'Flash In', path: 'M4 6 Q18 24 44 24' },
];

export class InspectorController {
  constructor(opts) {
    this.opts = opts; // { onUpdateClip, onAddKeyframe, onDeleteKeyframe, onBrowseLut, onAutoSilence, onDetachAudio, onDetectBeats }
    this.body = document.getElementById('inspector-body');
    this.activeTab = 'transform';
    this.clip = null;
    this.playhead = 0;

    document.querySelectorAll('.insp-tab').forEach((btn) => {
      btn.addEventListener('click', () => {
        this.setTab(btn.dataset.tab);
      });
    });
  }

  setTab(tab) {
    this.activeTab = tab;
    document.querySelectorAll('.insp-tab').forEach((btn) => {
      const on = btn.dataset.tab === tab;
      btn.classList.toggle('active', on);
      btn.setAttribute('aria-selected', on ? 'true' : 'false');
    });
    this.render();
  }

  setClip(clip, playhead) {
    const prevId = this.clip?.id;
    this.clip = clip ? structuredClone(clip) : null;
    this.playhead = playhead || 0;
    if (this.clip && this.clip.id !== prevId) {
      if (this.clip.kind === 'text' || this.clip.kind === 'sticker') this.setTab('text');
      else if (this.clip.kind === 'audio') this.setTab('audio');
    }
    this.render();
  }

  commit(mutator) {
    if (!this.clip) return;
    mutator(this.clip);
    this.opts.onUpdateClip(this.clip);
  }

  render() {
    if (!this.clip) {
      this.body.innerHTML = `<div class="insp-empty">Select any clip on the timeline to sculpt framing, color, keyframes, audio, or typography.</div>`;
      return;
    }
    switch (this.activeTab) {
      case 'transform': this.renderTransform(); break;
      case 'color': this.renderColor(); break;
      case 'fx': this.renderFxAndKey(); break;
      case 'motion': this.renderMotion(); break;
      case 'audio': this.renderAudio(); break;
      case 'text': this.renderTextOrSticker(); break;
    }
  }

  sliderRow({ label, value, min, max, step = 0.01, fmt = (v) => v.toFixed(2), kfProp = null, onInput, onChange }) {
    const row = document.createElement('div');
    row.className = 'slider-row';
    const hasKf = kfProp && (this.clip.keyframes || []).some((k) => k.property === kfProp);
    row.innerHTML = `
      <div class="slider-label-row">
        <span class="slider-label-left">
          ${kfProp ? `<button type="button" class="kf-dot-btn ${hasKf ? 'has-kf' : ''}" title="Add keyframe for ${kfProp} at playhead" aria-label="Keyframe ${kfProp}"></button>` : ''}
          <span>${label}</span>
        </span>
        <span class="mono-val">${fmt(value)}</span>
      </div>
      <input type="range" min="${min}" max="${max}" step="${step}" value="${value}" aria-label="${label}" />
    `;
    const input = row.querySelector('input');
    const valEl = row.querySelector('.mono-val');
    input.addEventListener('input', () => {
      const v = parseFloat(input.value);
      valEl.textContent = fmt(v);
      if (onInput) onInput(v);
    });
    input.addEventListener('change', () => {
      const v = parseFloat(input.value);
      if (onChange) onChange(v);
    });
    if (kfProp) {
      row.querySelector('.kf-dot-btn').addEventListener('click', () => {
        const localT = Math.max(0, Math.min(this.clip.duration, this.playhead - this.clip.start));
        this.opts.onAddKeyframe(this.clip.id, {
          time: localT,
          property: kfProp,
          value: parseFloat(input.value),
          easing: 'cinematic',
        });
      });
    }
    return row;
  }

  renderTransform() {
    const c = this.clip;
    const tr = c.transform;
    this.body.innerHTML = '';

    const card = makeCard('SPATIAL TRANSFORM', 'Reset', () => {
      this.commit((cl) => {
        cl.transform = {
          x: 0, y: 0, scale_x: 1, scale_y: 1, rotation: 0, opacity: 1,
          flip_h: false, flip_v: false, crop_top: 0, crop_bottom: 0,
          crop_left: 0, crop_right: 0, blend_mode: 'normal',
        };
      });
    });

    card.appendChild(this.sliderRow({
      label: 'Position X', value: tr.x, min: -1, max: 1, step: 0.01, kfProp: 'x',
      fmt: (v) => `${Math.round(v * 100)}%`,
      onChange: (v) => this.commit((cl) => { cl.transform.x = v; }),
    }));
    card.appendChild(this.sliderRow({
      label: 'Position Y', value: tr.y, min: -1, max: 1, step: 0.01, kfProp: 'y',
      fmt: (v) => `${Math.round(v * 100)}%`,
      onChange: (v) => this.commit((cl) => { cl.transform.y = v; }),
    }));
    card.appendChild(this.sliderRow({
      label: 'Scale', value: tr.scale_x, min: 0.1, max: 4, step: 0.02, kfProp: 'scale_x',
      fmt: (v) => `${Math.round(v * 100)}%`,
      onChange: (v) => this.commit((cl) => { cl.transform.scale_x = v; cl.transform.scale_y = v; }),
    }));
    card.appendChild(this.sliderRow({
      label: 'Rotation', value: tr.rotation, min: -180, max: 180, step: 1, kfProp: 'rotation',
      fmt: (v) => `${Math.round(v)}°`,
      onChange: (v) => this.commit((cl) => { cl.transform.rotation = v; }),
    }));
    card.appendChild(this.sliderRow({
      label: 'Opacity', value: tr.opacity, min: 0, max: 1, step: 0.01, kfProp: 'opacity',
      fmt: (v) => `${Math.round(v * 100)}%`,
      onChange: (v) => this.commit((cl) => { cl.transform.opacity = v; }),
    }));

    const flipRow = document.createElement('div');
    flipRow.className = 'toggle-row';
    flipRow.innerHTML = `
      <span>Flip Mirror</span>
      <div style="display:flex;gap:6px">
        <button type="button" class="btn-mini ${tr.flip_h ? 'active' : ''}" data-flip="h">Flip H</button>
        <button type="button" class="btn-mini ${tr.flip_v ? 'active' : ''}" data-flip="v">Flip V</button>
      </div>
    `;
    flipRow.querySelector('[data-flip="h"]').onclick = () => this.commit((cl) => { cl.transform.flip_h = !cl.transform.flip_h; });
    flipRow.querySelector('[data-flip="v"]').onclick = () => this.commit((cl) => { cl.transform.flip_v = !cl.transform.flip_v; });
    card.appendChild(flipRow);

    const blendRow = document.createElement('div');
    blendRow.className = 'field-row';
    blendRow.innerHTML = `
      <label>Blend Mode</label>
      <select class="ctrl-select">
        ${['normal', 'screen', 'multiply', 'overlay', 'soft_light', 'lighten', 'darken']
          .map((m) => `<option value="${m}" ${tr.blend_mode === m ? 'selected' : ''}>${m.replace('_', ' ')}</option>`).join('')}
      </select>
    `;
    blendRow.querySelector('select').onchange = (e) => this.commit((cl) => { cl.transform.blend_mode = e.target.value; });
    card.appendChild(blendRow);
    this.body.appendChild(card);

    // Mask & Crop card
    const maskCard = makeCard('MASK & CROP');
    const maskSel = document.createElement('div');
    maskSel.className = 'field-row';
    maskSel.innerHTML = `
      <label>Mask Shape</label>
      <select class="ctrl-select">
        ${['none', 'rectangle', 'circle', 'linear', 'vignette']
          .map((m) => `<option value="${m}" ${c.mask.kind === m ? 'selected' : ''}>${m}</option>`).join('')}
      </select>
    `;
    maskSel.querySelector('select').onchange = (e) => this.commit((cl) => { cl.mask.kind = e.target.value; });
    maskCard.appendChild(maskSel);
    maskCard.appendChild(this.sliderRow({
      label: 'Crop Top / Bottom', value: tr.crop_top, min: 0, max: 0.4, step: 0.01,
      fmt: (v) => `${Math.round(v * 100)}%`,
      onChange: (v) => this.commit((cl) => { cl.transform.crop_top = v; cl.transform.crop_bottom = v; }),
    }));
    maskCard.appendChild(this.sliderRow({
      label: 'Crop Left / Right', value: tr.crop_left, min: 0, max: 0.4, step: 0.01,
      fmt: (v) => `${Math.round(v * 100)}%`,
      onChange: (v) => this.commit((cl) => { cl.transform.crop_left = v; cl.transform.crop_right = v; }),
    }));
    this.body.appendChild(maskCard);
  }

  renderColor() {
    const col = this.clip.color;
    this.body.innerHTML = '';

    const lutCard = makeCard('FILM STOCK & 3D LUT', 'Reset', () => {
      this.commit((cl) => {
        cl.color = {
          lut_preset: 'none', lut_path: null, exposure: 0, brightness: 0,
          contrast: 1, saturation: 1, vibrance: 0, temperature: 0, tint: 0,
          highlights: 0, shadows: 0, gamma: 1, sharpen: 0, vignette: 0, grain: 0,
        };
      });
    });

    const lutSel = document.createElement('div');
    lutSel.className = 'field-row';
    lutSel.innerHTML = `
      <label>Film Look Preset</label>
      <select class="ctrl-select">
        ${LUT_PRESETS.map(([id, name]) => `<option value="${id}" ${col.lut_preset === id ? 'selected' : ''}>${name}</option>`).join('')}
      </select>
    `;
    lutSel.querySelector('select').onchange = (e) => {
      const p = e.target.value;
      this.commit((cl) => {
        cl.color.lut_preset = p;
        applyPresetLocally(cl.color, p);
      });
    };
    lutCard.appendChild(lutSel);

    const cubeBtn = document.createElement('button');
    cubeBtn.type = 'button';
    cubeBtn.className = 'btn-subtle';
    cubeBtn.textContent = col.lut_path ? `LUT: ${col.lut_path.split('/').pop()}` : 'Load .cube 3D LUT File';
    cubeBtn.onclick = () => this.opts.onBrowseLut(this.clip);
    lutCard.appendChild(cubeBtn);
    this.body.appendChild(lutCard);

    const gradeCard = makeCard('COLOR GRADING');
    const specs = [
      ['Exposure', 'exposure', -1.5, 1.5, 0.02],
      ['Contrast', 'contrast', 0.2, 2.2, 0.02],
      ['Saturation', 'saturation', 0, 2.5, 0.02],
      ['Vibrance', 'vibrance', -1, 1, 0.02],
      ['Temperature', 'temperature', -1, 1, 0.02],
      ['Tint', 'tint', -1, 1, 0.02],
      ['Highlights', 'highlights', -1, 1, 0.02],
      ['Shadows', 'shadows', -1, 1, 0.02],
      ['Gamma', 'gamma', 0.4, 2.2, 0.02],
      ['Sharpen', 'sharpen', 0, 2, 0.05],
      ['Vignette', 'vignette', 0, 1, 0.02],
      ['Film Grain', 'grain', 0, 1, 0.02],
    ];
    for (const [label, key, min, max, step] of specs) {
      gradeCard.appendChild(this.sliderRow({
        label, value: col[key] ?? 0, min, max, step,
        onChange: (v) => this.commit((cl) => { cl.color[key] = v; }),
      }));
    }
    this.body.appendChild(gradeCard);
  }

  renderFxAndKey() {
    const c = this.clip;
    this.body.innerHTML = '';

    // Chroma Key Card
    const ckCard = makeCard('CHROMA KEY (CUTOUT)');
    const ckToggle = document.createElement('label');
    ckToggle.className = 'toggle-row';
    ckToggle.innerHTML = `<span>Enable Chroma Key</span><input type="checkbox" ${c.chroma_key.enabled ? 'checked' : ''} />`;
    ckToggle.querySelector('input').onchange = (e) => this.commit((cl) => { cl.chroma_key.enabled = e.target.checked; });
    ckCard.appendChild(ckToggle);

    const colPick = document.createElement('div');
    colPick.className = 'toggle-row';
    colPick.innerHTML = `<span>Key Color</span><input type="color" value="${c.chroma_key.color || '#00b140'}" />`;
    colPick.querySelector('input').onchange = (e) => this.commit((cl) => { cl.chroma_key.color = e.target.value; });
    ckCard.appendChild(colPick);

    ckCard.appendChild(this.sliderRow({
      label: 'Similarity', value: c.chroma_key.similarity, min: 0.02, max: 0.75, step: 0.01,
      onChange: (v) => this.commit((cl) => { cl.chroma_key.similarity = v; }),
    }));
    ckCard.appendChild(this.sliderRow({
      label: 'Smoothness', value: c.chroma_key.smoothness, min: 0, max: 0.5, step: 0.01,
      onChange: (v) => this.commit((cl) => { cl.chroma_key.smoothness = v; }),
    }));
    ckCard.appendChild(this.sliderRow({
      label: 'Spill Suppression', value: c.chroma_key.spill, min: 0, max: 1, step: 0.02,
      onChange: (v) => this.commit((cl) => { cl.chroma_key.spill = v; }),
    }));
    this.body.appendChild(ckCard);

    // Transitions Card
    const trCard = makeCard('TRANSITIONS');
    const makeTrSel = (label, edge, current) => {
      const wrap = document.createElement('div');
      wrap.className = 'field-row';
      const curKind = current ? current.kind : 'none';
      const curDur = current ? current.duration : 0.5;
      wrap.innerHTML = `
        <label>${label}</label>
        <div style="display:grid;grid-template-columns:1fr 72px;gap:6px">
          <select class="ctrl-select">
            ${TRANSITIONS.map((t) => `<option value="${t}" ${curKind === t ? 'selected' : ''}>${t.replace('_', ' ')}</option>`).join('')}
          </select>
          <input class="ctrl-input" type="number" min="0.1" max="3" step="0.1" value="${curDur.toFixed(1)}" aria-label="${label} duration" />
        </div>
      `;
      const updateTr = () => {
        const k = wrap.querySelector('select').value;
        const d = parseFloat(wrap.querySelector('input').value) || 0.5;
        this.commit((cl) => {
          cl[edge === 'in' ? 'transition_in' : 'transition_out'] = k === 'none' ? null : { kind: k, duration: d };
        });
      };
      wrap.querySelector('select').onchange = updateTr;
      wrap.querySelector('input').onchange = updateTr;
      return wrap;
    };
    trCard.appendChild(makeTrSel('Transition In', 'in', c.transition_in));
    trCard.appendChild(makeTrSel('Transition Out', 'out', c.transition_out));
    this.body.appendChild(trCard);

    // Active Effects Stack
    const fxCard = makeCard('VISUAL EFFECTS STACK');
    if (!c.effects || c.effects.length === 0) {
      const p = document.createElement('div');
      p.style.color = 'var(--ink-muted)';
      p.style.fontSize = '11.5px';
      p.textContent = 'No effects attached. Add effects from the FX library on the left rail.';
      fxCard.appendChild(p);
    } else {
      c.effects.forEach((fx, idx) => {
        const box = document.createElement('div');
        box.style.borderTop = idx > 0 ? '1px solid var(--hairline)' : 'none';
        box.style.paddingTop = idx > 0 ? '8px' : '0';
        const head = document.createElement('div');
        head.className = 'toggle-row';
        head.innerHTML = `
          <strong style="font-size:11.5px">${fx.kind.replace('_', ' ')}</strong>
          <button type="button" class="btn-mini">Remove</button>
        `;
        head.querySelector('button').onclick = () => this.commit((cl) => { cl.effects.splice(idx, 1); });
        box.appendChild(head);
        box.appendChild(this.sliderRow({
          label: 'Intensity', value: fx.intensity, min: 0, max: 1, step: 0.02,
          onChange: (v) => this.commit((cl) => { cl.effects[idx].intensity = v; }),
        }));
        fxCard.appendChild(box);
      });
    }
    this.body.appendChild(fxCard);
  }

  renderMotion() {
    const c = this.clip;
    this.body.innerHTML = '';

    const speedCard = makeCard('SPEED & RAMPING');
    speedCard.appendChild(this.sliderRow({
      label: 'Playback Speed', value: c.speed || 1, min: 0.1, max: 8, step: 0.05,
      fmt: (v) => `${v.toFixed(2)}×`,
      onChange: (v) => this.commit((cl) => {
        const srcLen = cl.duration * (cl.speed || 1);
        cl.speed = v;
        cl.duration = Math.max(0.12, srcLen / v);
      }),
    }));

    const revRow = document.createElement('label');
    revRow.className = 'toggle-row';
    revRow.innerHTML = `<span>Reverse Playback</span><input type="checkbox" ${c.reversed ? 'checked' : ''} />`;
    revRow.querySelector('input').onchange = (e) => this.commit((cl) => { cl.reversed = e.target.checked; });
    speedCard.appendChild(revRow);

    const curveGrid = document.createElement('div');
    curveGrid.className = 'speed-curve-grid';
    const curType = c.speed_curve?.type || 'uniform';
    for (const sc of SPEED_CURVES) {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = `curve-btn ${curType === sc.id ? 'active' : ''}`;
      btn.innerHTML = `
        <svg width="48" height="32" viewBox="0 0 48 32" fill="none" stroke="currentColor" stroke-width="1.8" aria-hidden="true">
          <path d="${sc.path}"/>
        </svg>
        <span>${sc.label}</span>
      `;
      btn.onclick = () => this.commit((cl) => { cl.speed_curve = { type: sc.id }; });
      curveGrid.appendChild(btn);
    }
    speedCard.appendChild(curveGrid);
    this.body.appendChild(speedCard);

    // Keyframes Manager Card
    const kfCard = makeCard(`KEYFRAMES (${(c.keyframes || []).length})`);
    if (!c.keyframes || c.keyframes.length === 0) {
      const p = document.createElement('div');
      p.style.fontSize = '11.5px';
      p.style.color = 'var(--ink-muted)';
      p.textContent = 'Click any diamond next to Position, Scale, Rotation, or Opacity in the Frame tab to animate over time.';
      kfCard.appendChild(p);
    } else {
      for (const kf of c.keyframes) {
        const row = document.createElement('div');
        row.className = 'toggle-row';
        row.innerHTML = `
          <span class="mono-val">${kf.time.toFixed(2)}s · ${kf.property} = ${kf.value.toFixed(2)}</span>
          <button type="button" class="btn-mini">Del</button>
        `;
        row.querySelector('button').onclick = () => this.opts.onDeleteKeyframe(c.id, kf.id);
        kfCard.appendChild(row);
      }
    }
    this.body.appendChild(kfCard);
  }

  renderAudio() {
    const c = this.clip;
    const a = c.audio;
    this.body.innerHTML = '';

    const mixCard = makeCard('AUDIO MIXER & MASTERING');
    mixCard.appendChild(this.sliderRow({
      label: 'Volume', value: a.volume, min: 0, max: 2, step: 0.02, kfProp: 'volume',
      fmt: (v) => `${Math.round(v * 100)}%`,
      onChange: (v) => this.commit((cl) => { cl.audio.volume = v; }),
    }));
    mixCard.appendChild(this.sliderRow({
      label: 'Stereo Pan', value: a.pan, min: -1, max: 1, step: 0.05,
      fmt: (v) => v === 0 ? 'Center' : v < 0 ? `L ${Math.round(-v * 100)}` : `R ${Math.round(v * 100)}`,
      onChange: (v) => this.commit((cl) => { cl.audio.pan = v; }),
    }));
    mixCard.appendChild(this.sliderRow({
      label: 'Fade In', value: a.fade_in, min: 0, max: 5, step: 0.05,
      fmt: (v) => `${v.toFixed(2)}s`,
      onChange: (v) => this.commit((cl) => { cl.audio.fade_in = v; }),
    }));
    mixCard.appendChild(this.sliderRow({
      label: 'Fade Out', value: a.fade_out, min: 0, max: 5, step: 0.05,
      fmt: (v) => `${v.toFixed(2)}s`,
      onChange: (v) => this.commit((cl) => { cl.audio.fade_out = v; }),
    }));

    const norm = document.createElement('label');
    norm.className = 'toggle-row';
    norm.innerHTML = `<span>Normalize Loudness (-14 LUFS)</span><input type="checkbox" ${a.normalize_lufs ? 'checked' : ''} />`;
    norm.querySelector('input').onchange = (e) => this.commit((cl) => { cl.audio.normalize_lufs = e.target.checked; });
    mixCard.appendChild(norm);

    mixCard.appendChild(this.sliderRow({
      label: 'Noise Reduction', value: a.denoise, min: 0, max: 1, step: 0.05,
      fmt: (v) => `${Math.round(v * 100)}%`,
      onChange: (v) => this.commit((cl) => { cl.audio.denoise = v; }),
    }));

    const vfx = document.createElement('div');
    vfx.className = 'field-row';
    vfx.innerHTML = `
      <label>Voice Character FX</label>
      <select class="ctrl-select">
        ${['none', 'studio_warm', 'radio', 'echo', 'deep', 'high']
          .map((m) => `<option value="${m}" ${a.voice_fx === m ? 'selected' : ''}>${m.replace('_', ' ')}</option>`).join('')}
      </select>
    `;
    vfx.querySelector('select').onchange = (e) => this.commit((cl) => { cl.audio.voice_fx = e.target.value; });
    mixCard.appendChild(vfx);
    this.body.appendChild(mixCard);

    const eqCard = makeCard('3-BAND EQUALIZER');
    eqCard.appendChild(this.sliderRow({
      label: 'Low (Bass)', value: a.eq_low, min: -12, max: 12, step: 0.5,
      fmt: (v) => `${v > 0 ? '+' : ''}${v.toFixed(1)} dB`,
      onChange: (v) => this.commit((cl) => { cl.audio.eq_low = v; }),
    }));
    eqCard.appendChild(this.sliderRow({
      label: 'Mid (Presence)', value: a.eq_mid, min: -12, max: 12, step: 0.5,
      fmt: (v) => `${v > 0 ? '+' : ''}${v.toFixed(1)} dB`,
      onChange: (v) => this.commit((cl) => { cl.audio.eq_mid = v; }),
    }));
    eqCard.appendChild(this.sliderRow({
      label: 'High (Air)', value: a.eq_high, min: -12, max: 12, step: 0.5,
      fmt: (v) => `${v > 0 ? '+' : ''}${v.toFixed(1)} dB`,
      onChange: (v) => this.commit((cl) => { cl.audio.eq_high = v; }),
    }));
    this.body.appendChild(eqCard);

    const smartCard = makeCard('SMART AUDIO TOOLS');
    const btns = document.createElement('div');
    btns.style.display = 'grid';
    btns.style.gap = '6px';
    btns.innerHTML = `
      <button type="button" class="btn-subtle" data-a="silence">Auto-Cut Silences (Jump Cut)</button>
      ${c.kind === 'video' ? `<button type="button" class="btn-subtle" data-a="detach">Detach Audio to Separate Track</button>` : ''}
      ${c.media_id ? `<button type="button" class="btn-subtle" data-a="beats">Detect Musical Beats → Markers</button>` : ''}
    `;
    btns.querySelector('[data-a="silence"]').onclick = () => this.opts.onAutoSilence(c.id);
    const det = btns.querySelector('[data-a="detach"]');
    if (det) det.onclick = () => this.opts.onDetachAudio(c.id);
    const bts = btns.querySelector('[data-a="beats"]');
    if (bts) bts.onclick = () => this.opts.onDetectBeats(c.media_id);
    smartCard.appendChild(btns);
    this.body.appendChild(smartCard);
  }

  renderTextOrSticker() {
    const c = this.clip;
    this.body.innerHTML = '';
    if (c.text) {
      const tc = c.text;
      const card = makeCard('TYPOGRAPHY & CAPTIONS');
      const ta = document.createElement('textarea');
      ta.className = 'ctrl-textarea';
      ta.value = tc.content;
      ta.setAttribute('aria-label', 'Title text content');
      ta.onchange = () => this.commit((cl) => {
        cl.text.content = ta.value;
        cl.name = ta.value.split('\n')[0].slice(0, 28) || 'Title';
      });
      card.appendChild(ta);

      const fontRow = document.createElement('div');
      fontRow.className = 'field-row';
      fontRow.innerHTML = `
        <label>Typeface</label>
        <select class="ctrl-select">
          ${['Liberation Serif', 'DejaVu Serif', 'Adwaita Sans', 'Noto Sans', 'Hack', 'Adwaita Mono']
            .map((f) => `<option value="${f}" ${tc.font_family === f ? 'selected' : ''}>${f}</option>`).join('')}
        </select>
      `;
      fontRow.querySelector('select').onchange = (e) => this.commit((cl) => { cl.text.font_family = e.target.value; });
      card.appendChild(fontRow);

      card.appendChild(this.sliderRow({
        label: 'Font Size', value: tc.font_size, min: 18, max: 180, step: 2,
        fmt: (v) => `${Math.round(v)} px`,
        onChange: (v) => this.commit((cl) => { cl.text.font_size = v; }),
      }));

      const colRow = document.createElement('div');
      colRow.className = 'toggle-row';
      colRow.innerHTML = `
        <span>Ink / Stroke</span>
        <div style="display:flex;gap:8px;align-items:center">
          <input type="color" data-c="fill" value="${tc.color || '#f2ece3'}" aria-label="Text color" />
          <input type="color" data-c="stroke" value="${tc.stroke_color || '#0d0c0b'}" aria-label="Stroke color" />
        </div>
      `;
      colRow.querySelector('[data-c="fill"]').onchange = (e) => this.commit((cl) => { cl.text.color = e.target.value; });
      colRow.querySelector('[data-c="stroke"]').onchange = (e) => this.commit((cl) => { cl.text.stroke_color = e.target.value; });
      card.appendChild(colRow);

      card.appendChild(this.sliderRow({
        label: 'Stroke Width', value: tc.stroke_width || 0, min: 0, max: 10, step: 0.5,
        fmt: (v) => `${v.toFixed(1)} px`,
        onChange: (v) => this.commit((cl) => { cl.text.stroke_width = v; }),
      }));

      const anims = ['none', 'fade', 'slide_up', 'slide_down', 'pop_spring', 'typewriter', 'blur_reveal'];
      const animRow = document.createElement('div');
      animRow.className = 'field-grid-2';
      animRow.innerHTML = `
        <div class="field-row">
          <label>Enter Motion</label>
          <select class="ctrl-select" data-a="in">
            ${anims.map((a) => `<option value="${a}" ${tc.animation_in === a ? 'selected' : ''}>${a.replace('_', ' ')}</option>`).join('')}
          </select>
        </div>
        <div class="field-row">
          <label>Exit Motion</label>
          <select class="ctrl-select" data-a="out">
            ${anims.map((a) => `<option value="${a}" ${tc.animation_out === a ? 'selected' : ''}>${a.replace('_', ' ')}</option>`).join('')}
          </select>
        </div>
      `;
      animRow.querySelector('[data-a="in"]').onchange = (e) => this.commit((cl) => { cl.text.animation_in = e.target.value; });
      animRow.querySelector('[data-a="out"]').onchange = (e) => this.commit((cl) => { cl.text.animation_out = e.target.value; });
      card.appendChild(animRow);
      this.body.appendChild(card);
    } else if (c.sticker) {
      const sc = c.sticker;
      const card = makeCard('VECTOR GRAPHIC OVERLAY');
      const lbl = document.createElement('input');
      lbl.className = 'ctrl-input';
      lbl.placeholder = 'Overlay label text';
      lbl.value = sc.label || '';
      lbl.onchange = () => this.commit((cl) => { cl.sticker.label = lbl.value; });
      card.appendChild(lbl);

      const cp = document.createElement('div');
      cp.className = 'toggle-row';
      cp.innerHTML = `<span>Accent Color</span><input type="color" value="${sc.primary_color || '#e08a3c'}" />`;
      cp.querySelector('input').onchange = (e) => this.commit((cl) => { cl.sticker.primary_color = e.target.value; });
      card.appendChild(cp);
      this.body.appendChild(card);
    } else {
      this.body.innerHTML = `<div class="insp-empty">Selected clip is not a Text or Graphic layer. Add titles from the Text library on the left rail.</div>`;
    }
  }
}

function makeCard(title, actionText = null, onAction = null) {
  const card = document.createElement('div');
  card.className = 'insp-card';
  const head = document.createElement('div');
  head.className = 'insp-card-head';
  head.innerHTML = `<span>${title}</span>`;
  if (actionText && onAction) {
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.className = 'btn-mini';
    btn.textContent = actionText;
    btn.onclick = onAction;
    head.appendChild(btn);
  }
  card.appendChild(head);
  return card;
}

function applyPresetLocally(col, preset) {
  Object.assign(col, {
    exposure: 0, brightness: 0, contrast: 1, saturation: 1, vibrance: 0,
    temperature: 0, tint: 0, highlights: 0, shadows: 0, gamma: 1, sharpen: 0, vignette: 0, grain: 0,
  });
  const presets = {
    kodak_2383: { contrast: 1.16, saturation: 1.12, temperature: 0.16, shadows: -0.08, highlights: 0.06, vignette: 0.24, grain: 0.14 },
    fuji_eterna: { contrast: 0.94, saturation: 0.86, temperature: -0.06, tint: 0.08, gamma: 1.06, grain: 0.12 },
    nocturne_teal_orange: { contrast: 1.24, saturation: 1.18, temperature: -0.14, highlights: 0.18, shadows: -0.16, vignette: 0.32 },
    bleach_bypass: { contrast: 1.38, saturation: 0.42, exposure: -0.08, sharpen: 0.45, grain: 0.22 },
    warm_16mm: { contrast: 1.08, saturation: 0.96, temperature: 0.28, tint: 0.05, vignette: 0.35, grain: 0.34 },
    monochrome_trix: { saturation: 0, contrast: 1.34, gamma: 0.96, vignette: 0.28, grain: 0.28 },
    pastel_kyoto: { exposure: 0.12, contrast: 0.9, saturation: 0.82, temperature: 0.09, tint: -0.06, highlights: 0.12 },
    cyber_dusk: { contrast: 1.28, saturation: 1.32, temperature: -0.24, tint: -0.18, vignette: 0.3 },
  };
  if (presets[preset]) Object.assign(col, presets[preset]);
}
