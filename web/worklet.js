// AIDA-X AudioWorkletProcessor (TICKET-012, strategy 2b: RTNeural via Emscripten WASM).
// Runs audio quanta off the main thread with zero ScriptProcessorNode fallback.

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
    this._scratchFrames = 0;
    this._cachedBuf = null;
    this._inLView = null;
    this._inRView = null;
    this._outLView = null;
    this._outRView = null;
    this._pendingMessages = [];
    this.meterInterval = Math.max(1, Math.round(sampleRate / (128 * 60)));
    this.meterCountdown = 0;

    const wasmBytes = options?.processorOptions?.dspWasm;
    if (wasmBytes) {
      this._initWasm(wasmBytes).catch((err) => {
        this.port.postMessage({ type: "error", message: String(err) });
      });
    } else {
      this.port.postMessage({ type: "error", message: "Missing DSP WASM module bytes" });
    }

    this.port.onmessage = (ev) => this._onMessage(ev.data);
  }

  _allocScratch(frames) {
    if (frames <= this._scratchFrames && this.inLPtr && this.inRPtr && this.outLPtr && this.outRPtr) {
      return true;
    }
    this._freeScratch();
    const byteLen = frames * 4;
    const inL = this.exports.aidax_web_dsp_alloc(byteLen);
    const inR = this.exports.aidax_web_dsp_alloc(byteLen);
    const outL = this.exports.aidax_web_dsp_alloc(byteLen);
    const outR = this.exports.aidax_web_dsp_alloc(byteLen);
    if (!inL || !inR || !outL || !outR) {
      if (inL) this.exports.aidax_web_dsp_dealloc(inL, byteLen);
      if (inR) this.exports.aidax_web_dsp_dealloc(inR, byteLen);
      if (outL) this.exports.aidax_web_dsp_dealloc(outL, byteLen);
      if (outR) this.exports.aidax_web_dsp_dealloc(outR, byteLen);
      return false;
    }
    this.inLPtr = inL;
    this.inRPtr = inR;
    this.outLPtr = outL;
    this.outRPtr = outR;
    this._scratchFrames = frames;
    this._cachedBuf = null;
    return true;
  }

  _freeScratch() {
    if (!this.exports || this._scratchFrames === 0) return;
    const byteLen = this._scratchFrames * 4;
    if (this.inLPtr) this.exports.aidax_web_dsp_dealloc(this.inLPtr, byteLen);
    if (this.inRPtr) this.exports.aidax_web_dsp_dealloc(this.inRPtr, byteLen);
    if (this.outLPtr) this.exports.aidax_web_dsp_dealloc(this.outLPtr, byteLen);
    if (this.outRPtr) this.exports.aidax_web_dsp_dealloc(this.outRPtr, byteLen);
    this.inLPtr = 0;
    this.inRPtr = 0;
    this.outLPtr = 0;
    this.outRPtr = 0;
    this._scratchFrames = 0;
    this._cachedBuf = null;
    this._inLView = null;
    this._inRView = null;
    this._outLView = null;
    this._outRView = null;
  }

  _ensureViews() {
    const buf = this.exports.memory.buffer;
    if (buf !== this._cachedBuf) {
      this._cachedBuf = buf;
      this._inLView = new Float32Array(buf, this.inLPtr, this._scratchFrames);
      this._inRView = new Float32Array(buf, this.inRPtr, this._scratchFrames);
      this._outLView = new Float32Array(buf, this.outLPtr, this._scratchFrames);
      this._outRView = new Float32Array(buf, this.outRPtr, this._scratchFrames);
    }
  }

  async _initWasm(wasmBytes) {
    // Minimal Emscripten STANDALONE_WASM / WASI import stubs for the self-contained DSP module.
    const imports = {
      env: {
        emscripten_notify_memory_growth: () => {
          this._cachedBuf = null;
        },
        _Unwind_RaiseException: () => {
          throw new Error("DSP WASM unhandled exception");
        },
        __syscall_getcwd: () => -2, // ENOENT
      },
      wasi_snapshot_preview1: {
        fd_write: (_fd, _iovs, _iovsLen, nwrittenPtr) => {
          if (this.exports?.memory && nwrittenPtr) {
            new DataView(this.exports.memory.buffer).setUint32(nwrittenPtr, 0, true);
          }
          return 0;
        },
        fd_read: (_fd, _iovs, _iovsLen, nreadPtr) => {
          if (this.exports?.memory && nreadPtr) {
            new DataView(this.exports.memory.buffer).setUint32(nreadPtr, 0, true);
          }
          return 0;
        },
        fd_close: () => 0,
        fd_seek: () => 0,
        environ_sizes_get: (countPtr, bufSizePtr) => {
          if (this.exports?.memory) {
            const dv = new DataView(this.exports.memory.buffer);
            if (countPtr) dv.setUint32(countPtr, 0, true);
            if (bufSizePtr) dv.setUint32(bufSizePtr, 0, true);
          }
          return 0;
        },
        environ_get: () => 0,
        random_get: (bufPtr, bufLen) => {
          if (this.exports?.memory && bufLen > 0) {
            const dst = new Uint8Array(this.exports.memory.buffer, bufPtr, bufLen);
            let s = 0x12345678;
            for (let i = 0; i < bufLen; i += 1) {
              s = (s * 1664525 + 1013904223) >>> 0;
              dst[i] = (s >>> 24) & 0xff;
            }
          }
          return 0;
        },
      },
    };
    const { instance } = await WebAssembly.instantiate(wasmBytes, imports);
    this.exports = instance.exports;
    if (!this.exports.memory) {
      throw new Error("DSP WASM does not export memory");
    }
    if (typeof this.exports._initialize === "function") {
      this.exports._initialize();
    }
    this.handle = this.exports.aidax_web_dsp_create(sampleRate, 128);
    if (!this.handle) {
      throw new Error("aidax_web_dsp_create returned null");
    }
    if (!this._allocScratch(128)) {
      throw new Error("Failed to allocate DSP audio scratch buffers");
    }
    this.ready = true;
    this.port.postMessage({
      type: "ready",
      modelInputSize: this.exports.aidax_web_dsp_model_input_size(this.handle),
    });

    const pending = this._pendingMessages;
    this._pendingMessages = [];
    for (const msg of pending) {
      this._onMessage(msg);
    }
  }

  _postLastError() {
    const ptr = this.exports.aidax_web_dsp_last_error_ptr(this.handle);
    const len = this.exports.aidax_web_dsp_last_error_len(this.handle);
    if (!ptr || !len) {
      this.port.postMessage({ type: "error", message: "unknown DSP error" });
      return;
    }
    // Copy raw UTF-8 bytes because TextDecoder is not guaranteed in AudioWorkletGlobalScope.
    const errorBytes = new Uint8Array(this.exports.memory.buffer, ptr, len).slice();
    this.port.postMessage({ type: "error", errorBytes }, [errorBytes.buffer]);
  }

  _onMessage(msg) {
    if (!msg) return;
    if (!this.ready) {
      if (
        msg.type === "param" ||
        msg.type === "extended_param" ||
        msg.type === "internal_bpm" ||
        msg.type === "bypass" ||
        msg.type === "model" ||
        msg.type === "cabinet" ||
        msg.type === "reset"
      ) {
        this._pendingMessages.push(msg);
      }
      return;
    }
    switch (msg.type) {
      case "param":
        this.exports.aidax_web_dsp_set_param(this.handle, msg.index | 0, msg.value);
        break;
      case "extended_param":
        if (typeof this.exports.aidax_web_dsp_set_extended_param === "function") {
          this.exports.aidax_web_dsp_set_extended_param(this.handle, msg.id >>> 0, msg.value);
        }
        break;
      case "internal_bpm":
        if (typeof this.exports.aidax_web_dsp_set_internal_bpm === "function") {
          this.exports.aidax_web_dsp_set_internal_bpm(this.handle, Number(msg.bpm) || 120.0);
        }
        break;
      case "bypass":
        this.exports.aidax_web_dsp_set_bypass(this.handle, !!msg.bypassed);
        break;
      case "model":
      case "cabinet": {
        const bytes = msg.bytes ? new Uint8Array(msg.bytes) : new Uint8Array(0);
        if (bytes.length === 0) {
          this.port.postMessage({ type: "error", message: `Empty ${msg.type} file payload` });
          break;
        }
        const ptr = this.exports.aidax_web_dsp_alloc(bytes.length);
        if (!ptr) {
          this.port.postMessage({
            type: "error",
            message: `Failed to allocate ${bytes.length} bytes for ${msg.type}`,
          });
          break;
        }
        new Uint8Array(this.exports.memory.buffer, ptr, bytes.length).set(bytes);
        const ok =
          msg.type === "model"
            ? this.exports.aidax_web_dsp_load_model_bytes(this.handle, ptr, bytes.length)
            : this.exports.aidax_web_dsp_load_cabinet_bytes(this.handle, ptr, bytes.length);
        this.exports.aidax_web_dsp_dealloc(ptr, bytes.length);
        this._cachedBuf = null;
        if (ok) {
          this.port.postMessage({
            type: "loaded",
            slot: msg.type,
            name: msg.name,
            modelInputSize: this.exports.aidax_web_dsp_model_input_size(this.handle),
          });
        } else {
          this._postLastError();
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

    if (!this.ready || frames === 0 || !this._allocScratch(frames)) {
      if (inL) outL.set(inL);
      if (inR && outR !== outL) outR.set(inR);
      return true;
    }

    this._ensureViews();
    const wInL = this._inLView.subarray(0, frames);
    const wInR = this._inRView.subarray(0, frames);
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

    // Rebuild views if memory grew during processing.
    this._ensureViews();
    outL.set(this._outLView.subarray(0, frames));
    if (outR !== outL) {
      outR.set(this._outRView.subarray(0, frames));
    }

    if (--this.meterCountdown <= 0) {
      this.meterCountdown = this.meterInterval;
      this.port.postMessage({
        type: "meters",
        in: this.exports.aidax_web_dsp_meter_in(this.handle),
        out: this.exports.aidax_web_dsp_meter_out(this.handle),
        delayTail:
          typeof this.exports.aidax_web_dsp_delay_tail_level === "function"
            ? this.exports.aidax_web_dsp_delay_tail_level(this.handle)
            : 0,
        reverbTail:
          typeof this.exports.aidax_web_dsp_reverb_tail_level === "function"
            ? this.exports.aidax_web_dsp_reverb_tail_level(this.handle)
            : 0,
        reverb2Tail:
          typeof this.exports.aidax_web_dsp_reverb2_tail_level === "function"
            ? this.exports.aidax_web_dsp_reverb2_tail_level(this.handle)
            : 0,
        gateGrDb:
          typeof this.exports.aidax_web_dsp_gate_gr_db === "function"
            ? this.exports.aidax_web_dsp_gate_gr_db(this.handle)
            : 0,
        gateState:
          typeof this.exports.aidax_web_dsp_gate_state === "function"
            ? this.exports.aidax_web_dsp_gate_state(this.handle)
            : 2,
      });
    }
    return true;
  }
}

registerProcessor("aidax-worklet", AidaXWorkletProcessor);
