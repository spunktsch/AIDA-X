/*
 * AIDA-X iOS AUv3 & Standalone C-ABI Header (`crates/aidadx_ios/include/aidadx_ios.h`)
 *
 * Exposes:
 *  - Comp 3 HiDPI PNG plate & TrueType TTF font byte-slice accessors (`TICKET-014`)
 *  - Dynamic `AUParameterTree` introspection directly from `aidadx_core::pipeline`
 *    (legacy `0..=23` + extended DSP/FX `24..=75`: Gate, Tuner, Stereo Delay, Vintage Reverb)
 *  - Lock-free real-time stereo `AudioGraph` DSP (`create`, `destroy`, `prepare`, `reset`,
 *    `process_stereo`), atomic parameter & transport bridges, PDC latency query, 60 fps
 *    meters + Gate/Tuner/Delay/Reverb telemetry polling, background `.json`/`.aidax`/`.wav`/`.flac`
 *    file loading, and JSON `fullState` serialization (`TICKET-011`, `TICKET-039`).
 */

#ifndef AIDADX_IOS_H
#define AIDADX_IOS_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Opaque handle owning the real-time AudioGraph, lock-free parameter/transport bridge, and FileLoader. */
typedef struct AidaIosGraph AidaIosGraph;

/* Static metadata for one AIDA-X parameter (`0..=23` legacy or `24..=75` extended). */
typedef struct AidaIosParamDescriptor {
    uint32_t address;
    char symbol[32];
    char name[32];
    char unit[16];
    float min_value;
    float max_value;
    float default_value;
    uint32_t enum_count;
    bool is_output;
    bool is_boolean;
    bool is_integer;
    bool is_bypass;
    bool is_automatable;
} AidaIosParamDescriptor;

/* 60 fps UI meter ballistics & ModelInputSize lock snapshot. */
typedef struct AidaIosMeterSnapshot {
    float in_db;
    float in_normalized;
    uint8_t in_color;   /* 0 = Green (#A4F44D), 1 = Yellow (#F4F14D), 2 = Red (#F44D50) */
    float out_db;
    float out_normalized;
    uint8_t out_color;  /* 0 = Green (#A4F44D), 1 = Yellow (#F4F14D), 2 = Red (#F44D50) */
    uint8_t model_input_size; /* 0 = Error, 1 = Snapshot, 2 = WithOneParam, 3 = WithTwoParams */
    bool param1_locked;
    bool param2_locked;
    char in_db_text[16];
    char out_db_text[16];
} AidaIosMeterSnapshot;

/* Extended 60 fps UI telemetry snapshot (meters, Gate, Tuner, Delay/Reverb tails, transport, PDC). */
typedef struct AidaIosTelemetrySnapshot {
    AidaIosMeterSnapshot meters;
    float gate_gr_db;
    float gate_key_db;
    uint8_t gate_state;        /* 0 = Closed, 1 = HoldRelease, 2 = Open */
    float tuner_freq_hz;
    float tuner_cents;
    float tuner_clarity;
    int32_t tuner_midi_note;   /* -1 = unlocked/cleared */
    bool tuner_locked;
    float delay_tail_level;
    float reverb_tail_level;
    double active_bpm;
    bool host_playing;
    uint32_t latency_samples;
    double sample_rate;
} AidaIosTelemetrySnapshot;

/* --- Embedded Comp 3 Asset Slice Accessors (TICKET-014) --- */
bool aidadx_ios_plate_png(uint8_t plate_index, const uint8_t **out_ptr, size_t *out_len);
bool aidadx_ios_font_ttf(uint8_t font_index, const uint8_t **out_ptr, size_t *out_len);

/* --- Single-Source AUParameterTree Introspection & Formatting --- */
uint32_t aidadx_ios_param_count(void);
uint32_t aidadx_ios_extended_param_count(void);
bool aidadx_ios_param_descriptor(uint32_t index, AidaIosParamDescriptor *out_desc);
bool aidadx_ios_extended_param_descriptor(uint32_t slot, AidaIosParamDescriptor *out_desc);
size_t aidadx_ios_param_enum_label(uint32_t index,
                                   uint32_t enum_index,
                                   char *out_buf,
                                   size_t buf_cap);
size_t aidadx_ios_extended_param_enum_label(uint32_t address,
                                            uint32_t enum_index,
                                            char *out_buf,
                                            size_t buf_cap);
size_t aidadx_ios_format_param_value(uint32_t index,
                                     float plain_value,
                                     char *out_buf,
                                     size_t buf_cap);
