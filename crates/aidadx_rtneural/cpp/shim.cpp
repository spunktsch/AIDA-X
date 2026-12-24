// C ABI around RTNeural for the Rust port of AIDA-X.
//
// The model types are NOT copied: this file includes the C++ plugin's own
// `src/model_variant.hpp` (std::variant of the 54 RTNeural::ModelT types +
// NullModel, and `custom_model_creator`), so both implementations always run
// exactly the same compile-time networks. The per-model weight loading and
// forward loops live in `shim_impl.hpp` and are instantiated in `parts/`.
//
// Rules for every exported function:
//   * no C++ exception ever crosses the FFI boundary (all entry points are
//     noexcept and catch everything),
//   * `aidadx_rt_process` / `aidadx_rt_reset` never allocate.

#include <algorithm>
#include <cstddef>
#include <cstdio>
#include <cstring>
#include <exception>
#include <new>
#include <string>
#include <type_traits>
#include <variant>

#include "shim_impl.hpp" // includes model_variant.hpp

namespace
{
struct ShimError
{
    std::string msg;
};

void write_error(char* buf, size_t len, const char* msg) noexcept
{
    if (buf == nullptr || len == 0)
        return;
    const size_t n = std::min(len - 1, std::strlen(msg));
    std::memcpy(buf, msg, n);
    buf[n] = '\0';
}

[[noreturn]] void fail(const std::string& msg)
{
    throw ShimError { msg };
}

const nlohmann::json& require_array(const nlohmann::json& j, size_t size, const std::string& what)
{
    if (! j.is_array())
        fail(what + ": expected an array");
    if (j.size() != size)
        fail(what + ": expected " + std::to_string(size) + " entries, got " + std::to_string(j.size()));
    return j;
}

void require_numbers(const nlohmann::json& j, size_t size, const std::string& what)
{
    require_array(j, size, what);
    for (const auto& v : j)
        if (! v.is_number())
            fail(what + ": non-numeric weight");
}

void require_matrix(const nlohmann::json& j, size_t rows, size_t cols, const std::string& what)
{
    require_array(j, rows, what);
    for (size_t r = 0; r < rows; ++r)
        require_numbers(j[r], cols, what + "[" + std::to_string(r) + "]");
}

int last_dim(const nlohmann::json& shape, const std::string& what)
{
    if (! shape.is_array() || shape.empty() || ! shape.back().is_number_integer())
        fail(what + ": shape must end with an integer");
    return shape.back().get<int>();
}

// RTNeural's loaders trust the JSON (e.g. Dense bias is read through a raw
// pointer, a wrong input size silently leaves the weights at zero), so check
// every shape up front. Mirrors the Rust-side validation in aidadx_core.
void validate(const nlohmann::json& model)
{
    if (! model.is_object())
        fail("model JSON must be an object");

    // WaveNet models use "layer_arrays" and are validated by try_wavenet_model() in model_variant.hpp.
    if (model.contains("architecture") && model.at("architecture").is_string()
        && model.at("architecture").get<std::string>() == "wavenet")
    {
        return;
    }

    const int in = last_dim(model.at("in_shape"), "in_shape");
    if (in < 1 || in > MAX_INPUT_SIZE)
        fail("unsupported input size " + std::to_string(in));

    const auto& layers = model.at("layers");
    if (! layers.is_array() || layers.size() < 2 || layers.size() > 4)
        fail("layers must contain 1..3 recurrent layers plus 1 dense layer");

    const size_t num_rnn = layers.size() - 1;
    std::string expected_type;
    int expected_h = 0;
    for (size_t i = 0; i < num_rnn; ++i)
    {
        const auto& rnn = layers[i];
        const auto type = rnn.at("type").get<std::string>();
        const bool gru = type == "gru";
        if (! gru && type != "lstm")
            fail("recurrent layer must be gru or lstm, got " + type);
        const int h = last_dim(rnn.at("shape"), "rnn shape");
        if (h < 1)
            fail("invalid hidden size");
        if (i == 0)
        {
            expected_type = type;
            expected_h = h;
        }
        else if (type != expected_type || h != expected_h)
        {
            fail("stacked recurrent layers must share the same type and hidden size");
        }
        const size_t layer_in = static_cast<size_t>(i == 0 ? in : expected_h);
        const size_t gh = static_cast<size_t>((gru ? 3 : 4) * h);
        const auto& w = rnn.at("weights");
        if (! w.is_array() || w.size() < 3)
            fail(type + " weights: expected at least 3 arrays (kernel, recurrent, bias)");
        require_matrix(w[0], layer_in, gh, "kernel");
        require_matrix(w[1], static_cast<size_t>(h), gh, "recurrent kernel");
        if (gru)
            require_matrix(w[2], 2, gh, "gru bias");
        else
            require_numbers(w[2], gh, "lstm bias");
    }

    const auto& dense = layers[num_rnn];
    if (dense.at("type").get<std::string>() != "dense" || last_dim(dense.at("shape"), "dense shape") != 1)
        fail("final layer must be dense with 1 output");
    const auto& dw = dense.at("weights");
    if (! dw.is_array() || dw.size() < 2)
        fail("dense weights: expected at least 2 arrays");
    require_matrix(dw[0], static_cast<size_t>(expected_h), 1, "dense kernel");
    require_numbers(dw[1], 1, "dense bias");
}
} // namespace

