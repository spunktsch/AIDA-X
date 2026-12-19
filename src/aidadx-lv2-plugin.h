/*
 * AIDA-X — Header-Only C11 / C++17 LV2 ABI & Embedded Host Wrapper (TICKET-009)
 *Target platforms: Desktop LV2 hosts, MOD Dwarf (aarch64-linux-gnu), Arduino Portenta-X8
 * SPDX-License-Identifier: GPL-3.0-or-later
 */

#ifndef AIDAX_LV2_PLUGIN_H_INCLUDED
#define AIDAX_LV2_PLUGIN_H_INCLUDED

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/* ----------------------------------------------------------------------------------------------
 * Canonical DPF / AIDA-X LV2 URIs & Category
 * ---------------------------------------------------------------------------------------------- */

#define AIDAX_LV2_URI               "http://aidadsp.cc/plugins/aidadsp-bundle/rt-neural-loader"
#define AIDAX_LV2_UI_URI            "http://aidadsp.cc/plugins/aidadsp-bundle/rt-neural-loader#DPF_UI"
#define AIDAX_LV2_STATE_JSON_URI    "http://aidadsp.cc/plugins/aidadsp-bundle/rt-neural-loader#json"
#define AIDAX_LV2_STATE_CABINET_URI "http://aidadsp.cc/plugins/aidadsp-bundle/rt-neural-loader#cabinet"
#define AIDAX_LV2_PORT_GROUP_MONO   "http://aidadsp.cc/plugins/aidadsp-bundle/rt-neural-loader#portGroup_dpf_mono"
#define AIDAX_LV2_CATEGORY          "lv2:SimulatorPlugin"

/* ----------------------------------------------------------------------------------------------
 * Canonical 28-Port Index Map (1:1 with DistrhoPluginLV2.cpp / crates/aidadx_plugin/src/lv2.rs)
 * ---------------------------------------------------------------------------------------------- */

enum AidaXLv2PortIndex {
    AIDAX_LV2_PORT_AUDIO_IN_1        = 0,  /* lv2_audio_in_1  (AudioPort, InputPort)  */
    AIDAX_LV2_PORT_AUDIO_OUT_1       = 1,  /* lv2_audio_out_1 (AudioPort, OutputPort) */
    AIDAX_LV2_PORT_EVENTS_IN         = 2,  /* lv2_events_in   (AtomPort,  InputPort)  */
    AIDAX_LV2_PORT_EVENTS_OUT        = 3,  /* lv2_events_out  (AtomPort,  OutputPort) */

    /* 21 input ControlPorts (4..=24 = DPF parameters 0..=20) */
    AIDAX_LV2_PORT_ANTIALIASING      = 4,  /* %   [0 .. 100],   def 66.216 */
    AIDAX_LV2_PORT_PREGAIN           = 5,  /* dB  [-12 .. 12],  def 0      */
    AIDAX_LV2_PORT_NETBYPASS         = 6,  /* int [0 .. 1],     def 0      */
    AIDAX_LV2_PORT_EQBYPASS          = 7,  /* int [0 .. 1],     def 0      */
    AIDAX_LV2_PORT_EQPOS             = 8,  /* int [0=POST,1=PRE], def 0    */
    AIDAX_LV2_PORT_BASS              = 9,  /* dB  [-8 .. 8],    def 0      */
    AIDAX_LV2_PORT_BFREQ             = 10, /* Hz  [75 .. 600],  def 305    */
    AIDAX_LV2_PORT_MID               = 11, /* dB  [-8 .. 8],    def 0      */
    AIDAX_LV2_PORT_MFREQ             = 12, /* Hz  [150 .. 5000], def 750   */
    AIDAX_LV2_PORT_MIDQ              = 13, /* Q   [0.2 .. 5],   def 0.707  */
    AIDAX_LV2_PORT_MTYPE             = 14, /* int [0=PEAK,1=BP], def 0     */
    AIDAX_LV2_PORT_TREBLE            = 15, /* dB  [-8 .. 8],    def 0      */
    AIDAX_LV2_PORT_TFREQ             = 16, /* Hz  [1000 .. 4000], def 2000 */
    AIDAX_LV2_PORT_DEPTH             = 17, /* dB  [-8 .. 8],    def 0      */
    AIDAX_LV2_PORT_PRESENCE          = 18, /* dB  [-8 .. 8],    def 0      */
    AIDAX_LV2_PORT_MASTER            = 19, /* dB  [-15 .. 15],  def 0      */
    AIDAX_LV2_PORT_CABSIMBYPASS      = 20, /* int [0 .. 1],     def 0      */
    AIDAX_LV2_PORT_ENABLED           = 21, /* lv2_enabled: 1 = active, 0 = bypassed */
    AIDAX_LV2_PORT_PARAM1            = 22, /*     [0 .. 1],     def 0      */
    AIDAX_LV2_PORT_PARAM2            = 23, /*     [0 .. 1],     def 0      */
    AIDAX_LV2_PORT_DCBLOCKER         = 24, /* int [0 .. 1],     def 1      */