float aidadx_ios_plain_to_normalized(uint32_t index, float plain_value);
float aidadx_ios_normalized_to_plain(uint32_t index, float normalized);

/* --- Graph Lifecycle & Real-Time Audio Render Block --- */
AidaIosGraph *aidadx_ios_graph_create(double sample_rate, uint32_t max_block_size);
void aidadx_ios_graph_destroy(AidaIosGraph *handle);
void aidadx_ios_graph_prepare(AidaIosGraph *handle, double sample_rate, uint32_t max_block_size);
void aidadx_ios_graph_reset(AidaIosGraph *handle);
void aidadx_ios_graph_process_stereo(AidaIosGraph *handle,
                                     const float *in_left,
                                     float *out_left,
                                     float *out_right,
                                     uint32_t frames);

/* --- Wait-Free Parameters (`0..=75`), Transport, PDC Latency & 60 fps Telemetry --- */
bool aidadx_ios_graph_set_param(const AidaIosGraph *handle, uint32_t address, float plain_value);
float aidadx_ios_graph_get_param(const AidaIosGraph *handle, uint32_t address);
void aidadx_ios_graph_set_transport(const AidaIosGraph *handle,
                                    double tempo_bpm,
                                    bool has_tempo,
                                    bool is_playing);
bool aidadx_ios_graph_set_manual_bpm(const AidaIosGraph *handle, double bpm);
uint32_t aidadx_ios_graph_latency_samples(const AidaIosGraph *handle);
uint8_t aidadx_ios_graph_model_input_size(const AidaIosGraph *handle);
bool aidadx_ios_graph_poll_meters(const AidaIosGraph *handle, AidaIosMeterSnapshot *out_snapshot);
bool aidadx_ios_graph_poll_telemetry(const AidaIosGraph *handle,
                                     AidaIosTelemetrySnapshot *out_snapshot);

/* --- Background Model / Cabinet IR Loading & JSON fullState Persistence --- */
bool aidadx_ios_graph_load_model(const AidaIosGraph *handle, const char *utf8_path);
bool aidadx_ios_graph_load_cabinet(const AidaIosGraph *handle, const char *utf8_path);
size_t aidadx_ios_graph_active_file_path(const AidaIosGraph *handle,
                                         uint8_t slot,
                                         char *out_buf,
                                         size_t buf_cap);
size_t aidadx_ios_graph_last_load_error(const AidaIosGraph *handle,
                                        char *out_buf,
                                        size_t buf_cap);
size_t aidadx_ios_graph_save_state_json(const AidaIosGraph *handle,
                                        char *out_buf,
                                        size_t buf_cap);
bool aidadx_ios_graph_load_state_json(const AidaIosGraph *handle, const char *json_utf8);

/* --- Active Model Metadata & Spatial IR Grid State (M1b) --- */
typedef struct AidaIosSpatialIrState {
    uint8_t ir_mic1_type;
    uint8_t ir_mic2_type;
    uint8_t ir1_axes;
    uint8_t ir2_axes;
} AidaIosSpatialIrState;

bool aidadx_ios_graph_spatial_ir_state(const AidaIosGraph *handle,
                                       AidaIosSpatialIrState *out_state);
size_t aidadx_ios_graph_active_model_metadata_json(const AidaIosGraph *handle,
                                                   char *out_buf,
                                                   size_t buf_cap);

/* --- Companion Capture Pre-Flight & Remote GPU Training (RunPod / EI / PRD-02 Portal, M5) --- */
size_t aidadx_ios_capture_preflight_json(const char *wav_path_utf8,
                                         const char *input_preset_utf8,
                                         double min_secs,
                                         bool allow_clipping,
                                         char *out_buf,
                                         size_t buf_cap);
size_t aidadx_ios_train_submit_json(const char *backend_cfg_json,
                                    const char *request_json,
                                    char *out_buf,
                                    size_t buf_cap);
size_t aidadx_ios_train_poll_json(const char *backend_cfg_json,
                                  const char *handle_json,
                                  char *out_buf,
                                  size_t buf_cap);
bool aidadx_ios_train_cancel(const char *backend_cfg_json, const char *handle_json);
bool aidadx_ios_train_pull_and_load(const AidaIosGraph *graph,
                                    const char *backend_cfg_json,
                                    const char *handle_json,
                                    const char *dest_aidax_path_utf8);

#ifdef __cplusplus
}
#endif

#endif /* AIDADX_IOS_H */
