// AIDA-X AudioWorkletProcessor (TICKET-012, strategy 2b: RTNeural via Emscripten WASM).
// Runs 128-frame quanta off the main thread with zero ScriptProcessorNode fallback.

class AidaXWorkletProcessor extends AudioWorkletProcessor {
  constructor(options) {
    super();
    this.exports = null;
    this.handle = 0;
    this.ready = false;
    this.inLPtr = 0;
    this.inRPtr = 0;
    this.outLPtr = 0;
    this.outRPtr = 0;
    this.meterCountdown = 0;

    const wasmBytes = options?.processorOptions?.dspWasm;
    if (wasmBytes) {
      this._initWasm(wasmBytes).catch((err) => {
        this.port.postMessage({ type: "error", message: String(err) });
      });
    }

    this.port.onmessage = (ev) => this._onMessage(ev.data);
  }

  async _initWasm(wasmBytes) {
    // Minimal Emscripten-compatible import stub for the pure DSP cdylib.
    const imports = {
      env: {
        emscripten_notify_memory_growth: () => {},
        abort: () => { throw new Error("DSP WASM aborted"); },
      },
      wasi_snapshot_preview1: {
        fd_write: () => 0,
        fd_close: () => 0,
        fd_seek: () => 0,
        environ_sizes_get: () => 0,
        environ_get: () => 0,
        proc_exit: () => {},
      },
    };
    const { instance } = await WebAssembly.instantiate(wasmBytes, imports);
    this.exports = instance.exports;
    if (typeof this.exports._initialize === "function") {
      this.exports._initialize();
    }
    this.handle = this.exports.aidax_web_dsp_create(sampleRate, 128);
    this.inLPtr = this.exports.aidax_web_dsp_alloc(128 * 4);
    this.inRPtr = this.exports.aidax_web_dsp_alloc(128 * 4);
    this.outLPtr = this.exports.aidax_web_dsp_alloc(128 * 4);
    this.outRPtr = this.exports.aidax_web_dsp_alloc(128 * 4);
    this.ready = this.handle !== 0;
    this.port.postMessage({
      type: "ready",
      modelInputSize: this.exports.aidax_web_dsp_model_input_size(this.handle),
    });
  }

  _readLastError() {
    const ptr = this.exports.aidax_web_dsp_last_error_ptr(this.handle);
    const len = this.exports.aidax_web_dsp_last_error_len(this.handle);
    if (!ptr || !len) return "unknown DSP error";
    const view = new Uint8Array(this.exports.memory.buffer, ptr, len);
    return new TextDecoder().decode(view);
  }

  _onMessage(msg) {
    if (!this.ready || !msg) return;
    switch (msg.type) {
      case "param":
        this.exports.aidax_web_dsp_set_param(this.handle, msg.index | 0, msg.value);
        break;
      case "bypass":
        this.exports.aidax_web_dsp_set_bypass(this.handle, !!msg.bypassed);
        break;
      case "model":
      case "cabinet": {
        const bytes = new Uint8Array(msg.bytes);
        const ptr = this.exports.aidax_web_dsp_alloc(bytes.length);
        if (!ptr) return;
        new Uint8Array(this.exports.memory.buffer, ptr, bytes.length).set(bytes);
        const ok =
          msg.type === "model"
            ? this.exports.aidax_web_dsp_load_model_bytes(this.handle, ptr, bytes.length)
            : this.exports.aidax_web_dsp_load_cabinet_bytes(this.handle, ptr, bytes.length);
        this.exports.aidax_web_dsp_dealloc(ptr, bytes.length);
        if (ok) {
          this.port.postMessage({
            type: "loaded",
            slot: msg.type,
            name: msg.name,
            modelInputSize: this.exports.aidax_web_dsp_model_input_size(this.handle),
          });
        } else {
          this.port.postMessage({ type: "error", message: this._readLastError() });
        }
        break;
      }
      case "reset":
        this.exports.aidax_web_dsp_reset(this.handle);
        break;
    }
  }

  process(inputs, outputs) {
    const out = outputs[0];
    if (!out || out.length === 0) return true;
    const outL = out[0];
    const outR = out[1] || out[0];
    const in0 = inputs[0];
    const inL = in0 && in0[0] ? in0[0] : null;
    const inR = in0 && in0[1] ? in0[1] : inL;
    const frames = outL.length;

    if (!this.ready || frames !== 128) {
      if (inL) outL.set(inL);
      if (inR && outR !== outL) outR.set(inR);
      return true;
    }

    const mem = this.exports.memory.buffer;
    const wInL = new Float32Array(mem, this.inLPtr, frames);
    const wInR = new Float32Array(mem, this.inRPtr, frames);
    if (inL) wInL.set(inL); else wInL.fill(0);
    if (inR) wInR.set(inR); else wInR.fill(0);

    this.exports.aidax_web_dsp_process_stereo(
      this.handle,
      this.inLPtr,
      this.inRPtr,
      this.outLPtr,
      this.outRPtr,
      frames
    );

    const outMem = this.exports.memory.buffer;
    outL.set(new Float32Array(outMem, this.outLPtr, frames));
    if (outR !== outL) {
      outR.set(new Float32Array(outMem, this.outRPtr, frames));
    }

    if (--this.meterCountdown <= 0) {
      this.meterCountdown = 6; // ~60 Hz at 48 kHz / 128 frames
      this.port.postMessage({
        type: "meters",
        in: this.exports.aidax_web_dsp_meter_in(this.handle),
        out: this.exports.aidax_web_dsp_meter_out(this.handle),
      });
    }
    return true;
  }
}

registerProcessor("aidax-worklet", AidaXWorkletProcessor);
