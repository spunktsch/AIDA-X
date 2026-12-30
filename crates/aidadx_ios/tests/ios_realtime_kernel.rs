//! Regression tests for `AidaRealtimeKernel.m` ObjC/C render-block behavior and extended
//! FFI zero-allocation invariants (`GATE`, `DELAY`, `REVERB`, transport, PDC latency).

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::ptr;
use std::time::{Duration, Instant};

use aidadx_core::pipeline::{
    ModelInputSize, DELAY_BYPASS_ID, DELAY_MIX_ID, DRUM_HOST_SYNC_ID, DRUM_PLAY_ID,
    GATE_BYPASS_ID, GATE_LOOKAHEAD_ID, OVERSAMPLING_ID, REVERB_BYPASS_ID, REVERB_MIX_ID,
};
use aidadx_ios::{
    aidadx_ios_graph_create, aidadx_ios_graph_destroy, aidadx_ios_graph_drum_audition_pad,
    aidadx_ios_graph_latency_samples, aidadx_ios_graph_model_input_size, aidadx_ios_graph_prepare,
    aidadx_ios_graph_process_stereo, aidadx_ios_graph_set_manual_bpm, aidadx_ios_graph_set_param,
    aidadx_ios_graph_set_transport, aidadx_ios_graph_set_transport_ex,
};

struct CountingAllocator;

thread_local! {
    static COUNTING: Cell<bool> = const { Cell::new(false) };
    static ALLOCS: Cell<usize> = const { Cell::new(0) };
    static FREES: Cell<usize> = const { Cell::new(0) };
}

#[inline]
fn is_counting() -> bool {
    COUNTING.try_with(Cell::get).unwrap_or(false)
}

#[inline]
fn bump(counter: &'static std::thread::LocalKey<Cell<usize>>) {
    let _ = counter.try_with(|c| c.set(c.get() + 1));
}

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if is_counting() {
            bump(&ALLOCS);
        }
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        if is_counting() {
            bump(&FREES);
        }
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if is_counting() {
            bump(&ALLOCS);
        }
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if is_counting() {
            bump(&ALLOCS);
        }
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

fn count_allocs<R>(f: impl FnOnce() -> R) -> (usize, usize, R) {
    let (a0, f0) = (ALLOCS.with(Cell::get), FREES.with(Cell::get));
    COUNTING.with(|c| c.set(true));
    let res = f();
    COUNTING.with(|c| c.set(false));
    (ALLOCS.with(Cell::get) - a0, FREES.with(Cell::get) - f0, res)
}

#[test]
fn extended_fx_transport_and_pdc_ffi_never_allocate_on_render_thread() {
    let graph = aidadx_ios_graph_create(48_000.0, 256);
    assert!(!graph.is_null());
    unsafe { aidadx_ios_graph_prepare(graph, 48_000.0, 256) };

    let in_buf = [0.1_f32; 128];
    let mut out_l = [0.0_f32; 128];
    let mut out_r = [0.0_f32; 128];

    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        unsafe {
            aidadx_ios_graph_process_stereo(
                graph,
                in_buf.as_ptr(),
                out_l.as_mut_ptr(),
                out_r.as_mut_ptr(),
                128,
            );
        }
        if unsafe { aidadx_ios_graph_model_input_size(graph) } == ModelInputSize::Snapshot as u8 {
            break;
        }
        assert!(Instant::now() < deadline, "bundled model handoff timed out");
        std::thread::sleep(Duration::from_millis(10));
    }

    // Enable Gate (with lookahead), Delay, and Reverb and pump warmup blocks.
    unsafe {
        assert!(aidadx_ios_graph_set_param(graph, GATE_BYPASS_ID, 0.0));
        assert!(aidadx_ios_graph_set_param(graph, GATE_LOOKAHEAD_ID, 1.0));
        assert!(aidadx_ios_graph_set_param(graph, DELAY_BYPASS_ID, 0.0));
        assert!(aidadx_ios_graph_set_param(graph, DELAY_MIX_ID, 35.0));
        assert!(aidadx_ios_graph_set_param(graph, REVERB_BYPASS_ID, 0.0));
        assert!(aidadx_ios_graph_set_param(graph, REVERB_MIX_ID, 25.0));
    }
    for _ in 0..16 {
        unsafe {
            aidadx_ios_graph_process_stereo(
                graph,
                in_buf.as_ptr(),
                out_l.as_mut_ptr(),
                out_r.as_mut_ptr(),
                128,
            );
        }
    }

    let (allocs, frees, ()) = count_allocs(|| {
        for step in 0..64u32 {
            unsafe {
                aidadx_ios_graph_set_transport(graph, 120.0 + f64::from(step % 10), true, true);
                let _ = aidadx_ios_graph_set_manual_bpm(graph, 110.0);
                let _ = aidadx_ios_graph_latency_samples(graph);
                aidadx_ios_graph_process_stereo(
                    graph,
                    if step % 8 == 7 { ptr::null() } else { in_buf.as_ptr() },
                    out_l.as_mut_ptr(),
                    if step % 4 == 3 { ptr::null_mut() } else { out_r.as_mut_ptr() },
                    128,
                );
            }
        }
    });

    assert_eq!(allocs, 0, "extended FFI render path allocated {allocs} times");
    assert_eq!(frees, 0, "extended FFI render path freed {frees} times");

    unsafe { aidadx_ios_graph_destroy(graph) };
}

