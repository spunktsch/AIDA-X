import initUi, { WebUiApp } from "./pkg/aidadx_web.js";

const STORAGE_KEY = "aidax_web_state_v1";
const statusEl = document.getElementById("status");
const audioBtn = document.getElementById("audio-toggle");
const canvas = document.getElementById("aida-canvas");
const stage = document.getElementById("stage");
const dropOverlay = document.getElementById("drop-overlay");
const modelInput = document.getElementById("model-input");
const irInput = document.getElementById("ir-input");

let ui = null;
let audioCtx = null;
let workletNode = null;
let micStream = null;
const persistedParams = {};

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
    });
    window.addEventListener("keyup", (ev) => {
      if (ev.key === "Shift") ui.on_shift(false);
    });
  }
}

async function sendFileToWorklet(file, forcedSlot) {
  const lower = file.name.toLowerCase();
  const slot = forcedSlot || (lower.endsWith(".json") ? "model" : "cabinet");
  const bytes = await file.arrayBuffer();
  if (workletNode) {
    workletNode.port.postMessage({ type: slot, name: file.name, bytes }, [bytes]);
  }
  ui?.set_active_file_name(slot, file.name);
  setStatus(`Loaded ${slot}: ${file.name}`);
}

function wireFileLoading() {
  modelInput.addEventListener("change", () => {
    if (modelInput.files[0]) sendFileToWorklet(modelInput.files[0], "model");
  });
  irInput.addEventListener("change", () => {
    if (irInput.files[0]) sendFileToWorklet(irInput.files[0], "cabinet");
  });
  stage.addEventListener("dragover", (ev) => {
    ev.preventDefault();
    dropOverlay.classList.add("visible");
  });
  stage.addEventListener("dragleave", () => dropOverlay.classList.remove("visible"));
  stage.addEventListener("drop", (ev) => {
    ev.preventDefault();
    dropOverlay.classList.remove("visible");
    for (const file of ev.dataTransfer.files) {
      sendFileToWorklet(file);
    }
  });
}

async function toggleAudio() {
  if (audioCtx) {
    micStream?.getTracks().forEach((t) => t.stop());
    await audioCtx.close();
    audioCtx = null;
    workletNode = null;
    micStream = null;
    audioBtn.textContent = "Start Audio";
    setStatus("Audio stopped");
    return;
  }

  try {
    audioCtx = new AudioContext({ latencyHint: "interactive" });
    await audioCtx.audioWorklet.addModule("./worklet.js");
    const dspResp = await fetch("./dsp/aidadx_web_dsp.wasm");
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
      } else if (msg.type === "ready" || msg.type === "loaded") {
        ui?.set_model_input_size(msg.modelInputSize);
        if (msg.type === "ready") {
          for (const [k, v] of Object.entries(persistedParams)) {
            if (k === "bypass") {
              workletNode.port.postMessage({ type: "bypass", bypassed: !!v });
            } else {
              workletNode.port.postMessage({ type: "param", index: Number(k), value: Number(v) });
            }
          }
          setStatus(`Audio running (${audioCtx.sampleRate} Hz, RTNeural WASM)`);
        }
      } else if (msg.type === "error") {
        setStatus(`DSP error: ${msg.message}`);
      }
    };

    micStream = await navigator.mediaDevices.getUserMedia({
      audio: { echoCancellation: false, noiseSuppression: false, autoGainControl: false },
    });
    const src = audioCtx.createMediaStreamSource(micStream);
    src.connect(workletNode).connect(audioCtx.destination);
    audioBtn.textContent = "Stop Audio";
    setStatus("Starting AudioWorklet…");
  } catch (err) {
    setStatus(`Audio failed: ${err}`);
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
      } else if (ev.kind === "bypass_changed") {
        persistedParams.bypass = ev.bypassed;
        saveParams();
        workletNode?.port.postMessage({ type: "bypass", bypassed: ev.bypassed });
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
  for (const [k, v] of Object.entries(persistedParams)) {
    if (k === "bypass") ui.set_bypass(!!v);
    else ui.set_param(Number(k), Number(v));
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
