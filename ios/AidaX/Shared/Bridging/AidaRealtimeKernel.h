/*
 * Real-time C / Objective-C `AUInternalRenderBlock` factory (`TICKET-011`, `TICKET-039`).
 *
 * Keeps the CoreAudio real-time audio thread 100% free of Swift closures, Swift ARC retain/release
 * traffic, Objective-C message sends, mutexes, and heap allocations.
 */

#ifndef AIDA_REALTIME_KERNEL_H
#define AIDA_REALTIME_KERNEL_H

#include <AudioToolbox/AudioToolbox.h>
#include <stdint.h>
#include "aidadx_ios.h"

#ifdef __cplusplus
extern "C" {
#endif

/// Maximum multi-channel hardware input count supported in Standalone mode (`CH 1..16`).
#define kAidaMaxInputChannels 16

/// Pre-allocated scratch buffers owned by `AidaAudioUnit` across `allocateRenderResources` /
/// `deallocateRenderResources` so `AUInternalRenderBlock` never allocates on the audio thread.
typedef struct AidaRenderScratch {
    float * _Nullable input_left;
    float * _Nullable input_right;
    float * _Nullable input_channels_buf[kAidaMaxInputChannels];
    float * _Nullable fallback_out_left;
    float * _Nullable fallback_out_right;
    uint32_t max_frames;
    uint32_t input_channels;
    /// 0 = Mix Ch1+Ch2 (default), 1..=kAidaMaxInputChannels = mono channel `mode - 1` (fallback Ch1).
    uint32_t input_channel_mode;
    /// Diagnostic counters updated on the audio thread.
    uint32_t render_calls;
    int32_t last_pull_status;
    float last_peak_in;
    float last_peak_out;
    /// When non-zero, injects a -12 dB 220 Hz sine test tone into `inLeft`.
    uint32_t test_tone_enabled;
    float test_tone_phase;
    /// When non-zero, hard-mutes live audio input on the RT thread (Drums & Test Tone remain active).
    volatile uint32_t input_muted;
} AidaRenderScratch;

/// Allocates `AidaRenderScratch` off the real-time thread (`allocateRenderResources`).
bool AidaRenderScratchInit(AidaRenderScratch * _Nullable scratch,
                           uint32_t max_frames,
                           uint32_t input_channels);

/// Frees `AidaRenderScratch` off the real-time thread (`deallocateRenderResources`).
void AidaRenderScratchFree(AidaRenderScratch * _Nullable scratch);

/// Constructs a real-time safe `AUInternalRenderBlock` driving `aidadx_ios_graph_process_stereo`,
/// applying `AURenderEventParameter` / `AURenderEventParameterRamp` events atomically, and
/// forwarding optional AUv3 host tempo/transport/beat-position blocks wait-free via
/// `aidadx_ios_graph_set_transport_ex`.
AUInternalRenderBlock _Nonnull AidaCreateInternalRenderBlock(
    AidaIosGraph * _Nonnull graph,
    AidaRenderScratch * _Nonnull scratch,
    AUHostMusicalContextBlock _Nullable musicalContextBlock,
    AUHostTransportStateBlock _Nullable transportStateBlock);

#ifdef __cplusplus
}
#endif

#endif /* AIDA_REALTIME_KERNEL_H */
