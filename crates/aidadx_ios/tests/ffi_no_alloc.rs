//! Real-time zero-allocation proof for the iOS `AUInternalRenderBlock` FFI path (`TICKET-011`).
//!
//! Uses a thread-local `CountingAllocator` (`#[global_allocator]`, matching `pipeline_no_alloc.rs`)
//! to prove that `aidadx_ios_graph_process_stereo`, `aidadx_ios_graph_set_param`,
//! `aidadx_ios_graph_get_param`, and `aidadx_ios_graph_model_input_size` perform **zero heap
//! allocations and zero deallocations**.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::ffi::CString;
use std::time::{Duration, Instant};

use aidadx_core::pipeline::{ModelInputSize, ParameterIndex};
use aidadx_ios::{
    aidadx_ios_graph_create, aidadx_ios_graph_destroy, aidadx_ios_graph_get_param,
    aidadx_ios_graph_model_input_size, aidadx_ios_graph_preload_cabinet_slot,
    aidadx_ios_graph_preload_model_slot, aidadx_ios_graph_process_stereo,
    aidadx_ios_graph_select_cabinet_slot, aidadx_ios_graph_select_model_slot,
    aidadx_ios_graph_set_param,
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
fn ios_auv3_render_block_and_atomic_param_ffi_never_allocate_or_free() {
    let graph = aidadx_ios_graph_create(48_000.0, 256);
    assert!(!graph.is_null());

    let in_buf = [0.15_f32; 128];
    let mut out_l = [0.0_f32; 128];
    let mut out_r = [0.0_f32; 128];

    // Wait for initial bundled model & IR handoff before activating the allocation counter.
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
    // Pump several extra blocks to ensure cabinet convolver handoff has also settled.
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
            let gain = -6.0 + (step as f32) * 0.18;
            let cutoff = 200.0 + (step as f32) * 5.0;
            unsafe {
                aidadx_ios_graph_set_param(graph, ParameterIndex::INLEVEL as u32, gain);
                aidadx_ios_graph_set_param(graph, ParameterIndex::BASSFREQ as u32, cutoff);
                aidadx_ios_graph_set_param(
                    graph,
                    ParameterIndex::GLOBALBYPASS as u32,
                    if step % 16 == 15 { 1.0 } else { 0.0 },
                );
                let _ = aidadx_ios_graph_get_param(graph, ParameterIndex::MeterOut as u32);
                let _ = aidadx_ios_graph_model_input_size(graph);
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

    assert_eq!(allocs, 0, "AUv3 FFI render path allocated {allocs} times");
    assert_eq!(frees, 0, "AUv3 FFI render path freed {frees} times");

    unsafe {
        aidadx_ios_graph_destroy(graph);
    }
}

#[test]
fn preloaded_slot_switching_publishes_lock_free_with_zero_rt_allocations() {
    let graph = aidadx_ios_graph_create(48_000.0, 256);
    assert!(!graph.is_null());

    let default_c = CString::new("default").unwrap();
    // Preload slots 0 and 1 off the RT thread.
    assert!(unsafe { aidadx_ios_graph_preload_model_slot(graph, 0, default_c.as_ptr()) });
    assert!(unsafe { aidadx_ios_graph_preload_model_slot(graph, 1, default_c.as_ptr()) });
    assert!(unsafe { aidadx_ios_graph_preload_cabinet_slot(graph, 0, default_c.as_ptr()) });
    assert!(unsafe { aidadx_ios_graph_preload_cabinet_slot(graph, 1, default_c.as_ptr()) });
    // Bounds & empty-slot checks.
    assert!(!unsafe { aidadx_ios_graph_preload_model_slot(graph, 8, default_c.as_ptr()) });
    assert!(!unsafe { aidadx_ios_graph_select_model_slot(graph, 5) });
    assert!(!unsafe { aidadx_ios_graph_select_cabinet_slot(graph, 5) });

    // Switch slots (off-RT UI thread) -> publishes into lock-free Handoff slots.
    assert!(unsafe { aidadx_ios_graph_select_model_slot(graph, 0) });
    assert!(unsafe { aidadx_ios_graph_select_cabinet_slot(graph, 0) });

    let in_buf = [0.12_f32; 128];
    let mut out_l = [0.0_f32; 128];
    let mut out_r = [0.0_f32; 128];

    // Consuming the freshly published Handoff slots in the RT callback must perform 0 allocs & 0 frees!
    let (allocs1, frees1, ()) = count_allocs(|| {
        for _ in 0..8 {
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
    });
    assert_eq!(allocs1, 0, "RT consume of preloaded slot 0 must not allocate");
    assert_eq!(frees1, 0, "RT consume of preloaded slot 0 must not free");

    // Switch to slot 1 and back to slot 0 (reusing RAM-cached data, zero disk I/O).
    assert!(unsafe { aidadx_ios_graph_select_model_slot(graph, 1) });
    assert!(unsafe { aidadx_ios_graph_select_cabinet_slot(graph, 1) });
    let (allocs2, frees2, ()) = count_allocs(|| {
        for _ in 0..8 {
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
    });
    assert_eq!(allocs2, 0, "RT consume of preloaded slot 1 must not allocate");
    assert_eq!(frees2, 0, "RT consume of preloaded slot 1 must not free");
    assert!(out_l.iter().all(|s| s.is_finite()) && out_r.iter().all(|s| s.is_finite()));

    assert!(unsafe { aidadx_ios_graph_select_model_slot(graph, 0) });
    assert!(unsafe { aidadx_ios_graph_select_cabinet_slot(graph, 0) });

    unsafe {
        aidadx_ios_graph_destroy(graph);
    }
}