#[test]
fn drum_machine_oversampling_cpu_load_and_pos_beats_never_allocate_on_render_thread() {
    let graph = aidadx_ios_graph_create(48_000.0, 256);
    assert!(!graph.is_null());
    unsafe { aidadx_ios_graph_prepare(graph, 48_000.0, 256) };

    let in_buf = [0.08_f32; 128];
    let mut out_l = [0.0_f32; 128];
    let mut out_r = [0.0_f32; 128];

    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        unsafe {
            aidadx_ios_graph_process_stereo(
                graph,
                in_buf.as_ptr(),
                out_l.as_mut_ptr(),
                out_r.as_mut_ptr(),
                128,
            );
        }
        if unsafe { aidadx_ios_graph_model_input_size(graph) } == ModelInputSize::Snapshot as u8 {
            break;
        }
        assert!(Instant::now() < deadline, "bundled model handoff timed out");
        std::thread::sleep(Duration::from_millis(10));
    }

    // Enable 4x Oversampling, Drum playback, Host Sync, and warm up.
    unsafe {
        assert!(aidadx_ios_graph_set_param(graph, OVERSAMPLING_ID, 2.0));
        assert!(aidadx_ios_graph_set_param(graph, DRUM_PLAY_ID, 1.0));
        assert!(aidadx_ios_graph_set_param(graph, DRUM_HOST_SYNC_ID, 1.0));
        aidadx_ios_graph_set_transport_ex(graph, 160.0, true, true, 0.0, true);
        assert!(aidadx_ios_graph_drum_audition_pad(graph, 0, 120));
    }
    for step in 0..8u32 {
        unsafe {
            aidadx_ios_graph_set_transport_ex(graph, 160.0, true, true, f64::from(step) * 0.25, true);
            aidadx_ios_graph_process_stereo(
                graph,
                in_buf.as_ptr(),
                out_l.as_mut_ptr(),
                out_r.as_mut_ptr(),
                128,
            );
        }
    }

    let (allocs, frees, ()) = count_allocs(|| {
        for step in 0..64u32 {
            unsafe {
                aidadx_ios_graph_set_transport_ex(
                    graph,
                    160.0,
                    true,
                    true,
                    2.0 + f64::from(step) * 0.125,
                    true,
                );
                let _ = aidadx_ios_graph_drum_audition_pad(graph, (step % 12) as u8, 110);
                aidadx_ios_graph_process_stereo(
                    graph,
                    in_buf.as_ptr(),
                    out_l.as_mut_ptr(),
                    out_r.as_mut_ptr(),
                    128,
                );
            }
        }
    });

    assert_eq!(allocs, 0, "4x OS + Drum render path allocated {allocs} times");
    assert_eq!(frees, 0, "4x OS + Drum render path freed {frees} times");

    unsafe { aidadx_ios_graph_destroy(graph) };
}