    /* 3 output ControlPorts (25..=27 = DPF output parameters 21..=23) */
    AIDAX_LV2_PORT_MODEL_IN_SIZE     = 25, /* ModelInSize [0 .. 3]         */
    AIDAX_LV2_PORT_METER_IN          = 26, /* MeterIn     [0 .. 2]         */
    AIDAX_LV2_PORT_METER_OUT         = 27, /* MeterOut    [0 .. 2]         */

    AIDAX_LV2_PORT_COUNT             = 28,
    AIDAX_LV2_CONTROL_FIRST          = 4,
    AIDAX_LV2_INPUT_PARAM_COUNT      = 21,
    AIDAX_LV2_TOTAL_PARAM_COUNT      = 24
};

/* ----------------------------------------------------------------------------------------------
 * Parameter Metadata Table (for headless embedded hosts on MOD Dwarf / Portenta-X8)
 * ---------------------------------------------------------------------------------------------- */

typedef struct AidaXLv2ParamSpec {
    uint32_t    port_index;
    const char* symbol;
    const char* name;
    const char* unit;
    float       default_value;
    float       min_value;
    float       max_value;
    bool        is_output;
    bool        is_integer;
    bool        is_toggled;
} AidaXLv2ParamSpec;

static const AidaXLv2ParamSpec kAidaXLv2ParamSpecs[AIDAX_LV2_TOTAL_PARAM_COUNT] = {
    {  4u, "ANTIALIASING", "ANTIALIASING",     "%",  66.216f,   0.0f,  100.0f, false, false, false },
    {  5u, "PREGAIN",      "INPUT",            "dB",  0.0f,   -12.0f,   12.0f, false, false, false },
    {  6u, "NETBYPASS",    "NETBYPASS",        "",    0.0f,     0.0f,    1.0f, false, true,  true  },
    {  7u, "EQBYPASS",     "EQBYPASS",         "",    0.0f,     0.0f,    1.0f, false, true,  true  },
    {  8u, "EQPOS",        "EQPOS",            "",    0.0f,     0.0f,    1.0f, false, true,  false },
    {  9u, "BASS",         "BASS",             "dB",  0.0f,    -8.0f,    8.0f, false, false, false },
    { 10u, "BFREQ",        "BFREQ",            "Hz", 305.0f,   75.0f,  600.0f, false, false, false },
    { 11u, "MID",          "MID",              "dB",  0.0f,    -8.0f,    8.0f, false, false, false },
    { 12u, "MFREQ",        "MFREQ",            "Hz", 750.0f,  150.0f, 5000.0f, false, false, false },
    { 13u, "MIDQ",         "MIDQ",             "",    0.707f,   0.2f,    5.0f, false, false, false },
    { 14u, "MTYPE",        "MTYPE",            "",    0.0f,     0.0f,    1.0f, false, true,  false },
    { 15u, "TREBLE",       "TREBLE",           "dB",  0.0f,    -8.0f,    8.0f, false, false, false },
    { 16u, "TFREQ",        "TFREQ",            "Hz", 2000.0f, 1000.0f, 4000.0f, false, false, false },
    { 17u, "DEPTH",        "DEPTH",            "dB",  0.0f,    -8.0f,    8.0f, false, false, false },
    { 18u, "PRESENCE",     "PRESENCE",         "dB",  0.0f,    -8.0f,    8.0f, false, false, false },
    { 19u, "MASTER",       "OUTPUT",           "dB",  0.0f,   -15.0f,   15.0f, false, false, false },
    { 20u, "CABSIMBYPASS", "CABSIMBYPASS",     "",    0.0f,     0.0f,    1.0f, false, true,  true  },
    { 21u, "lv2_enabled",  "Enabled",          "",    1.0f,     0.0f,    1.0f, false, true,  true  },
    { 22u, "PARAM1",       "PARAM1",           "",    0.0f,     0.0f,    1.0f, false, false, false },
    { 23u, "PARAM2",       "PARAM2",           "",    0.0f,     0.0f,    1.0f, false, false, false },
    { 24u, "DCBLOCKER",    "DCBLOCKER",        "",    1.0f,     0.0f,    1.0f, false, true,  true  },
    { 25u, "ModelInSize",  "Model Input Size", "",    0.0f,     0.0f,    3.0f, true,  false, false },
    { 26u, "MeterIn",      "Meter In",         "dB",  0.0f,     0.0f,    2.0f, true,  false, false },
    { 27u, "MeterOut",     "Meter Out",        "dB",  0.0f,     0.0f,    2.0f, true,  false, false }
};

/* ----------------------------------------------------------------------------------------------
 * Minimal Self-Contained LV2 Core C ABI (compatible with <lv2/core/lv2.h> when pre-included)
 * ---------------------------------------------------------------------------------------------- */

#if !defined(LV2_H_INCLUDED) && !defined(LV2_CORE_LV2_H)
typedef void* LV2_Handle;

typedef struct _LV2_Feature {
    const char* URI;
    void*       data;
} LV2_Feature;

