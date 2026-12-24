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

/// Pre-allocated scratch buffers owned by `AidaAudioUnit` across `allocateRenderResources` /
/// `deallocateRenderResources` so `AUInternalRenderBlock` never allocates on the audio thread.
typedef struct AidaRenderScratch {
    float *input_left;
    float *input_right;
    float *fallback_out_left;
    float *fallback_out_right;
    uint32_t max_frames;
} AidaRenderScratch;

/// Allocates `AidaRenderScratch` off the real-time thread (`allocateRenderResources`).
bool AidaRenderScratchInit(AidaRenderScratch *scratch, uint32_t max_frames);

/// Frees `AidaRenderScratch` off the real-time thread (`deallocateRenderResources`).
void AidaRenderScratchFree(AidaRenderScratch *scratch);

/// Constructs a real-time safe `AUInternalRenderBlock` driving `aidadx_ios_graph_process_stereo`,
/// applying `AURenderEventParameter` / `AURenderEventParameterRamp` events atomically, and
/// forwarding optional AUv3 host tempo/transport blocks wait-free via `aidadx_ios_graph_set_transport`.
AUInternalRenderBlock _Nonnull AidaCreateInternalRenderBlock(
    AidaIosGraph * _Nonnull graph,
    AidaRenderScratch * _Nonnull scratch,
    AUHostMusicalContextBlock _Nullable musicalContextBlock,
    AUHostTransportStateBlock _Nullable transportStateBlock);

#ifdef __cplusplus
}
#endif

#endif /* AIDA_REALTIME_KERNEL_H */
