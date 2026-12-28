import initUi, { WebUiApp } from "./pkg/aidadx_web.js";

const STORAGE_KEY = "aidax_web_state_v1";
const USER_PRESETS_KEY = "aidax_web_user_presets_v1";
const statusEl = document.getElementById("status");
const audioBtn = document.getElementById("audio-toggle");
const canvas = document.getElementById("aida-canvas");
const stage = document.getElementById("stage");
const dropOverlay = document.getElementById("drop-overlay");
const modelInput = document.getElementById("model-input");
const irInput = document.getElementById("ir-input");
const textDecoder = new TextDecoder();

let ui = null;
let audioCtx = null;
let workletNode = null;
let workletReady = false;
let micStream = null;
let micSource = null;
let audioBusy = false;
let dragDepth = 0;
const persistedParams = {};
const pendingFiles = { model: null, cabinet: null };

function setStatus(msg) {
  statusEl.textContent = msg;
}

function loadSavedParams() {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (raw) Object.assign(persistedParams, JSON.parse(raw));
  } catch (_) {}
}

function saveParams() {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(persistedParams));
  } catch (_) {}
}

function syncCanvasSize() {
  if (!ui) return;
  const dpr = window.devicePixelRatio || 1;
  const rect = canvas.getBoundingClientRect();
  const w = Math.max(1, Math.round(rect.width * dpr));
  const h = Math.max(1, Math.round(rect.height * dpr));
  if (canvas.width !== w || canvas.height !== h) {
    canvas.width = w;
    canvas.height = h;
  }
  ui.resize(w, h, dpr);
}

function wireCanvasEvents() {
  const toCss = (ev) => {
    const rect = canvas.getBoundingClientRect();
    return [ev.clientX - rect.left, ev.clientY - rect.top];
  };
  canvas.addEventListener("pointermove", (ev) => {
    const [x, y] = toCss(ev);
    ui.on_pointer_move(x, y);
  });
  canvas.addEventListener("pointerdown", (ev) => {
    canvas.setPointerCapture(ev.pointerId);
    const [x, y] = toCss(ev);
    ui.on_pointer_button(x, y, ev.button, true);
  });
  canvas.addEventListener("pointerup", (ev) => {
    const [x, y] = toCss(ev);
    ui.on_pointer_button(x, y, ev.button, false);
  });
  canvas.addEventListener("pointerleave", () => ui.on_pointer_leave());
  canvas.addEventListener("contextmenu", (ev) => ev.preventDefault());

  if (!ui.is_mod_variant()) {
    canvas.addEventListener(
      "wheel",
      (ev) => {
        ev.preventDefault();
        ui.on_wheel(-ev.deltaX, -ev.deltaY);
      },
      { passive: false }
    );
    window.addEventListener("keydown", (ev) => {
      if (ev.key === "Shift") ui.on_shift(true);
      else if (ui.on_key) ui.on_key(ev.key, true);
    });
    window.addEventListener("keyup", (ev) => {
      if (ev.key === "Shift") ui.on_shift(false);
      else if (ui.on_key) ui.on_key(ev.key, false);
    });
  }
}

function postPendingFile(slot) {
  const item = pendingFiles[slot];
  if (!item || !workletNode || !workletReady) return;
  pendingFiles[slot] = null;
  workletNode.port.postMessage(
    { type: slot, name: item.name, bytes: item.bytes },
    [item.bytes]
  );
  setStatus(`Loading ${slot}: ${item.name}…`);
}

async function sendFileToWorklet(file, forcedSlot) {
  const lower = file.name.toLowerCase();
  const slot = forcedSlot || (lower.endsWith(".json") || lower.endsWith(".aidax") ? "model" : "cabinet");
  const bytes = await file.arrayBuffer();
  if (workletNode && workletReady) {
    workletNode.port.postMessage({ type: slot, name: file.name, bytes }, [bytes]);
    setStatus(`Loading ${slot}: ${file.name}…`);
  } else {
    pendingFiles[slot] = { name: file.name, bytes };
    setStatus(`Queued ${slot}: ${file.name} (start audio to load)`);
  }
}