typedef struct _LV2_Descriptor {
    const char* URI;
    LV2_Handle (*instantiate)(const struct _LV2_Descriptor* descriptor,
                              double                        sample_rate,
                              const char*                   bundle_path,
                              const LV2_Feature* const*     features);
    void (*connect_port)(LV2_Handle instance, uint32_t port, void* data_location);
    void (*activate)(LV2_Handle instance);
    void (*run)(LV2_Handle instance, uint32_t sample_count);
    void (*deactivate)(LV2_Handle instance);
    void (*cleanup)(LV2_Handle instance);
    const void* (*extension_data)(const char* uri);
} LV2_Descriptor;

const LV2_Descriptor* lv2_descriptor(uint32_t index);
#endif

/* ----------------------------------------------------------------------------------------------
 * Header-Only Embedded Host Wrapper (MOD Dwarf / Portenta-X8 / Custom C/C++ DSP Harnesses)
 * ---------------------------------------------------------------------------------------------- */

typedef struct AidaXLv2EmbeddedHost {
    const LV2_Descriptor* descriptor;
    LV2_Handle            handle;
    float                 controls[AIDAX_LV2_TOTAL_PARAM_COUNT];
} AidaXLv2EmbeddedHost;

static inline bool aidax_lv2_embedded_init(AidaXLv2EmbeddedHost* host,
                                           const LV2_Descriptor* desc,
                                           double                sample_rate,
                                           const char*           bundle_path)
{
    if (host == NULL || desc == NULL || desc->instantiate == NULL) {
        return false;
    }
    const LV2_Feature* empty_features[1] = { NULL };
    host->descriptor = desc;
    host->handle = desc->instantiate(
        desc,
        sample_rate,
        bundle_path != NULL ? bundle_path : "",
        empty_features);
    if (host->handle == NULL) {
        return false;
    }

    for (size_t i = 0; i < AIDAX_LV2_TOTAL_PARAM_COUNT; ++i) {
        host->controls[i] = kAidaXLv2ParamSpecs[i].default_value;
        desc->connect_port(
            host->handle,
            kAidaXLv2ParamSpecs[i].port_index,
            &host->controls[i]);
    }
    desc->connect_port(host->handle, AIDAX_LV2_PORT_EVENTS_IN, NULL);
    desc->connect_port(host->handle, AIDAX_LV2_PORT_EVENTS_OUT, NULL);

    if (desc->activate != NULL) {
        desc->activate(host->handle);
    }
    return true;
}

static inline void aidax_lv2_embedded_set_control(AidaXLv2EmbeddedHost* host,
                                                  uint32_t              port_index,
                                                  float                 value)
{
    if (host == NULL || port_index < AIDAX_LV2_CONTROL_FIRST
        || port_index >= AIDAX_LV2_PORT_MODEL_IN_SIZE) {
        return;
    }
    const size_t slot = (size_t)(port_index - AIDAX_LV2_CONTROL_FIRST);
    float clamped = value;
    if (clamped < kAidaXLv2ParamSpecs[slot].min_value) {
        clamped = kAidaXLv2ParamSpecs[slot].min_value;
    } else if (clamped > kAidaXLv2ParamSpecs[slot].max_value) {
        clamped = kAidaXLv2ParamSpecs[slot].max_value;
    }
    host->controls[slot] = clamped;
}

static inline void aidax_lv2_embedded_set_enabled(AidaXLv2EmbeddedHost* host, bool enabled)
{
    aidax_lv2_embedded_set_control(host, AIDAX_LV2_PORT_ENABLED, enabled ? 1.0f : 0.0f);
}

static inline void aidax_lv2_embedded_process(AidaXLv2EmbeddedHost* host,
                                              const float*          audio_in,
                                              float*                audio_out,
                                              uint32_t              frames)
{
    if (host == NULL || host->descriptor == NULL || host->handle == NULL) {
        return;
    }
    host->descriptor->connect_port(host->handle, AIDAX_LV2_PORT_AUDIO_IN_1, (void*)audio_in);
    host->descriptor->connect_port(host->handle, AIDAX_LV2_PORT_AUDIO_OUT_1, (void*)audio_out);
    host->descriptor->run(host->handle, frames);
}

static inline float aidax_lv2_embedded_get_output(const AidaXLv2EmbeddedHost* host,
                                                  uint32_t                    port_index)
{
    if (host == NULL || port_index < AIDAX_LV2_PORT_MODEL_IN_SIZE
        || port_index >= AIDAX_LV2_PORT_COUNT) {
        return 0.0f;
    }
    return host->controls[port_index - AIDAX_LV2_CONTROL_FIRST];
}

static inline void aidax_lv2_embedded_destroy(AidaXLv2EmbeddedHost* host)
{
    if (host == NULL || host->descriptor == NULL || host->handle == NULL) {
        return;
    }
    if (host->descriptor->deactivate != NULL) {
        host->descriptor->deactivate(host->handle);
    }
    if (host->descriptor->cleanup != NULL) {
        host->descriptor->cleanup(host->handle);
    }
    host->handle = NULL;
}

#ifdef __cplusplus
} /* extern "C" */
#endif

#endif /* AIDAX_LV2_PLUGIN_H_INCLUDED */
