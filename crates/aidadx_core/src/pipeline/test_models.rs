//! Deterministic synthetic models for tests (unit and integration). Not part of the API.

/// An LSTM(`hidden`) + Dense(1) model with `input` inputs (1 = snapshot, 2/3 = PARAM1/
/// PARAM2 conditioned) in the Keras/AIDA-X JSON format, with pseudo-random weights.
pub fn lstm_json(input: usize, hidden: usize, seed: u64) -> String {
    let mut state = seed | 1;
    let mut next = move |scale: f32| {
        // xorshift64*
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        let v = (state.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) as f32 / (1u64 << 24) as f32;
        (v * 2.0 - 1.0) * scale
    };
    let mut mat = |rows: usize, cols: usize, scale: f32| {
        let rows: Vec<String> = (0..rows)
            .map(|_| {
                let r: Vec<String> = (0..cols).map(|_| next(scale).to_string()).collect();
                format!("[{}]", r.join(","))
            })
            .collect();
        format!("[{}]", rows.join(","))
    };
    let g = 4 * hidden;
    let scale = 1.5 / (hidden as f32).sqrt();
    let kernel = mat(input, g, 1.0);
    let recurrent = mat(hidden, g, scale);
    let bias = mat(1, g, 0.3);
    let bias = &bias[1..bias.len() - 1]; // 1-D
    let dense = mat(hidden, 1, scale);
    let dense_bias = mat(1, 1, 0.1);
    let dense_bias = &dense_bias[1..dense_bias.len() - 1];
    format!(
        r#"{{"in_shape":[null,null,{input}],"layers":[
{{"type":"lstm","activation":"","shape":[null,null,{hidden}],"weights":[{kernel},{recurrent},{bias}]}},
{{"type":"dense","activation":"","shape":[null,null,1],"weights":[{dense},{dense_bias}]}}]}}"#
    )
}

/// Deterministic valid RTNeural-loadable WaveNet (`A1`, `A2`, or `A2Nano`) `.aidax` JSON
/// with exact [`crate::model::wavenet_expected_weight_count`] weights and optional extra
/// top-level JSON fields merged into the root object.
pub fn wavenet_json(
    topology: crate::model::WaveNetTopology,
    input_size: usize,
    seed: u64,
    extra: Option<serde_json::Value>,
) -> String {
    use crate::model::wavenet::{
        wavenet_expected_weight_count, WaveNetTopology, WAVENET_A1_DILATIONS, WAVENET_A1_KERNELS,
        WAVENET_A2_DILATIONS, WAVENET_A2_KERNELS,
    };

    let mut state = seed | 1;
    let mut next = move |scale: f32| {
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        let v = (state.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) as f32 / (1u64 << 24) as f32;
        (v * 2.0 - 1.0) * scale
    };

    let num_weights = wavenet_expected_weight_count(topology, input_size);
    let mut weights: Vec<f32> = Vec::with_capacity(num_weights);
    for _ in 0..num_weights.saturating_sub(1) {
        weights.push(next(0.02));
    }
    weights.push(0.02); // head_scale

    let layers = match topology {
        WaveNetTopology::A1 => serde_json::json!([
            {
                "type": "wavenet-layer-array",
                "input_size": input_size,
                "condition_size": input_size,
                "channels": 16,
                "head_size": 8,
                "kernel_sizes": WAVENET_A1_KERNELS,
                "dilations": WAVENET_A1_DILATIONS,
                "head_kernel_size": 1,
                "head_dilation": 1,
                "head_bias": false,
                "activation": "tanh"
            },
            {
                "type": "wavenet-layer-array",
                "input_size": 16,
                "condition_size": input_size,
                "channels": 8,
                "head_size": 1,
                "kernel_sizes": WAVENET_A1_KERNELS,
                "dilations": WAVENET_A1_DILATIONS,
                "head_kernel_size": 1,
                "head_dilation": 1,
                "head_bias": true,
                "activation": "tanh"
            }
        ]),
        WaveNetTopology::A2 => serde_json::json!([
            {
                "type": "wavenet-layer-array",
                "input_size": input_size,
                "condition_size": input_size,
                "channels": 8,
                "head_size": 1,
                "kernel_sizes": WAVENET_A2_KERNELS,
                "dilations": WAVENET_A2_DILATIONS,
                "head_kernel_size": 16,
                "head_dilation": 1,
                "head_bias": true,
                "activation": "leaky_relu",
                "activation_alpha": 0.1
            }
        ]),
        WaveNetTopology::A2Nano => serde_json::json!([
            {
                "type": "wavenet-layer-array",
                "input_size": input_size,
                "condition_size": input_size,
                "channels": 3,
                "head_size": 1,
                "kernel_sizes": WAVENET_A2_KERNELS,
                "dilations": WAVENET_A2_DILATIONS,
                "head_kernel_size": 16,
                "head_dilation": 1,
                "head_bias": true,
                "activation": "leaky_relu",
                "activation_alpha": 0.1
            }
        ]),
    };

    let mut root = serde_json::json!({
        "architecture": "wavenet",
        "in_shape": [null, null, input_size],
        "head_scale": 0.02,
        "samplerate": 48000,
        "layers": layers,
        "weights": weights,
    });

    if let (Some(dst), Some(serde_json::Value::Object(src))) = (root.as_object_mut(), extra) {
        for (k, v) in src {
            dst.insert(k, v);
        }
    }

    serde_json::to_string(&root).expect("serialize synthetic WaveNet JSON")
}

