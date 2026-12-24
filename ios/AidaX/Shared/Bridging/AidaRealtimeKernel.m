/*
 * Real-time C / Objective-C `AUInternalRenderBlock` implementation (`TICKET-011`, `TICKET-039`).
 *
 * Zero Swift ARC, zero heap allocations, zero locks inside the returned render block.
 */

#import "AidaRealtimeKernel.h"
#include <stdlib.h>
#include <string.h>

bool AidaRenderScratchInit(AidaRenderScratch *scratch, uint32_t max_frames) {
    if (scratch == NULL) {
        return false;
    }
    AidaRenderScratchFree(scratch);
    uint32_t cap = max_frames < 64 ? 64 : (max_frames > 8192 ? 8192 : max_frames);
    scratch->input_left = (float *)calloc(cap, sizeof(float));
    scratch->input_right = (float *)calloc(cap, sizeof(float));
    scratch->fallback_out_left = (float *)calloc(cap, sizeof(float));
    scratch->fallback_out_right = (float *)calloc(cap, sizeof(float));
    if (!scratch->input_left || !scratch->input_right ||
        !scratch->fallback_out_left || !scratch->fallback_out_right) {
        AidaRenderScratchFree(scratch);
        return false;
    }
    scratch->max_frames = cap;
    return true;
}

void AidaRenderScratchFree(AidaRenderScratch *scratch) {
    if (scratch == NULL) {
        return;
    }
    free(scratch->input_left);
    free(scratch->input_right);
    free(scratch->fallback_out_left);
    free(scratch->fallback_out_right);
    scratch->input_left = NULL;
    scratch->input_right = NULL;
    scratch->fallback_out_left = NULL;
    scratch->fallback_out_right = NULL;
    scratch->max_frames = 0;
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

            if (cachedMusical != nil) {
                double tsNum = 0.0;
                NSInteger tsDen = 0;
                double currentBeat = 0.0;
                NSInteger sampleOffset = 0;
                double cycleStart = 0.0;
                if (cachedMusical(&tempo, &tsNum, &tsDen, &currentBeat, &sampleOffset, &cycleStart) &&
                    tempo >= 20.0 && tempo <= 300.0) {
                    hasTempo = true;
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
            aidadx_ios_graph_set_transport(graph, tempo, hasTempo, isPlaying);
        }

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
        if (pullInputBlock != nil) {
            struct {
                UInt32 mNumberBuffers;
                AudioBuffer mBuffers[2];
            } pullList;
            pullList.mNumberBuffers = 2;
            pullList.mBuffers[0].mNumberChannels = 1;
            pullList.mBuffers[0].mDataByteSize = byteSize;
            pullList.mBuffers[0].mData = scratch->input_left;
            pullList.mBuffers[1].mNumberChannels = 1;
            pullList.mBuffers[1].mDataByteSize = byteSize;
            pullList.mBuffers[1].mData = scratch->input_right;

            AudioUnitRenderActionFlags pullFlags = 0;
            AUAudioUnitStatus status = pullInputBlock(
                &pullFlags,
                timestamp,
                frameCount,
                0,
                (AudioBufferList *)&pullList);
            if (status == noErr && pullList.mNumberBuffers >= 1 && pullList.mBuffers[0].mData != NULL) {
                inLeft = (const float *)pullList.mBuffers[0].mData;
            }
        }

        float *outLeft = (outputData->mNumberBuffers >= 1)
            ? (float *)outputData->mBuffers[0].mData
            : scratch->fallback_out_left;
        float *outRight = (outputData->mNumberBuffers >= 2)
            ? (float *)outputData->mBuffers[1].mData
            : NULL;

        aidadx_ios_graph_process_stereo(graph, inLeft, outLeft, outRight, frameCount);
        return noErr;
    };
}
