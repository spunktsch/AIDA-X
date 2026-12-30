/*
 * Real-time C / Objective-C `AUInternalRenderBlock` implementation (`TICKET-011`, `TICKET-039`).
 *
 * Zero Swift ARC, zero heap allocations, zero locks inside the returned render block.
 */

#import "AidaRealtimeKernel.h"
#include <math.h>
#include <stdlib.h>
#include <string.h>

bool AidaRenderScratchInit(AidaRenderScratch *scratch, uint32_t max_frames, uint32_t input_channels) {
    if (scratch == NULL) {
        return false;
    }
    AidaRenderScratchFree(scratch);
    uint32_t cap = max_frames < 64 ? 64 : (max_frames > 8192 ? 8192 : max_frames);
    for (uint32_t ch = 0; ch < kAidaMaxInputChannels; ++ch) {
        scratch->input_channels_buf[ch] = (float *)calloc(cap, sizeof(float));
        if (!scratch->input_channels_buf[ch]) {
            AidaRenderScratchFree(scratch);
            return false;
        }
    }
    scratch->input_left = scratch->input_channels_buf[0];
    scratch->input_right = scratch->input_channels_buf[1];
    scratch->fallback_out_left = (float *)calloc(cap, sizeof(float));
    scratch->fallback_out_right = (float *)calloc(cap, sizeof(float));
    if (!scratch->fallback_out_left || !scratch->fallback_out_right) {
        AidaRenderScratchFree(scratch);
        return false;
    }
    scratch->max_frames = cap;
    scratch->input_channels = input_channels;
    scratch->input_channel_mode = 0;
    scratch->render_calls = 0;
    scratch->last_pull_status = 0;
    scratch->last_peak_in = 0.0f;
    scratch->last_peak_out = 0.0f;
    scratch->test_tone_enabled = 0;
    scratch->test_tone_phase = 0.0f;
    /* Preserve `input_muted` across allocateRenderResources() reallocations. */
    return true;
}

void AidaRenderScratchFree(AidaRenderScratch *scratch) {
    if (scratch == NULL) {
        return;
    }
    for (uint32_t ch = 0; ch < kAidaMaxInputChannels; ++ch) {
        free(scratch->input_channels_buf[ch]);
        scratch->input_channels_buf[ch] = NULL;
    }
    free(scratch->fallback_out_left);
    free(scratch->fallback_out_right);
    scratch->input_left = NULL;
    scratch->input_right = NULL;
    scratch->fallback_out_left = NULL;
    scratch->fallback_out_right = NULL;
    scratch->max_frames = 0;
    scratch->input_channels = 0;
    scratch->input_channel_mode = 0;
}

static inline void AidaApplyRealtimeEvents(AidaIosGraph *graph, const AURenderEvent *event) {
    while (event != NULL) {
        if (event->head.eventType == AURenderEventParameter ||
            event->head.eventType == AURenderEventParameterRamp) {
            uint32_t addr = (uint32_t)event->parameter.parameterAddress;
            float val = event->parameter.value;
            aidadx_ios_graph_set_param(graph, addr, val);
        }
        event = event->head.next;
    }
}