struct AidadxRtModel
{
    ModelVariantType variant;
    int warmup_samples = 0;
};

extern "C" {

/// Builds a model from UTF-8 JSON (`json` need not be NUL-terminated).
/// Returns NULL on failure and writes a NUL-terminated message to `err`.
AidadxRtModel* aidadx_rt_create(const char* json, size_t json_len, char* err, size_t err_len) noexcept
{
    if (json == nullptr)
    {
        write_error(err, err_len, "null JSON pointer");
        return nullptr;
    }
    AidadxRtModel* model = nullptr;
    try
    {
        const auto model_json = nlohmann::json::parse(json, json + json_len);
        validate(model_json);

        model = new AidadxRtModel();
        if (! custom_model_creator(model_json, model->variant))
            fail("unable to identify a known model architecture");

        std::visit(
            [&model_json, model](auto&& m) {
                using M = std::decay_t<decltype(m)>;
                if constexpr (! std::is_same_v<M, NullModel>)
                    aidadx::load_model(m, model_json);
                model->warmup_samples = model_warmup_samples<M>(model_json);
            },
            model->variant);
        return model;
    }
    catch (const ShimError& e)
    {
        write_error(err, err_len, e.msg.c_str());
    }
    catch (const std::exception& e)
    {
        write_error(err, err_len, e.what());
    }
    catch (...)
    {
        write_error(err, err_len, "unknown C++ exception");
    }
    delete model;
    return nullptr;
}

/// Index into `ModelVariantType` (1..=99, 0 = NullModel); 1..=54 match
/// `ModelArch::ALL` in aidadx_core, 55..=90 stacked RNNs, 91..=99 WaveNets.
int aidadx_rt_variant_index(const AidadxRtModel* model) noexcept
{
    return model == nullptr ? -1 : static_cast<int>(model->variant.index());
}

/// Network input size (1 = audio only, 2/3 = audio + params).
int aidadx_rt_input_size(const AidadxRtModel* model) noexcept
{
    if (model == nullptr)
        return 0;
    return std::visit([](const auto& m) { return static_cast<int>(std::decay_t<decltype(m)>::input_size); },
                      model->variant);
}

/// Samples of silence to run after reset() so the model starts settled
/// (from upstream `model_warmup_samples()`).
int aidadx_rt_warmup_samples(const AidadxRtModel* model) noexcept
{
    return model == nullptr ? 0 : model->warmup_samples;
}

/// Configures CubicInterp sample-rate correction for recurrent layers.
/// May allocate if the delay line grows, so call off the audio thread when possible.
void aidadx_rt_prepare(AidadxRtModel* model, double host_sample_rate, double model_sample_rate) noexcept
{
    if (model == nullptr)
        return;
    try
    {
        std::visit(
            [host_sample_rate, model_sample_rate](auto&& m) {
                prepare_model_samplerate(m, host_sample_rate, model_sample_rate);
            },
            model->variant);
    }
    catch (...)
    {
    }
}

/// Clears the recurrent/convolutional state. Real-time safe.
void aidadx_rt_reset(AidadxRtModel* model) noexcept
{
    if (model == nullptr)
        return;
    try
    {
        std::visit(
            [](auto&& m) {
                if constexpr (! std::is_same_v<std::decay_t<decltype(m)>, NullModel>)
                    m.reset();
            },
            model->variant);
    }
    catch (...)
    {
    }
}

/// Raw network forward for `n` samples: out[i] = net(in[i], param1, param2).
/// `in` and `out` may be the same buffer. param1/param2 are only used by 2-/3-input
/// models. No gains, no skip. Real-time safe (no allocation, no locks).
void aidadx_rt_process(AidadxRtModel* model, const float* in, float* out, size_t n, float param1, float param2) noexcept
{
    if (model == nullptr || in == nullptr || out == nullptr)
        return;
    try
    {
        std::visit(
            [=](auto&& m) {
                using M = std::decay_t<decltype(m)>;
                if constexpr (std::is_same_v<M, NullModel>)
                    std::fill(out, out + n, 0.0f);
                else
                    aidadx::process_model(m, in, out, n, param1, param2);
            },
            model->variant);
    }
    catch (...)
    {
        std::fill(out, out + n, 0.0f);
    }
}

void aidadx_rt_destroy(AidadxRtModel* model) noexcept
{
    delete model;
}

} // extern "C"