#[cfg(target_os = "macos")]
#[test]
fn objc_realtime_kernel_handles_channel_counts_errors_events_and_zero_allocs() {
    use std::fs;
    use std::path::Path;
    use std::process::Command;

    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let kernel_m = repo_root.join("ios/AidaX/Shared/Bridging/AidaRealtimeKernel.m");
    let bridging_dir = repo_root.join("ios/AidaX/Shared/Bridging");
    let include_dir = repo_root.join("crates/aidadx_ios/include");

    let tmp = tempfile::tempdir().expect("tempdir");
    let probe_m = tmp.path().join("kernel_probe.m");
    let probe_bin = tmp.path().join("kernel_probe");

    let probe_src = r#"
#import <AudioToolbox/AudioToolbox.h>
#import <Foundation/Foundation.h>
#include <assert.h>
#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <string.h>
#import "AidaRealtimeKernel.h"

typedef void(malloc_logger_t)(uint32_t, uintptr_t, uintptr_t, uintptr_t, uintptr_t, uint32_t);
extern malloc_logger_t *malloc_logger;
static volatile int g_counting = 0;
static volatile uint64_t g_allocs = 0;
static volatile uint64_t g_frees = 0;
static void probe_malloc_logger(uint32_t t, uintptr_t a, uintptr_t b, uintptr_t c, uintptr_t r, uint32_t n) {
    (void)a; (void)b; (void)c; (void)r; (void)n;
    if (!g_counting) return;
    if ((t & 2) || (t & 8)) __atomic_fetch_add(&g_allocs, 1, __ATOMIC_RELAXED);
    if (t & 4) __atomic_fetch_add(&g_frees, 1, __ATOMIC_RELAXED);
}

struct AidaIosGraph { int magic; };
static struct {
    int process_calls;
    const float *last_in_left;
    float *last_out_left;
    float *last_out_right;
    uint32_t last_frames;
    int set_param_calls;
    int set_transport_calls;
    int set_transport_ex_calls;
    double last_tempo;
    bool last_has_tempo;
    bool last_is_playing;
    double last_pos_beats;
    bool last_has_pos_beats;
} g_mock;

bool aidadx_ios_graph_set_param(const AidaIosGraph *h, uint32_t addr, float val) {
    (void)h; (void)addr; (void)val;
    g_mock.set_param_calls++;
    return true;
}
void aidadx_ios_graph_set_transport(const AidaIosGraph *h, double bpm, bool has, bool play) {
    (void)h;
    g_mock.set_transport_calls++;
    g_mock.last_tempo = bpm;
    g_mock.last_has_tempo = has;
    g_mock.last_is_playing = play;
}
void aidadx_ios_graph_set_transport_ex(const AidaIosGraph *h, double bpm, bool has, bool play, double pos_beats, bool has_pos_beats) {
    (void)h;
    g_mock.set_transport_ex_calls++;
    g_mock.last_tempo = bpm;
    g_mock.last_has_tempo = has;
    g_mock.last_is_playing = play;
    g_mock.last_pos_beats = pos_beats;
    g_mock.last_has_pos_beats = has_pos_beats;
}
void aidadx_ios_graph_process_stereo(AidaIosGraph *h, const float *in_l, float *out_l, float *out_r, uint32_t frames) {
    (void)h;
    g_mock.process_calls++;
    g_mock.last_in_left = in_l;
    g_mock.last_out_left = out_l;
    g_mock.last_out_right = out_r;
    g_mock.last_frames = frames;
    if (in_l && out_l) {
        for (uint32_t i = 0; i < frames; i++) out_l[i] = in_l[i];
    }
    if (in_l && out_r) {
        for (uint32_t i = 0; i < frames; i++) out_r[i] = in_l[i];
    }
}

int main(void) {
    malloc_logger = probe_malloc_logger;
    assert(!AidaRenderScratchInit(NULL, 128, 1));
    AidaRenderScratchFree(NULL);

    AidaRenderScratch scratch;
    memset(&scratch, 0, sizeof(scratch));
    assert(AidaRenderScratchInit(&scratch, 16, 0));
    assert(scratch.max_frames == 64 && scratch.input_channels == 0);
    assert(AidaRenderScratchInit(&scratch, 16384, 2));
    assert(scratch.max_frames == 8192 && scratch.input_channels == 2);

    struct AidaIosGraph g = { .magic = 1 };
    AudioTimeStamp ts; memset(&ts, 0, sizeof(ts));
    AudioUnitRenderActionFlags flags = 0;
    float outL[256] = {0}, outR[256] = {0};
    struct { UInt32 mNumberBuffers; AudioBuffer mBuffers[2]; } outList;
    outList.mNumberBuffers = 2;
    outList.mBuffers[0] = (AudioBuffer){ 1, 128 * sizeof(float), outL };
    outList.mBuffers[1] = (AudioBuffer){ 1, 128 * sizeof(float), outR };

    AidaRenderScratch zeroScratch; memset(&zeroScratch, 0, sizeof(zeroScratch));
    assert(AidaCreateInternalRenderBlock(&g, &zeroScratch, nil, nil)(&flags, &ts, 128, 0, (AudioBufferList *)&outList, NULL, nil) == kAudioUnitErr_Uninitialized);

    AUInternalRenderBlock blk = AidaCreateInternalRenderBlock(&g, &scratch, nil, nil);
    assert(blk(&flags, &ts, 128, 0, NULL, NULL, nil) == kAudioUnitErr_Uninitialized);
    assert(blk(&flags, &ts, 9000, 0, (AudioBufferList *)&outList, NULL, nil) == kAudioUnitErr_TooManyFramesToProcess);

    __block int pulls = 0;
    __block UInt32 bufs = 0;
    __block AUAudioUnitStatus pullSt = noErr;
    AURenderPullInputBlock pull = ^AUAudioUnitStatus(AudioUnitRenderActionFlags *af, const AudioTimeStamp *t, AUAudioFrameCount fc, NSInteger bus, AudioBufferList *inData) {
        (void)af; (void)t; (void)bus;
        pulls++;
        bufs = inData->mNumberBuffers;
        if (pullSt != noErr) return pullSt;
        for (UInt32 b = 0; b < inData->mNumberBuffers; b++) {
            float *p = (float *)inData->mBuffers[b].mData;
            float val = 0.25f * (float)(b + 1);
            for (AUAudioFrameCount i = 0; i < fc; i++) p[i] = val;
        }
        return noErr;
    };

    assert(AidaRenderScratchInit(&scratch, 256, 0));
    memset(&g_mock, 0, sizeof(g_mock)); pulls = 0;
    assert(blk(&flags, &ts, 128, 0, (AudioBufferList *)&outList, NULL, pull) == noErr);
    assert(pulls == 0 && g_mock.last_in_left == NULL);

    assert(AidaRenderScratchInit(&scratch, 256, 1));
    memset(&g_mock, 0, sizeof(g_mock)); pulls = 0;
    assert(blk(&flags, &ts, 128, 0, (AudioBufferList *)&outList, NULL, pull) == noErr);
    assert(pulls == 1 && bufs == 1 && g_mock.last_in_left == scratch.input_left);

    assert(AidaRenderScratchInit(&scratch, 256, 2));
    memset(&g_mock, 0, sizeof(g_mock)); pulls = 0;
    assert(blk(&flags, &ts, 128, 0, (AudioBufferList *)&outList, NULL, pull) == noErr);
    assert(pulls == 1 && bufs == 2 && g_mock.last_in_left == scratch.input_left);

    // Multi-channel CH 3..N routing (`input_channels = 4`, `input_channel_mode = 3` -> ch2 = 0.75f)
    assert(AidaRenderScratchInit(&scratch, 256, 4));
    scratch.input_channel_mode = 3;
    memset(&g_mock, 0, sizeof(g_mock)); pulls = 0;
    __atomic_store_n(&g_allocs, 0, __ATOMIC_SEQ_CST);
    __atomic_store_n(&g_frees, 0, __ATOMIC_SEQ_CST);
    g_counting = 1;
    assert(blk(&flags, &ts, 128, 0, (AudioBufferList *)&outList, NULL, pull) == noErr);
    g_counting = 0;
    assert(__atomic_load_n(&g_allocs, __ATOMIC_SEQ_CST) == 0);
    assert(__atomic_load_n(&g_frees, __ATOMIC_SEQ_CST) == 0);
    assert(pulls == 1 && bufs == 4);
    assert(g_mock.last_in_left == scratch.input_channels_buf[2]);
    assert(fabsf(outL[0] - 0.75f) < 1e-6f);

    // Out-of-range channel mode falls back safely to ch0.
    scratch.input_channel_mode = 6;
    memset(&g_mock, 0, sizeof(g_mock)); pulls = 0;
    assert(blk(&flags, &ts, 128, 0, (AudioBufferList *)&outList, NULL, pull) == noErr);
    assert(g_mock.last_in_left == scratch.input_left);
    assert(fabsf(outL[0] - 0.25f) < 1e-6f);
    scratch.input_channel_mode = 0;

    memset(&g_mock, 0, sizeof(g_mock)); pullSt = kAudioUnitErr_InvalidParameter;
    assert(blk(&flags, &ts, 128, 0, (AudioBufferList *)&outList, NULL, pull) == noErr);
    assert(g_mock.last_in_left == NULL);
    pullSt = noErr;

    __atomic_store_n(&g_allocs, 0, __ATOMIC_SEQ_CST);
    __atomic_store_n(&g_frees, 0, __ATOMIC_SEQ_CST);
    g_counting = 1;
    for (int i = 0; i < 500; i++) {
        assert(blk(&flags, &ts, 128, 0, (AudioBufferList *)&outList, NULL, pull) == noErr);
    }
    g_counting = 0;
    assert(__atomic_load_n(&g_allocs, __ATOMIC_SEQ_CST) == 0);
    assert(__atomic_load_n(&g_frees, __ATOMIC_SEQ_CST) == 0);

    // Verify musicalContextBlock currentBeat & transportStateBlock forwarding with 0 allocs.
    AUHostMusicalContextBlock musical = ^BOOL(double *outTempo, double *outTsNum, NSInteger *outTsDen, double *outBeat, NSInteger *outOffset, double *outCycle) {
        if (outTempo) *outTempo = 148.0;
        if (outTsNum) *outTsNum = 4.0;
        if (outTsDen) *outTsDen = 4;
        if (outBeat) *outBeat = 12.5;
        if (outOffset) *outOffset = 0;
        if (outCycle) *outCycle = 0.0;
        return YES;
    };
    AUHostTransportStateBlock transport = ^BOOL(AUHostTransportStateFlags *outFlags, double *outSamplePos, double *outCycleStart, double *outCycleEnd) {
        if (outFlags) *outFlags = AUHostTransportStateMoving;
        if (outSamplePos) *outSamplePos = 0.0;
        if (outCycleStart) *outCycleStart = 0.0;
        if (outCycleEnd) *outCycleEnd = 0.0;
        return YES;
    };
    AUInternalRenderBlock blkWithTransport = AidaCreateInternalRenderBlock(&g, &scratch, musical, transport);
    memset(&g_mock, 0, sizeof(g_mock));
    __atomic_store_n(&g_allocs, 0, __ATOMIC_SEQ_CST);
    __atomic_store_n(&g_frees, 0, __ATOMIC_SEQ_CST);
    g_counting = 1;
    assert(blkWithTransport(&flags, &ts, 128, 0, (AudioBufferList *)&outList, NULL, pull) == noErr);
    g_counting = 0;
    assert(__atomic_load_n(&g_allocs, __ATOMIC_SEQ_CST) == 0);
    assert(__atomic_load_n(&g_frees, __ATOMIC_SEQ_CST) == 0);
    assert(g_mock.set_transport_ex_calls == 1);
    assert(fabs(g_mock.last_tempo - 148.0) < 1e-6 && g_mock.last_has_tempo);
    assert(g_mock.last_is_playing);
    assert(fabs(g_mock.last_pos_beats - 12.5) < 1e-6 && g_mock.last_has_pos_beats);

    AidaRenderScratchFree(&scratch);
    return 0;
}
"#;
    fs::write(&probe_m, probe_src).unwrap();

    let compile = Command::new("clang")
        .args([
            "-fobjc-arc",
            "-Wall",
            "-Wextra",
            "-Werror",
            "-Wno-nonnull",
            "-I",
            include_dir.to_str().unwrap(),
            "-I",
            bridging_dir.to_str().unwrap(),
            kernel_m.to_str().unwrap(),
            probe_m.to_str().unwrap(),
            "-framework",
            "AudioToolbox",
            "-framework",
            "Foundation",
            "-o",
            probe_bin.to_str().unwrap(),
        ])
        .output()
        .expect("run clang");
    assert!(
        compile.status.success(),
        "clang failed: {}",
        String::from_utf8_lossy(&compile.stderr)
    );

    let run = Command::new(&probe_bin).output().expect("run kernel_probe");
    assert!(
        run.status.success(),
        "kernel_probe failed: {}",
        String::from_utf8_lossy(&run.stderr)
    );
}
