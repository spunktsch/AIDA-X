(() => {
  "use strict";

  // Trademark-free AIDA-X & generic studio capture presets (per PRODUCT.md)
  const MODELS = [
    { file: "tw40_california_clean.json", inputSize: 3, tag: "2-PARAM" },
    { file: "uk_crunch_80s_cond1.json", inputSize: 2, tag: "1-PARAM" },
    { file: "chime_class_a_30w_snap.json", inputSize: 1, tag: "SNAPSHOT" },
    { file: "modern_highgain_lead_cond2.json", inputSize: 3, tag: "2-PARAM" }
  ];

  const CABS = [
    { file: "V30-P2-audix-i5.wav" },
    { file: "2x12-british-dynamic57.wav" },
    { file: "4x12-tight-ribbon121.flac" },
    { file: "1x12-studio-openback.wav" }
  ];

  const KNOB_SPECS = {
    input:    { min: -12, max: 12, def: 0,    step: 0.1,  unit: "dB", scale: "0..10" },
    param1:   { min: 0,   max: 1,  def: 0.46, step: 0.01, unit: "",   scale: "ticks", cond: 2 },
    param2:   { min: 0,   max: 1,  def: 0.52, step: 0.01, unit: "",   scale: "ticks", cond: 3 },
    bass:     { min: -8,  max: 8,  def: 0,    step: 0.1,  unit: "dB", scale: "zero" },
    mid:      { min: -8,  max: 8,  def: 0,    step: 0.1,  unit: "dB", scale: "zero" },
    treble:   { min: -8,  max: 8,  def: 0,    step: 0.1,  unit: "dB", scale: "zero" },
    depth:    { min: -8,  max: 8,  def: 0,    step: 0.1,  unit: "dB", scale: "ticks" },
    presence: { min: -8,  max: 8,  def: 0.4,  step: 0.1,  unit: "dB", scale: "ticks" },
    output:   { min: -15, max: 15, def: 0,    step: 0.1,  unit: "dB", scale: "0..10" }
  };

  const state = {
    modelIndex: 0,
    cabIndex: 0,
    globalBypass: false,
    netBypass: false,
    eqBypass: false,
    cabBypass: false,
    dcBlocker: true,
    eqPos: "POST",
    mType: "PEAK",
    diLive: false,
    knobs: {
      input: 0.0,
      param1: 0.46,
      param2: 0.52,
      bass: 0.0,
      mid: 0.0,
      treble: 0.0,
      depth: 0.0,
      presence: 0.4,
      output: 0.0
    },
    trims: {
      bfreq: 305,
      mfreq: 750,
      midq: 0.707,
      tfreq: 2000,
      alias: 66.2
    },
    inColor: "green",
    outColor: "green"
  };

  const stageEl = document.getElementById("plugin-stage");
  const modelSelect = document.getElementById("model-select");
  const cabSelect = document.getElementById("cab-select");
  const modelFileInput = document.getElementById("model-file-input");
  const cabFileInput = document.getElementById("cab-file-input");
  const SVG_NS = "http://www.w3.org/2000/svg";

  function clamp(v, lo, hi) {
    return Math.min(hi, Math.max(lo, v));
  }

  function meterColorWithHysteresis(db, prev) {
    if (db >= 0.0) return "red";
    if (prev === "red") return db >= -3.0 ? "red" : (db >= -6.0 ? "yellow" : "green");
    if (db >= -3.0) return "yellow";
    if (prev === "yellow") return db >= -6.0 ? "yellow" : "green";
    return "green";
  }

  function normalizedMeter(db) {
    if (db <= -60) return 0;
    return clamp((db + 60) / 66, 0, 1);
  }

  // Vector stroke paths for silkscreened dial numerals ('0', '5', '10') — crisp at all scales without <text> floor warnings
  function appendSilkscreenNumber(svg, label, cx, cy) {
    const g = document.createElementNS(SVG_NS, "g");
    g.setAttribute("transform", `translate(${cx.toFixed(2)}, ${cy.toFixed(2)})`);
    const p = document.createElementNS(SVG_NS, "path");
    p.setAttribute("class", "knob-num-glyph");
    if (label === "0") {
      p.setAttribute("d", "M0 -2.6 C1.6 -2.6 2.1 -1.5 2.1 0 C2.1 1.5 1.6 2.6 0 2.6 C-1.6 2.6 -2.1 1.5 -2.1 0 C-2.1 -1.5 -1.6 -2.6 0 -2.6 Z");
    } else if (label === "5") {
      p.setAttribute("d", "M1.8 -2.5 H-1.5 L-1.7 -0.3 H0.5 C1.6 -0.3 2.0 0.3 2.0 1.1 C2.0 2.0 1.3 2.6 0.1 2.6 C-0.9 2.6 -1.6 2.2 -1.9 1.6");
    } else if (label === "10") {
      p.setAttribute("d", "M-2.7 -1.6 L-1.7 -2.5 V2.5 M1.8 -2.5 C3.1 -2.5 3.6 -1.5 3.6 0 C3.6 1.5 3.1 2.5 1.8 2.5 C0.5 2.5 0.0 1.5 0.0 0 C0.0 -1.5 0.5 -2.5 1.8 -2.5 Z");
    }
    g.appendChild(p);
    svg.appendChild(g);
  }

  // Build authentic scalloped 12-flute cream-ivory (#ECEBE6) rotary knob + painted silkscreen scale
  function mountKnobHardware(el, knobId) {
    const spec = KNOB_SPECS[knobId];
    const stage = el.querySelector(".knob-dial-stage");
    stage.innerHTML = "";

    // 1. Fixed silkscreened bronze-faceplate scale SVG
    const scaleSvg = document.createElementNS(SVG_NS, "svg");
    scaleSvg.setAttribute("viewBox", "0 0 92 92");
    scaleSvg.setAttribute("class", "knob-scale-svg");
    scaleSvg.setAttribute("aria-hidden", "true");

    for (let i = 0; i <= 10; i++) {
      const norm = i / 10;
      const deg = -135 + norm * 270;
      const rad = ((deg - 90) * Math.PI) / 180;
      const isMajor = i % 5 === 0;
      const rInner = 33.0;
      const rOuter = isMajor ? 38.8 : 36.6;
      const line = document.createElementNS(SVG_NS, "line");
      line.setAttribute("x1", (46 + Math.cos(rad) * rInner).toFixed(2));
      line.setAttribute("y1", (46 + Math.sin(rad) * rInner).toFixed(2));
      line.setAttribute("x2", (46 + Math.cos(rad) * rOuter).toFixed(2));
      line.setAttribute("y2", (46 + Math.sin(rad) * rOuter).toFixed(2));
      line.setAttribute("class", isMajor ? "knob-tick-major" : "knob-tick-minor");
      scaleSvg.appendChild(line);

      if (spec.scale === "0..10" && (i === 0 || i === 5 || i === 10)) {
        const rNum = i === 5 ? 43.2 : 43.6;
        appendSilkscreenNumber(
          scaleSvg,
          String(i),
          46 + Math.cos(rad) * rNum,
          46 + Math.sin(rad) * rNum
        );
      } else if (spec.scale === "zero" && i === 5) {
        appendSilkscreenNumber(scaleSvg, "0", 46, 3.2);
      }
    }
    stage.appendChild(scaleSvg);

    // 2. Scalloped 12-flute cream-ivory Bakelite rotor SVG
    const wrap = document.createElement("div");
    wrap.className = "knob-body-wrap";

    const knobSvg = document.createElementNS(SVG_NS, "svg");
    knobSvg.setAttribute("viewBox", "0 0 64 64");
    knobSvg.setAttribute("class", "knob-flute-svg");
    knobSvg.setAttribute("aria-hidden", "true");

    const defs = document.createElementNS(SVG_NS, "defs");
    const gradSkirt = document.createElementNS(SVG_NS, "linearGradient");
    gradSkirt.setAttribute("id", `kskirt-${knobId}`);
    gradSkirt.setAttribute("x1", "18%");
    gradSkirt.setAttribute("y1", "12%");
    gradSkirt.setAttribute("x2", "84%");
    gradSkirt.setAttribute("y2", "88%");
    gradSkirt.innerHTML = `
      <stop offset="0%" stop-color="#f5f2e9"/>
      <stop offset="48%" stop-color="#e3decb"/>
      <stop offset="85%" stop-color="#b9b19c"/>
      <stop offset="100%" stop-color="#8b8370"/>
    `;
    const gradCap = document.createElementNS(SVG_NS, "radialGradient");
    gradCap.setAttribute("id", `kcap-${knobId}`);
    gradCap.setAttribute("cx", "36%");
    gradCap.setAttribute("cy", "30%");
    gradCap.setAttribute("r", "68%");
    gradCap.innerHTML = `
      <stop offset="0%" stop-color="#faf8f1"/>
      <stop offset="58%" stop-color="#ecebe6"/>
      <stop offset="100%" stop-color="#c5beaa"/>
    `;
    defs.appendChild(gradSkirt);
    defs.appendChild(gradCap);
    knobSvg.appendChild(defs);

    // Dark anodized base collar ring
    const baseCollar = document.createElementNS(SVG_NS, "circle");
    baseCollar.setAttribute("cx", "32");
    baseCollar.setAttribute("cy", "32");
    baseCollar.setAttribute("r", "30.2");
    baseCollar.setAttribute("fill", "#17130d");
    baseCollar.setAttribute("stroke", "#3c3425");
    baseCollar.setAttribute("stroke-width", "0.9");
    knobSvg.appendChild(baseCollar);

    // Smooth 12-scallop fluted outer contour: r(theta) = 27.1 + 1.55 * cos(12 * theta)
    const pts = [];
    const steps = 144;
    for (let s = 0; s < steps; s++) {
      const th = (s / steps) * Math.PI * 2;
      const r = 26.9 + 1.55 * Math.cos(12 * th);
      const x = 32 + Math.cos(th) * r;
      const y = 32 + Math.sin(th) * r;
      pts.push(`${s === 0 ? "M" : "L"}${x.toFixed(2)} ${y.toFixed(2)}`);
    }
    pts.push("Z");

    const scallopedSkirt = document.createElementNS(SVG_NS, "path");
    scallopedSkirt.setAttribute("d", pts.join(" "));
    scallopedSkirt.setAttribute("class", "knob-skirt-fill");
    scallopedSkirt.setAttribute("fill", `url(#kskirt-${knobId})`);
    scallopedSkirt.setAttribute("stroke", "#7e7765");
    scallopedSkirt.setAttribute("stroke-width", "0.9");
    knobSvg.appendChild(scallopedSkirt);

    // 12 crisp radial flute valley lines between scallops
    for (let f = 0; f < 12; f++) {
      const th = ((f + 0.5) / 12) * Math.PI * 2;
      const fl = document.createElementNS(SVG_NS, "line");
      fl.setAttribute("x1", (32 + Math.cos(th) * 20.2).toFixed(2));
      fl.setAttribute("y1", (32 + Math.sin(th) * 20.2).toFixed(2));
      fl.setAttribute("x2", (32 + Math.cos(th) * 25.2).toFixed(2));
      fl.setAttribute("y2", (32 + Math.sin(th) * 25.2).toFixed(2));
      fl.setAttribute("stroke", "rgba(78, 70, 54, 0.52)");
      fl.setAttribute("stroke-width", "1.15");
      fl.setAttribute("stroke-linecap", "round");
      knobSvg.appendChild(fl);
    }

    // Raised inner cream-ivory dome cap
    const topCap = document.createElementNS(SVG_NS, "circle");
    topCap.setAttribute("cx", "32");
    topCap.setAttribute("cy", "32");
    topCap.setAttribute("r", "19.8");
    topCap.setAttribute("class", "knob-cap-fill");
    topCap.setAttribute("fill", `url(#kcap-${knobId})`);
    topCap.setAttribute("stroke", "#d5cebc");
    topCap.setAttribute("stroke-width", "0.85");
    knobSvg.appendChild(topCap);

    // Inlaid dark pointer channel from outer ridge into dome
    const pointer = document.createElementNS(SVG_NS, "rect");
    pointer.setAttribute("x", "30.7");
    pointer.setAttribute("y", "4.4");
    pointer.setAttribute("width", "2.6");
    pointer.setAttribute("height", "19.5");
    pointer.setAttribute("rx", "1.2");
    pointer.setAttribute("fill", "#1a1610");
    knobSvg.appendChild(pointer);

    wrap.appendChild(knobSvg);
    stage.appendChild(wrap);
  }

  // Build dimensional 3D hex-nut chrome bat toggle SVG inside .sw-hw
  function mountBatSwitches() {
    document.querySelectorAll(".bat-switch").forEach((btn, idx) => {
      const mount = btn.querySelector(".sw-hw");
      mount.innerHTML = `
        <svg class="sw-svg" viewBox="0 0 44 48" aria-hidden="true">
          <defs>
            <linearGradient id="sw-washer-${idx}" x1="15%" y1="10%" x2="85%" y2="90%">
              <stop offset="0%" stop-color="#e3e0d6"/>
              <stop offset="50%" stop-color="#8c887d"/>
              <stop offset="100%" stop-color="#3c3932"/>
            </linearGradient>
            <linearGradient id="sw-hex-${idx}" x1="20%" y1="12%" x2="80%" y2="88%">
              <stop offset="0%" stop-color="#f5f3ec"/>
              <stop offset="45%" stop-color="#a8a397"/>
              <stop offset="100%" stop-color="#4b473f"/>
            </linearGradient>
            <linearGradient id="sw-bat-${idx}" x1="0%" y1="0%" x2="100%" y2="0%">
              <stop offset="0%" stop-color="#6e6a60"/>
              <stop offset="36%" stop-color="#ffffff"/>
              <stop offset="68%" stop-color="#c6c1b4"/>
              <stop offset="100%" stop-color="#48453d"/>
            </linearGradient>
          </defs>
          <circle cx="22" cy="25.8" r="17.2" fill="rgba(0,0,0,0.62)"/>
          <circle cx="22" cy="24" r="16.8" fill="url(#sw-washer-${idx})" stroke="#524e45" stroke-width="0.9"/>
          <polygon points="22,9.2 34.8,16.6 34.8,31.4 22,38.8 9.2,31.4 9.2,16.6" fill="url(#sw-hex-${idx})" stroke="#2d2a23" stroke-width="1.0" stroke-linejoin="round"/>
          <polygon points="22,11.2 33.0,17.6 33.0,30.4 22,36.8 11.0,30.4 11.0,17.6" fill="none" stroke="rgba(255,255,255,0.35)" stroke-width="0.7"/>
          <circle cx="22" cy="24" r="8.2" fill="#15130f" stroke="#5b574d" stroke-width="0.9"/>
          <ellipse class="sw-throw-shadow" cx="23.5" cy="18.5" rx="4.6" ry="7.5" fill="rgba(0,0,0,0.52)"/>
          <g class="sw-lever-group">
            <path d="M19.2 24.5 L17.3 9.5 C17.1 6.7 19.3 4.6 22.0 4.6 C24.7 4.6 26.9 6.7 26.7 9.5 L24.8 24.5 C24.6 26.2 23.4 27.2 22.0 27.2 C20.6 27.2 19.4 26.2 19.2 24.5 Z" fill="url(#sw-bat-${idx})" stroke="#3c3932" stroke-width="0.75"/>
            <ellipse cx="21.2" cy="8.4" rx="2.1" ry="1.4" fill="rgba(255,255,255,0.82)"/>
          </g>
        </svg>
      `;
    });
  }

  // Build 12-segment dual L/R stereo meter bars
  function mountDualMeters(containerId) {
    const el = document.getElementById(containerId);
    el.innerHTML = "";
    for (let ch = 0; ch < 2; ch++) {
      const row = document.createElement("span");
      row.className = "meter-ch-row";
      for (let s = 0; s < 12; s++) {
        const seg = document.createElement("span");
        seg.className = "meter-seg";
        seg.dataset.segIndex = String(s);
        seg.dataset.ch = String(ch);
        seg.dataset.zone = s >= 11 ? "red" : (s >= 9 ? "yellow" : "green");
        row.appendChild(seg);
      }
      el.appendChild(row);
    }
  }

  function paintDualMeter(containerId, normLevel) {
    const litCountL = Math.round(normLevel * 12);
    const litCountR = Math.max(0, Math.min(12, Math.round(normLevel * 12 - (normLevel > 0.15 ? 0.35 : 0))));
    document.querySelectorAll(`#${containerId} .meter-seg`).forEach((seg) => {
      const idx = Number(seg.dataset.segIndex);
      const ch = Number(seg.dataset.ch);
      const threshold = ch === 0 ? litCountL : litCountR;
      seg.dataset.lit = idx < threshold ? "true" : "false";
    });
  }

  function formatKnobValue(id, val, locked) {
    if (locked) return "LOCKED";
    const spec = KNOB_SPECS[id];
    if (spec.unit === "dB") {
      const sign = val > 0.04 ? "+" : "";
      return `${sign}${val.toFixed(1)} dB`;
    }
    return val.toFixed(2);
  }

  function isKnobLocked(id) {
    const spec = KNOB_SPECS[id];
    if (!spec.cond) return false;
    const currentModel = MODELS[state.modelIndex] || MODELS[0];
    return currentModel.inputSize < spec.cond;
  }

  function renderKnobs() {
    document.querySelectorAll(".amp-knob").forEach((el) => {
      const id = el.dataset.knob;
      const spec = KNOB_SPECS[id];
      const val = state.knobs[id];
      const norm = (val - spec.min) / (spec.max - spec.min);
      const angle = -135 + norm * 270;
      const locked = isKnobLocked(id);

      el.dataset.locked = locked ? "true" : "false";
      el.setAttribute("aria-disabled", locked ? "true" : "false");
      el.setAttribute("aria-valuenow", val.toFixed(2));
      const textVal = formatKnobValue(id, val, locked);
      el.setAttribute("aria-valuetext", textVal);

      const rotor = el.querySelector(".knob-flute-svg");
      if (rotor) rotor.style.setProperty("--angle", `${angle.toFixed(1)}deg`);

      const readout = el.querySelector(".knob-readout");
      if (readout) readout.textContent = textVal;
    });
  }

  function renderSwitchesAndChain() {
    stageEl.dataset.bypassed = state.globalBypass ? "true" : "false";

    const swPower = document.getElementById("sw-power-on");
    swPower.dataset.pos = state.globalBypass ? "down" : "up";
    swPower.setAttribute("aria-checked", state.globalBypass ? "false" : "true");
    swPower.querySelector('[data-pole="top"]').classList.toggle("sw-pole--active", !state.globalBypass);
    swPower.querySelector('[data-pole="bot"]').classList.toggle("sw-pole--active", state.globalBypass);

    const swEqPos = document.getElementById("sw-pre-post");
    const isPre = state.eqPos === "PRE";
    swEqPos.dataset.pos = isPre ? "up" : "down";
    swEqPos.setAttribute("aria-checked", isPre ? "true" : "false");
    swEqPos.querySelector('[data-pole="top"]').classList.toggle("sw-pole--active", isPre);
    swEqPos.querySelector('[data-pole="bot"]').classList.toggle("sw-pole--active", !isPre);

    const swMType = document.getElementById("sw-peak-bp");
    const isPeak = state.mType === "PEAK";
    swMType.dataset.pos = isPeak ? "up" : "down";
    swMType.setAttribute("aria-checked", isPeak ? "true" : "false");
    swMType.querySelector('[data-pole="top"]').classList.toggle("sw-pole--active", isPeak);
    swMType.querySelector('[data-pole="bot"]').classList.toggle("sw-pole--active", !isPeak);

    const btnNeural = document.getElementById("node-neural-amp");
    btnNeural.setAttribute("aria-pressed", (!state.netBypass && !state.globalBypass) ? "true" : "false");

    const btnEq = document.getElementById("node-tone-eq");
    btnEq.setAttribute("aria-pressed", (!state.eqBypass && !state.globalBypass) ? "true" : "false");
    document.getElementById("node-tone-eq-label").textContent =
      state.eqPos === "PRE" ? "TONE EQ · PRE" : "TONE EQ";

    const btnCab = document.getElementById("node-cab-ir");
    btnCab.setAttribute("aria-pressed", (!state.cabBypass && !state.globalBypass) ? "true" : "false");

    const ftEq = document.getElementById("ft-eq-toggle");
    ftEq.setAttribute("aria-pressed", !state.eqBypass ? "true" : "false");

    const ftDc = document.getElementById("ft-dc-toggle");
    ftDc.setAttribute("aria-pressed", state.dcBlocker ? "true" : "false");
  }

  function renderTrims() {
    document.getElementById("val-bfreq").textContent = `${Math.round(state.trims.bfreq)} Hz`;
    document.getElementById("val-mfreq").textContent = `${Math.round(state.trims.mfreq)} Hz`;
    document.getElementById("val-midq").textContent = state.trims.midq.toFixed(2);
    document.getElementById("val-tfreq").textContent = `${Math.round(state.trims.tfreq)} Hz`;
    document.getElementById("val-alias").textContent =
      state.trims.alias <= 0.05 ? "Off" : `${state.trims.alias.toFixed(0)}%`;
  }

  function updateMeters(pulseOffsetDb = 0) {
    const inDb = clamp(-12.4 + state.knobs.input * 0.85 + pulseOffsetDb, -60, 6);
    let gainDelta = 0;
    if (!state.globalBypass) {
      if (!state.eqBypass) {
        gainDelta += (state.knobs.bass + state.knobs.mid + state.knobs.treble) * 0.22;
      }
      gainDelta += (state.knobs.depth + state.knobs.presence) * 0.16 + state.knobs.output;
    }
    const outDb = state.globalBypass
      ? inDb
      : clamp(inDb + 1.2 + gainDelta, -60, 6);

    state.inColor = meterColorWithHysteresis(inDb, state.inColor);
    state.outColor = meterColorWithHysteresis(outDb, state.outColor);

    const colorHex = {
      green: "var(--meter-green)",
      yellow: "var(--meter-yellow)",
      red: "var(--meter-red)"
    };

    document.getElementById("in-meter-db").textContent =
      inDb <= -60 ? "-inf dB" : `${inDb > 0 ? "+" : ""}${inDb.toFixed(1)} dB`;
    document.getElementById("out-meter-db").textContent =
      outDb <= -60 ? "-inf dB" : `${outDb > 0 ? "+" : ""}${outDb.toFixed(1)} dB`;

    paintDualMeter("in-meter-bars", normalizedMeter(inDb));
    paintDualMeter("out-meter-bars", normalizedMeter(outDb));

    document.getElementById("in-meter-led").style.background = colorHex[state.inColor];
    document.getElementById("out-meter-led").style.background = colorHex[state.outColor];
  }

  function populateSelects() {
    modelSelect.innerHTML = "";
    MODELS.forEach((m, idx) => {
      const opt = document.createElement("option");
      opt.value = String(idx);
      opt.textContent = m.file;
      if (idx === state.modelIndex) opt.selected = true;
      modelSelect.appendChild(opt);
    });

    cabSelect.innerHTML = "";
    CABS.forEach((c, idx) => {
      const opt = document.createElement("option");
      opt.value = String(idx);
      opt.textContent = c.file;
      if (idx === state.cabIndex) opt.selected = true;
      cabSelect.appendChild(opt);
    });
  }

  function renderAll() {
    renderKnobs();
    renderSwitchesAndChain();
    renderTrims();
    updateMeters(0);
  }

  mountBatSwitches();
  mountDualMeters("in-meter-bars");
  mountDualMeters("out-meter-bars");

  document.querySelectorAll(".amp-knob").forEach((el) => {
    const id = el.dataset.knob;
    const spec = KNOB_SPECS[id];
    mountKnobHardware(el, id);

    let startY = 0;
    let startVal = 0;

    el.addEventListener("pointerdown", (e) => {
      if (isKnobLocked(id)) return;
      e.preventDefault();
      el.setPointerCapture(e.pointerId);
      startY = e.clientY;
      startVal = state.knobs[id];
      el.dataset.dragging = "true";
    });

    el.addEventListener("pointermove", (e) => {
      if (el.dataset.dragging !== "true") return;
      const dy = startY - e.clientY;
      const sensitivity = e.shiftKey ? 0.2 : 1.0;
      const span = spec.max - spec.min;
      const next = clamp(startVal + (dy / 130) * span * sensitivity, spec.min, spec.max);
      state.knobs[id] = Math.round(next / spec.step) * spec.step;
      renderKnobs();
      updateMeters(0);
    });

    const endDrag = () => {
      el.dataset.dragging = "false";
    };
    el.addEventListener("pointerup", endDrag);
    el.addEventListener("pointercancel", endDrag);

    el.addEventListener("dblclick", () => {
      if (isKnobLocked(id)) return;
      state.knobs[id] = spec.def;
      renderKnobs();
      updateMeters(0);
    });

    el.addEventListener("wheel", (e) => {
      if (isKnobLocked(id)) return;
      e.preventDefault();
      const dir = e.deltaY < 0 ? 1 : -1;
      const mult = e.shiftKey ? 1 : 4;
      state.knobs[id] = clamp(state.knobs[id] + dir * spec.step * mult, spec.min, spec.max);
      renderKnobs();
      updateMeters(0);
    }, { passive: false });

    el.addEventListener("keydown", (e) => {
      if (isKnobLocked(id)) return;
      if (e.key === "ArrowUp" || e.key === "ArrowRight") {
        e.preventDefault();
        state.knobs[id] = clamp(state.knobs[id] + spec.step * 2, spec.min, spec.max);
      } else if (e.key === "ArrowDown" || e.key === "ArrowLeft") {
        e.preventDefault();
        state.knobs[id] = clamp(state.knobs[id] - spec.step * 2, spec.min, spec.max);
      } else if (e.key === "Home") {
        e.preventDefault();
        state.knobs[id] = spec.min;
      } else if (e.key === "End") {
        e.preventDefault();
        state.knobs[id] = spec.max;
      } else {
        return;
      }
      renderKnobs();
      updateMeters(0);
    });
  });

  document.getElementById("sw-power-on").addEventListener("click", () => {
    state.globalBypass = !state.globalBypass;
    renderAll();
  });

  document.getElementById("sw-pre-post").addEventListener("click", () => {
    state.eqPos = state.eqPos === "POST" ? "PRE" : "POST";
    renderSwitchesAndChain();
  });

  document.getElementById("sw-peak-bp").addEventListener("click", () => {
    state.mType = state.mType === "PEAK" ? "BANDPASS" : "PEAK";
    renderSwitchesAndChain();
  });

  document.getElementById("node-neural-amp").addEventListener("click", () => {
    state.netBypass = !state.netBypass;
    renderSwitchesAndChain();
  });

  document.getElementById("node-tone-eq").addEventListener("click", () => {
    state.eqBypass = !state.eqBypass;
    renderAll();
  });

  document.getElementById("node-cab-ir").addEventListener("click", () => {
    state.cabBypass = !state.cabBypass;
    renderSwitchesAndChain();
  });

  modelSelect.addEventListener("change", () => {
    state.modelIndex = Number(modelSelect.value) || 0;
    renderKnobs();
  });

  document.getElementById("model-next-btn").addEventListener("click", () => {
    state.modelIndex = (state.modelIndex + 1) % MODELS.length;
    modelSelect.value = String(state.modelIndex);
    renderKnobs();
  });

  document.getElementById("model-load-btn").addEventListener("click", () => {
    modelFileInput.click();
  });

  modelFileInput.addEventListener("change", () => {
    const f = modelFileInput.files && modelFileInput.files[0];
    if (!f) return;
    const guessedSize = /cond2|2param/i.test(f.name) ? 3 : (/cond1|1param/i.test(f.name) ? 2 : 1);
    MODELS.push({
      file: f.name,
      inputSize: guessedSize,
      tag: guessedSize === 3 ? "2-PARAM" : (guessedSize === 2 ? "1-PARAM" : "SNAPSHOT")
    });
    state.modelIndex = MODELS.length - 1;
    populateSelects();
    renderKnobs();
  });

  cabSelect.addEventListener("change", () => {
    state.cabIndex = Number(cabSelect.value) || 0;
  });

  document.getElementById("cab-prev-btn").addEventListener("click", () => {
    state.cabIndex = (state.cabIndex - 1 + CABS.length) % CABS.length;
    cabSelect.value = String(state.cabIndex);
  });

  document.getElementById("cab-next-btn").addEventListener("click", () => {
    state.cabIndex = (state.cabIndex + 1) % CABS.length;
    cabSelect.value = String(state.cabIndex);
  });

  cabFileInput.addEventListener("change", () => {
    const f = cabFileInput.files && cabFileInput.files[0];
    if (!f) return;
    CABS.push({ file: f.name });
    state.cabIndex = CABS.length - 1;
    populateSelects();
  });

  document.getElementById("ft-eq-toggle").addEventListener("click", () => {
    state.eqBypass = !state.eqBypass;
    renderAll();
  });

  document.getElementById("ft-dc-toggle").addEventListener("click", () => {
    state.dcBlocker = !state.dcBlocker;
    renderSwitchesAndChain();
  });

  ["bfreq", "mfreq", "midq", "tfreq", "alias"].forEach((key) => {
    const input = document.getElementById(`trim-${key}`);
    input.addEventListener("input", () => {
      state.trims[key] = Number(input.value);
      renderTrims();
    });
  });

  document.getElementById("reset-all-btn").addEventListener("click", () => {
    Object.keys(KNOB_SPECS).forEach((k) => {
      state.knobs[k] = KNOB_SPECS[k].def;
    });
    state.globalBypass = false;
    state.netBypass = false;
    state.eqBypass = false;
    state.cabBypass = false;
    state.dcBlocker = true;
    state.eqPos = "POST";
    state.mType = "PEAK";
    state.trims = { bfreq: 305, mfreq: 750, midq: 0.707, tfreq: 2000, alias: 66.2 };
    document.getElementById("trim-bfreq").value = "305";
    document.getElementById("trim-mfreq").value = "750";
    document.getElementById("trim-midq").value = "0.707";
    document.getElementById("trim-tfreq").value = "2000";
    document.getElementById("trim-alias").value = "66.2";
    renderAll();
  });

  const diBtn = document.getElementById("di-trigger-btn");
  let rafId = 0;
  function tickDi(ts) {
    if (!state.diLive) return;
    const t = ts * 0.004;
    const env = Math.sin(t) * 4.5 + Math.sin(t * 2.7) * 2.4 + Math.cos(t * 6.1) * 1.3;
    updateMeters(env);
    rafId = requestAnimationFrame(tickDi);
  }

  diBtn.addEventListener("click", () => {
    state.diLive = !state.diLive;
    diBtn.setAttribute("aria-pressed", state.diLive ? "true" : "false");
    if (state.diLive) {
      rafId = requestAnimationFrame(tickDi);
    } else {
      cancelAnimationFrame(rafId);
      updateMeters(0);
    }
  });

  populateSelects();
  renderAll();
})();