AUInternalRenderBlock AidaCreateInternalRenderBlock(
    AidaIosGraph *graph,
    AidaRenderScratch *scratch,
    AUHostMusicalContextBlock musicalContextBlock,
    AUHostTransportStateBlock transportStateBlock)
{
    AUHostMusicalContextBlock cachedMusical = [musicalContextBlock copy];
    AUHostTransportStateBlock cachedTransport = [transportStateBlock copy];

    return ^AUAudioUnitStatus(
        AudioUnitRenderActionFlags *actionFlags,
        const AudioTimeStamp *timestamp,
        AUAudioFrameCount frameCount,
        NSInteger outputBusNumber,
        AudioBufferList *outputData,
        const AURenderEvent *realtimeEventListHead,
        AURenderPullInputBlock __unsafe_unretained pullInputBlock)
    {
        (void)actionFlags;
        (void)outputBusNumber;

        if (graph == NULL || scratch == NULL || outputData == NULL || scratch->max_frames == 0) {
            return kAudioUnitErr_Uninitialized;
        }
        if (frameCount > scratch->max_frames) {
            return kAudioUnitErr_TooManyFramesToProcess;
        }

        if (realtimeEventListHead != NULL) {
            AidaApplyRealtimeEvents(graph, realtimeEventListHead);
        }

        if (cachedMusical != nil || cachedTransport != nil) {
            double tempo = 0.0;
            bool hasTempo = false;
            bool isPlaying = false;
            double currentBeat = 0.0;
            bool hasBeat = false;

            if (cachedMusical != nil) {
                double tsNum = 0.0;
                NSInteger tsDen = 0;
                NSInteger sampleOffset = 0;
                double cycleStart = 0.0;
                if (cachedMusical(&tempo, &tsNum, &tsDen, &currentBeat, &sampleOffset, &cycleStart)) {
                    if (tempo >= 20.0 && tempo <= 300.0) {
                        hasTempo = true;
                    }
                    if (isfinite(currentBeat)) {
                        hasBeat = true;
                    }
                }
            }
            if (cachedTransport != nil) {
                AUHostTransportStateFlags flags = 0;
                double samplePos = 0.0;
                double cycleStart = 0.0;
                double cycleEnd = 0.0;
                if (cachedTransport(&flags, &samplePos, &cycleStart, &cycleEnd)) {
                    isPlaying = (flags & AUHostTransportStateMoving) != 0;
                }
            }
            aidadx_ios_graph_set_transport_ex(graph, tempo, hasTempo, isPlaying, currentBeat, hasBeat);
        }

        scratch->render_calls += 1;

        /* Ensure host output buffer pointers are populated before pulling or writing. */
        uint32_t byteSize = frameCount * (uint32_t)sizeof(float);
        if (outputData->mNumberBuffers >= 1 && outputData->mBuffers[0].mData == NULL) {
            outputData->mBuffers[0].mData = scratch->fallback_out_left;
            outputData->mBuffers[0].mDataByteSize = byteSize;
        }
        if (outputData->mNumberBuffers >= 2 && outputData->mBuffers[1].mData == NULL) {
            outputData->mBuffers[1].mData = scratch->fallback_out_right;
            outputData->mBuffers[1].mDataByteSize = byteSize;
        }

        const float *inLeft = NULL;
        if (scratch->input_muted != 0) {
            scratch->last_peak_in = 0.0f;
        } else if (pullInputBlock != nil && scratch->input_channels >= 1) {
            struct {
                UInt32 mNumberBuffers;
                AudioBuffer mBuffers[kAidaMaxInputChannels];
            } pullList;
            UInt32 clampedChannels = (scratch->input_channels > kAidaMaxInputChannels)
                ? kAidaMaxInputChannels
                : scratch->input_channels;
            UInt32 numBufs = (clampedChannels > 2)
                ? clampedChannels
                : ((scratch->input_channels >= 2) ? 2 : 1);
            pullList.mNumberBuffers = numBufs;
            for (UInt32 i = 0; i < numBufs; ++i) {
                pullList.mBuffers[i].mNumberChannels = 1;
                pullList.mBuffers[i].mDataByteSize = byteSize;
                pullList.mBuffers[i].mData = scratch->input_channels_buf[i];
            }

            AudioUnitRenderActionFlags pullFlags = 0;
            AUAudioUnitStatus status = pullInputBlock(
                &pullFlags,
                timestamp,
                frameCount,
                0,
                (AudioBufferList *)&pullList);
            if (status != noErr && numBufs > 2) {
                numBufs = 2;
                pullList.mNumberBuffers = 2;
                for (UInt32 i = 0; i < 2; ++i) {
                    pullList.mBuffers[i].mNumberChannels = 1;
                    pullList.mBuffers[i].mDataByteSize = byteSize;
                    pullList.mBuffers[i].mData = scratch->input_channels_buf[i];
                }
                pullFlags = 0;
                status = pullInputBlock(
                    &pullFlags,
                    timestamp,
                    frameCount,
                    0,
                    (AudioBufferList *)&pullList);
            }
            if (status != noErr && numBufs > 1) {
                pullList.mNumberBuffers = 1;
                pullList.mBuffers[0].mNumberChannels = 1;
                pullList.mBuffers[0].mDataByteSize = byteSize;
                pullList.mBuffers[0].mData = scratch->input_channels_buf[0];
                pullFlags = 0;
                status = pullInputBlock(
                    &pullFlags,
                    timestamp,
                    frameCount,
                    0,
                    (AudioBufferList *)&pullList);
            }
            scratch->last_pull_status = (int32_t)status;
            if (status == noErr && pullList.mNumberBuffers >= 1 && pullList.mBuffers[0].mData != NULL) {
                const float *ch0 = (const float *)pullList.mBuffers[0].mData;
                const float *ch1 = (pullList.mNumberBuffers >= 2 && pullList.mBuffers[1].mData != NULL)
                    ? (const float *)pullList.mBuffers[1].mData
                    : NULL;
                uint32_t mode = scratch->input_channel_mode;
                if (mode == 0) {
                    if (ch1 != NULL) {
                        for (AUAudioFrameCount i = 0; i < frameCount; ++i) {
                            scratch->input_left[i] = ch0[i] + ch1[i];
                        }
                        inLeft = scratch->input_left;
                    } else {
                        inLeft = ch0;
                    }
                } else {
                    uint32_t chIdx = mode - 1;
                    if (chIdx < pullList.mNumberBuffers && pullList.mBuffers[chIdx].mData != NULL) {
                        inLeft = (const float *)pullList.mBuffers[chIdx].mData;
                    } else {
                        inLeft = ch0;
                    }
                }
                if (inLeft != NULL) {
                    float peak = 0.0f;
                    for (AUAudioFrameCount i = 0; i < frameCount; ++i) {
                        float a = inLeft[i] < 0.0f ? -inLeft[i] : inLeft[i];
                        if (a > peak) peak = a;
                    }
                    scratch->last_peak_in = peak;
                }
            }
        }

        if (scratch->test_tone_enabled != 0) {
            float phase = scratch->test_tone_phase;
            const float step = 2.0f * 3.14159265f * 220.0f / 48000.0f;
            for (AUAudioFrameCount i = 0; i < frameCount; ++i) {
                scratch->input_left[i] = 0.25f * __builtin_sinf(phase);
                phase += step;
                if (phase >= 6.2831853f) phase -= 6.2831853f;
            }
            scratch->test_tone_phase = phase;
            inLeft = scratch->input_left;
            scratch->last_peak_in = 0.25f;
        }

        float *outLeft = (outputData->mNumberBuffers >= 1)
            ? (float *)outputData->mBuffers[0].mData
            : scratch->fallback_out_left;
        float *outRight = (outputData->mNumberBuffers >= 2)
            ? (float *)outputData->mBuffers[1].mData
            : NULL;

        aidadx_ios_graph_process_stereo(graph, inLeft, outLeft, outRight, frameCount);
        if (outLeft != NULL) {
            float peakOut = 0.0f;
            for (AUAudioFrameCount i = 0; i < frameCount; ++i) {
                float a = outLeft[i] < 0.0f ? -outLeft[i] : outLeft[i];
                if (a > peakOut) peakOut = a;
            }
            scratch->last_peak_out = peakOut;
        }
        return noErr;
    };
}
