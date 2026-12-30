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

    // 2. Photorealistic 64-frame world-space-lit 7-fluted cream Bakelite filmstrip sprite
    const wrap = document.createElement("div");
    wrap.className = "knob-body-wrap";

    const knobSprite = document.createElement("span");
    knobSprite.className = "knob-plate-sprite";
    knobSprite.setAttribute("aria-hidden", "true");

    wrap.appendChild(knobSprite);
    stage.appendChild(wrap);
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

      const sprite = el.querySelector(".knob-plate-sprite");
      if (sprite) {
        const frameIdx = Math.round(clamp(norm, 0, 1) * 80);
        const col = frameIdx % 9;
        const row = Math.floor(frameIdx / 9);
        sprite.style.setProperty("--fx", `${((col / 8) * 100).toFixed(4)}%`);
        sprite.style.setProperty("--fy", `${((row / 8) * 100).toFixed(4)}%`);
      }

      const readout = el.querySelector(".knob-readout");
      if (readout) readout.textContent = textVal;
    });
  }

  const PLATE_PATHS = {
    jewelOn: "plates/pilot-jewel-lamp.png",
    jewelOff: "plates/pilot-jewel-off.png",
    swUp: "plates/bat-switch-up.png",
    swDown: "plates/bat-switch-down.png",
    knob: "plates/knob-cream-strip.png"
  };

  Object.values(PLATE_PATHS).forEach((src) => {
    const preload = new Image();
    preload.src = src;
  });

  function syncSwitchPlate(swEl, isUp) {
    const pos = isUp ? "up" : "down";
    swEl.dataset.pos = pos;
    swEl.setAttribute("aria-checked", isUp ? "true" : "false");
    swEl.querySelector('[data-pole="top"]').classList.toggle("sw-pole--active", isUp);
    swEl.querySelector('[data-pole="bot"]').classList.toggle("sw-pole--active", !isUp);
    const img = swEl.querySelector(".sw-plate");
    const targetSrc = isUp ? PLATE_PATHS.swUp : PLATE_PATHS.swDown;
    if (img && img.getAttribute("src") !== targetSrc) {
      img.setAttribute("src", targetSrc);
    }
  }

  function renderSwitchesAndChain() {
    stageEl.dataset.bypassed = state.globalBypass ? "true" : "false";

    const jewelImg = document.getElementById("pilot-jewel-img");
    const targetJewel = state.globalBypass ? PLATE_PATHS.jewelOff : PLATE_PATHS.jewelOn;
    if (jewelImg && jewelImg.getAttribute("src") !== targetJewel) {
      jewelImg.setAttribute("src", targetJewel);
    }

    syncSwitchPlate(document.getElementById("sw-power-on"), !state.globalBypass);
    syncSwitchPlate(document.getElementById("sw-pre-post"), state.eqPos === "PRE");
    syncSwitchPlate(document.getElementById("sw-peak-bp"), state.mType === "PEAK");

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

  // Interactive Delay & Reverb overlay bays (parity with Desktop & iOS)
  const delayBay = document.getElementById("delay-bay");
  const reverbBay = document.getElementById("reverb-bay");
  const reverb2Bay = document.getElementById("reverb2-bay");
  const pillDelay = document.getElementById("pill-delay");
  const pillReverb = document.getElementById("pill-reverb");
  const pillReverb2 = document.getElementById("pill-reverb2");

  function closeFxBays() {
    if (delayBay) delayBay.hidden = true;
    if (reverbBay) reverbBay.hidden = true;
    if (reverb2Bay) reverb2Bay.hidden = true;
  }

  function wireFxBay(bay, pill, powerBtn, moreBtn, moreGrid, resetBtn) {
    if (!bay) return;
    if (pill) {
      pill.addEventListener("click", () => {
        const willOpen = bay.hidden;
        closeFxBays();
        bay.hidden = !willOpen;
      });
    }
    if (powerBtn) {
      powerBtn.addEventListener("click", () => {
        const bypassed = bay.getAttribute("data-bypassed") === "true";
        const nextBypassed = !bypassed;
        bay.setAttribute("data-bypassed", String(nextBypassed));
        powerBtn.setAttribute("data-active", String(!nextBypassed));
        powerBtn.textContent = nextBypassed ? "BYPASSED" : "ACTIVE";
      });
    }
    if (moreBtn && moreGrid) {
      moreBtn.addEventListener("click", () => {
        const nextOpen = moreGrid.hidden;
        moreGrid.hidden = !nextOpen;
        moreBtn.setAttribute("data-active", String(nextOpen));
        moreBtn.textContent = nextOpen ? "LESS ▴" : "MORE ▾";
      });
    }
    if (resetBtn) {
      resetBtn.addEventListener("click", () => {
        bay.querySelectorAll(".fx-slider input[type='range']").forEach((inp) => {
          if (inp.dataset.default !== undefined) {
            inp.value = inp.dataset.default;
            inp.dispatchEvent(new Event("input"));
          }
        });
      });
    }
    bay.querySelectorAll("[data-chip-group]").forEach((group) => {
      group.querySelectorAll(".chip-btn").forEach((btn) => {
        btn.addEventListener("click", () => {
          group.querySelectorAll(".chip-btn").forEach((b) => b.setAttribute("data-active", "false"));
          btn.setAttribute("data-active", "true");
          if (group.dataset.chipGroup === "reverb-era") {
            bay.setAttribute("data-era", btn.textContent.trim());
          }
        });
      });
    });
    bay.querySelectorAll(".fx-slider input[type='range']").forEach((inp) => {
      const out = inp.parentElement.querySelector("output");
      const unit = inp.dataset.unit || "";
      const warnAbove = inp.dataset.warnAbove ? Number(inp.dataset.warnAbove) : Infinity;
      const syncOut = () => {
        if (out) out.textContent = `${inp.value}${unit}`;
        inp.parentElement.classList.toggle("is-warn", Number(inp.value) > warnAbove);
      };
      inp.addEventListener("input", syncOut);
      syncOut();
    });
    bay.querySelectorAll("[data-close-overlay]").forEach((btn) => {
      btn.addEventListener("click", closeFxBays);
    });
  }

  wireFxBay(
    delayBay,
    pillDelay,
    document.getElementById("delay-power-chip"),
    document.getElementById("delay-more-chip"),
    document.getElementById("delay-more-grid"),
    document.getElementById("delay-reset-chip")
  );
  wireFxBay(
    reverbBay,
    pillReverb,
    document.getElementById("reverb-power-chip"),
    document.getElementById("reverb-more-chip"),
    document.getElementById("reverb-more-grid"),
    document.getElementById("reverb-reset-chip")
  );
  wireFxBay(
    reverb2Bay,
    pillReverb2,
    document.getElementById("reverb2-power-chip"),
    document.getElementById("reverb2-more-chip"),
    document.getElementById("reverb2-more-grid"),
    document.getElementById("reverb2-reset-chip")
  );

  ["delay-sync-chip", "delay-trails-chip", "reverb-freeze-chip", "reverb-trails-chip", "reverb2-trails-chip"].forEach((id) => {
    const btn = document.getElementById(id);
    if (!btn) return;
    btn.addEventListener("click", () => {
      const cur = btn.getAttribute("data-active") === "true";
      btn.setAttribute("data-active", String(!cur));
    });
  });

  const rev2VintageBtn = document.getElementById("reverb2-vintage-chip");
  if (rev2VintageBtn && reverb2Bay) {
    rev2VintageBtn.addEventListener("click", () => {
      const cur = rev2VintageBtn.getAttribute("data-active") === "true";
      rev2VintageBtn.setAttribute("data-active", String(!cur));
      reverb2Bay.setAttribute("data-vintage", String(!cur));
    });
  }

  const tapChip = document.getElementById("delay-tap-chip");
  if (tapChip) {
    let lastTapMs = 0;
    tapChip.addEventListener("click", () => {
      const now = performance.now();
      if (lastTapMs > 0 && now - lastTapMs < 2500) {
        const bpm = clamp(Math.round(60000 / (now - lastTapMs)), 40, 240);
        tapChip.textContent = `TAP ${bpm} BPM`;
      }
      lastTapMs = now;
    });
  }

  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape") closeFxBays();
  });

  populateSelects();
  renderAll();
})();