function wireFileLoading() {
  modelInput.addEventListener("change", (ev) => {
    const file = ev.target.files?.[0];
    if (file) sendFileToWorklet(file, "model");
    ev.target.value = "";
  });
  irInput.addEventListener("change", (ev) => {
    const file = ev.target.files?.[0];
    if (file) sendFileToWorklet(file, "cabinet");
    ev.target.value = "";
  });
  stage.addEventListener("dragenter", (ev) => {
    ev.preventDefault();
    dragDepth += 1;
    dropOverlay.classList.add("visible");
  });
  stage.addEventListener("dragover", (ev) => {
    ev.preventDefault();
  });
  stage.addEventListener("dragleave", () => {
    dragDepth = Math.max(0, dragDepth - 1);
    if (dragDepth === 0) dropOverlay.classList.remove("visible");
  });
  stage.addEventListener("drop", (ev) => {
    ev.preventDefault();
    dragDepth = 0;
    dropOverlay.classList.remove("visible");
    for (const file of ev.dataTransfer.files) {
      sendFileToWorklet(file);
    }
  });
}

async function cleanupAudio() {
  try {
    micSource?.disconnect();
  } catch (_) {}
  try {
    workletNode?.disconnect();
  } catch (_) {}
  micStream?.getTracks().forEach((t) => t.stop());
  const ctx = audioCtx;
  audioCtx = null;
  workletNode = null;
  workletReady = false;
  micStream = null;
  micSource = null;
  if (ctx) {
    try {
      await ctx.close();
    } catch (_) {}
  }
}

function decodeWorkletError(msg) {
  if (msg.errorBytes) {
    const bytes =
      msg.errorBytes instanceof Uint8Array
        ? msg.errorBytes
        : new Uint8Array(msg.errorBytes);
    return textDecoder.decode(bytes);
  }
  return msg.message || "unknown DSP error";
}

async function toggleAudio() {
  if (audioBusy) return;
  audioBusy = true;
  try {
    if (audioCtx) {
      await cleanupAudio();
      audioBtn.textContent = "Start Audio";
      setStatus("Audio stopped");
      return;
    }

    audioCtx = new AudioContext({ latencyHint: "interactive" });
    if (audioCtx.state === "suspended") {
      await audioCtx.resume();
    }
    await audioCtx.audioWorklet.addModule("./worklet.js");
    const dspResp = await fetch("./dsp/aidadx_web_dsp.wasm");
    if (!dspResp.ok) {
      throw new Error(`Failed to fetch DSP WASM (HTTP ${dspResp.status})`);
    }
    const dspWasm = await dspResp.arrayBuffer();

    workletNode = new AudioWorkletNode(audioCtx, "aidax-worklet", {
      numberOfInputs: 1,
      numberOfOutputs: 1,
      outputChannelCount: [2],
      processorOptions: { dspWasm },
    });
    workletNode.port.onmessage = (ev) => {
      const msg = ev.data;
      if (msg.type === "meters") {
        ui?.set_meters(msg.in, msg.out);
        if (typeof msg.delayTail === "number") ui?.set_delay_tail_level?.(msg.delayTail);
        if (typeof msg.reverbTail === "number") ui?.set_reverb_tail_level?.(msg.reverbTail);
        if (typeof msg.reverb2Tail === "number") ui?.set_reverb2_tail_level?.(msg.reverb2Tail);
      } else if (msg.type === "ready") {
        workletReady = true;
        ui?.set_model_input_size(msg.modelInputSize);
        for (const [k, v] of Object.entries(persistedParams)) {
          if (k === "bypass") {
            workletNode.port.postMessage({ type: "bypass", bypassed: !!v });
          } else if (k === "bpm") {
            workletNode.port.postMessage({ type: "internal_bpm", bpm: Number(v) });
          } else if (k === "ext" && v && typeof v === "object") {
            for (const [extId, extVal] of Object.entries(v)) {
              workletNode.port.postMessage({
                type: "extended_param",
                id: Number(extId),
                value: Number(extVal),
              });
            }
          } else if (!Number.isNaN(Number(k))) {
            workletNode.port.postMessage({ type: "param", index: Number(k), value: Number(v) });
          }
        }
        postPendingFile("model");
        postPendingFile("cabinet");
        if (audioCtx) {
          setStatus(`Audio running (${audioCtx.sampleRate} Hz, RTNeural WASM)`);
        }
      } else if (msg.type === "loaded") {
        ui?.set_model_input_size(msg.modelInputSize);
        if (msg.slot && msg.name) {
          ui?.set_active_file_name(msg.slot, msg.name);
          setStatus(`Loaded ${msg.slot}: ${msg.name}`);
        }
      } else if (msg.type === "error") {
        setStatus(`DSP error: ${decodeWorkletError(msg)}`);
      }
    };

    micStream = await navigator.mediaDevices.getUserMedia({
      audio: { echoCancellation: false, noiseSuppression: false, autoGainControl: false },
    });
    if (audioCtx.state === "suspended") {
      await audioCtx.resume();
    }
    micSource = audioCtx.createMediaStreamSource(micStream);
    micSource.connect(workletNode).connect(audioCtx.destination);
    audioBtn.textContent = "Stop Audio";
    setStatus("Starting AudioWorklet…");
  } catch (err) {
    await cleanupAudio();
    audioBtn.textContent = "Start Audio";
    setStatus(`Audio failed: ${err}`);
  } finally {
    audioBusy = false;
  }
}