/// Deterministic stacked 2- or 3-layer GRU/LSTM + Dense(1) JSON with optional settled
/// initial state vectors (`[h0]` for GRU, `[h0, c0]` for LSTM).
pub fn stacked_rnn_json(
    layer_type: crate::model::types::LayerType,
    hidden: usize,
    num_layers: usize,
    input_size: usize,
    with_settled_state: bool,
    seed: u64,
) -> String {
    use crate::model::types::LayerType;

    fn next_val(state: &mut u64, scale: f32) -> f32 {
        *state ^= *state >> 12;
        *state ^= *state << 25;
        *state ^= *state >> 27;
        let v = (state.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) as f32 / (1u64 << 24) as f32;
        (v * 2.0 - 1.0) * scale
    }
    fn mat(state: &mut u64, rows: usize, cols: usize, scale: f32) -> serde_json::Value {
        let data: Vec<Vec<f32>> = (0..rows)
            .map(|_| (0..cols).map(|_| next_val(state, scale)).collect())
            .collect();
        serde_json::json!(data)
    }
    fn vec1d(state: &mut u64, len: usize, scale: f32) -> serde_json::Value {
        let data: Vec<f32> = (0..len).map(|_| next_val(state, scale)).collect();
        serde_json::json!(data)
    }

    let mut state = seed | 1;
    let gates = layer_type.gate_count();
    let g = gates * hidden;
    let scale = 0.5 / (hidden as f32).sqrt();
    let mut layers = Vec::with_capacity(num_layers + 1);

    for layer_idx in 0..num_layers {
        let in_dim = if layer_idx == 0 { input_size } else { hidden };
        let mut weights = vec![
            mat(&mut state, in_dim, g, scale),
            mat(&mut state, hidden, g, scale),
            match layer_type {
                LayerType::Gru => mat(&mut state, 2, g, 0.1),
                LayerType::Lstm => vec1d(&mut state, g, 0.1),
                LayerType::Dense => vec1d(&mut state, hidden, 0.1),
            },
        ];
        if with_settled_state {
            match layer_type {
                LayerType::Gru => {
                    weights.push(vec1d(&mut state, hidden, 0.05));
                }
                LayerType::Lstm => {
                    weights.push(vec1d(&mut state, hidden, 0.05));
                    weights.push(vec1d(&mut state, hidden, 0.05));
                }
                LayerType::Dense => {}
            }
        }
        layers.push(serde_json::json!({
            "type": layer_type.to_string(),
            "activation": "",
            "shape": [null, null, hidden],
            "weights": weights,
        }));
    }

    layers.push(serde_json::json!({
        "type": "dense",
        "activation": "",
        "shape": [null, null, 1],
        "weights": [mat(&mut state, hidden, 1, scale), vec1d(&mut state, 1, 0.05)],
    }));

    let root = serde_json::json!({
        "in_shape": [null, null, input_size],
        "samplerate": 48000,
        "layers": layers,
    });
    serde_json::to_string(&root).expect("serialize synthetic stacked RNN JSON")
}