function frameLoop() {
  if (!ui) return;
  try {
    const json = ui.render_frame();
    const events = JSON.parse(json);
    for (const ev of events) {
      if (ev.kind === "param_changed") {
        persistedParams[ev.index] = ev.plain_value;
        saveParams();
        workletNode?.port.postMessage({
          type: "param",
          index: ev.index,
          value: ev.plain_value,
        });
      } else if (ev.kind === "extended_param_changed") {
        if (!persistedParams.ext || typeof persistedParams.ext !== "object") {
          persistedParams.ext = {};
        }
        persistedParams.ext[ev.id] = ev.plain_value;
        saveParams();
        workletNode?.port.postMessage({
          type: "extended_param",
          id: ev.id,
          value: ev.plain_value,
        });
      } else if (ev.kind === "internal_bpm_changed") {
        persistedParams.bpm = ev.bpm;
        saveParams();
        workletNode?.port.postMessage({
          type: "internal_bpm",
          bpm: ev.bpm,
        });
      } else if (ev.kind === "bypass_changed") {
        persistedParams.bypass = ev.bypassed;
        saveParams();
        workletNode?.port.postMessage({ type: "bypass", bypassed: ev.bypassed });
      } else if (ev.kind === "user_presets_changed") {
        try {
          localStorage.setItem(USER_PRESETS_KEY, ev.json);
        } catch (_) {}
      } else if (ev.kind === "request_file_open") {
        if (ev.slot === "model") modelInput.click();
        else irInput.click();
      }
    }
  } catch (err) {
    setStatus(`Render error: ${err}`);
    return;
  }
  requestAnimationFrame(frameLoop);
}

async function main() {
  loadSavedParams();
  await initUi();
  const dpr = window.devicePixelRatio || 1;
  ui = await WebUiApp.create(canvas, dpr);
  try {
    const savedPresets = localStorage.getItem(USER_PRESETS_KEY);
    if (savedPresets && ui.import_user_presets_json) {
      ui.import_user_presets_json(savedPresets);
    }
  } catch (_) {}
  for (const [k, v] of Object.entries(persistedParams)) {
    if (k === "bypass") {
      ui.set_bypass(!!v);
    } else if (k === "bpm") {
      ui.set_internal_bpm?.(Number(v));
    } else if (k === "ext" && v && typeof v === "object") {
      for (const [extId, extVal] of Object.entries(v)) {
        ui.set_extended_param?.(Number(extId), Number(extVal));
      }
    } else if (!Number.isNaN(Number(k))) {
      ui.set_param(Number(k), Number(v));
    }
  }
  syncCanvasSize();
  window.addEventListener("resize", syncCanvasSize);
  wireCanvasEvents();
  wireFileLoading();
  audioBtn.addEventListener("click", toggleAudio);
  setStatus(
    navigator.gpu
      ? `Ready (WebGPU${ui.is_mod_variant() ? ", MOD" : ""})`
      : `Ready (WebGL2 fallback${ui.is_mod_variant() ? ", MOD" : ""})`
  );
  requestAnimationFrame(frameLoop);
}

main().catch((err) => setStatus(`Init failed: ${err}`));
