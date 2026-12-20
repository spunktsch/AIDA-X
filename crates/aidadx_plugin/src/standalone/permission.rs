//! OS-level microphone / audio-input permission handling (`TICKET-010`).
//!
//! On macOS (`target_os = "macos"`), queries `AVCaptureDevice.authorizationStatus(for: .audio)`
//! (`AVMediaTypeAudio` = `"soun"`). Combined with `NSMicrophoneUsageDescription` in `Info.plist`
//! and `com.apple.security.device.audio-input` in `Entitlements.plist`, arming audio input via
//! `"Enable Audio Input"` checks authorization before opening the CoreAudio input stream (which
//! triggers the native macOS TCC consent dialog when `Undetermined`) and blocks capture cleanly
//! with an actionable message if `Denied` or `Restricted`.

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;

use aidadx_ui::model::MicrophonePermissionState;

/// Abstraction over OS microphone permission checks so headless unit tests can simulate
/// `Undetermined -> Granted` and `Undetermined -> Denied` transitions on any platform.
pub trait MicrophonePermissionBackend: Send + Sync {
    /// Queries the current OS microphone permission status without prompting.
    fn query(&self) -> MicrophonePermissionState;

    /// Prepares or requests OS microphone permission when the user clicks `"Enable Audio Input"`.
    fn request_on_enable(&self) -> MicrophonePermissionState;
}

/// Production OS microphone permission backend.
#[derive(Debug, Default)]
pub struct SystemMicrophonePermission;

impl MicrophonePermissionBackend for SystemMicrophonePermission {
    fn query(&self) -> MicrophonePermissionState {
        os_query_microphone_permission()
    }

    fn request_on_enable(&self) -> MicrophonePermissionState {
        os_request_microphone_permission()
    }
}

#[cfg(target_os = "macos")]
fn os_request_microphone_permission() -> MicrophonePermissionState {
    let cur = os_query_microphone_permission();
    if cur != MicrophonePermissionState::Undetermined {
        return cur;
    }

    use std::ffi::{c_char, c_void};
    use std::ptr;

    type CfStringRef = *const c_void;
    type CfAllocatorRef = *const c_void;
    const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
    const BLOCK_IS_GLOBAL: i32 = 1 << 28;

    #[repr(C)]
    struct BlockDescriptor {
        reserved: usize,
        size: usize,
    }

    #[repr(C)]
    struct GlobalBlock {
        isa: *const c_void,
        flags: i32,
        reserved: i32,
        invoke: extern "C" fn(*const GlobalBlock, bool),
        descriptor: *const BlockDescriptor,
    }

    // SAFETY: `_NSConcreteGlobalBlock` is only read by Objective-C runtime as a static immutable block isa.
    unsafe impl Sync for GlobalBlock {}

    extern "C" fn completion_noop(_block: *const GlobalBlock, _granted: bool) {}

    static DESCRIPTOR: BlockDescriptor = BlockDescriptor {
        reserved: 0,
        size: std::mem::size_of::<GlobalBlock>(),
    };

    #[allow(clashing_extern_declarations)]
    extern "C" {
        static _NSConcreteGlobalBlock: c_void;
        fn CFStringCreateWithCString(
            alloc: CfAllocatorRef,
            c_str: *const c_char,
            encoding: u32,
        ) -> CfStringRef;
        fn CFRelease(cf: *const c_void);
        fn objc_getClass(name: *const c_char) -> *const c_void;
        fn sel_registerName(name: *const c_char) -> *const c_void;
        fn objc_msgSend();
    }

    // SAFETY: Triggers `[AVCaptureDevice requestAccessForMediaType:@"soun" completionHandler:block]`
    // with an immutable `_NSConcreteGlobalBlock`. The result is observed asynchronously by
    // `StandaloneController::poll_telemetry()` so the main UI thread never deadlocks.
    unsafe {
        let cls = objc_getClass(c"AVCaptureDevice".as_ptr());
        if cls.is_null() {
            return MicrophonePermissionState::NotRequired;
        }
        let sel = sel_registerName(c"requestAccessForMediaType:completionHandler:".as_ptr());
        let media_type =
            CFStringCreateWithCString(ptr::null(), c"soun".as_ptr(), K_CF_STRING_ENCODING_UTF8);
        if media_type.is_null() {
            return MicrophonePermissionState::Undetermined;
        }

        let block = GlobalBlock {
            isa: &_NSConcreteGlobalBlock,
            flags: BLOCK_IS_GLOBAL,
            reserved: 0,
            invoke: completion_noop,
            descriptor: &DESCRIPTOR,
        };
        let msg_send: unsafe extern "C" fn(
            *const c_void,
            *const c_void,
            CfStringRef,
            *const GlobalBlock,
        ) = std::mem::transmute(objc_msgSend as *const ());
        msg_send(cls, sel, media_type, &block);
        CFRelease(media_type);
    }

    os_query_microphone_permission()
}

#[cfg(not(target_os = "macos"))]
fn os_request_microphone_permission() -> MicrophonePermissionState {
    os_query_microphone_permission()
}

#[cfg(target_os = "macos")]
fn os_query_microphone_permission() -> MicrophonePermissionState {
    use std::ffi::{c_char, c_void};
    use std::ptr;

    type CfStringRef = *const c_void;
    type CfAllocatorRef = *const c_void;
    const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;

    // `au.rs` declares the same Objective-C runtime symbols with typed `Class`/`Sel` aliases.
    #[allow(clashing_extern_declarations)]
    extern "C" {
        fn CFStringCreateWithCString(
            alloc: CfAllocatorRef,
            c_str: *const c_char,
            encoding: u32,
        ) -> CfStringRef;
        fn CFRelease(cf: *const c_void);
        fn objc_getClass(name: *const c_char) -> *const c_void;
        fn sel_registerName(name: *const c_char) -> *const c_void;
        fn objc_msgSend();
    }

    // SAFETY: Queries `[AVCaptureDevice authorizationStatusForMediaType:@"soun"]` using the
    // documented C ABI of Objective-C `objc_msgSend` cast to its exact signature
    // `(Class, SEL, NSString*) -> NSInteger`, releasing the temporary `CFStringRef` afterward.
    unsafe {
        let cls = objc_getClass(c"AVCaptureDevice".as_ptr());
        if cls.is_null() {
            return MicrophonePermissionState::NotRequired;
        }
        let sel = sel_registerName(c"authorizationStatusForMediaType:".as_ptr());
        let media_type =
            CFStringCreateWithCString(ptr::null(), c"soun".as_ptr(), K_CF_STRING_ENCODING_UTF8);
        if media_type.is_null() {
            return MicrophonePermissionState::Undetermined;
        }

        let msg_send: unsafe extern "C" fn(*const c_void, *const c_void, CfStringRef) -> isize =
            std::mem::transmute(objc_msgSend as *const ());
        let status = msg_send(cls, sel, media_type);
        CFRelease(media_type);

        match status {
            0 => MicrophonePermissionState::Undetermined,
            1 | 2 => MicrophonePermissionState::Denied,
            3 => MicrophonePermissionState::Granted,
            _ => MicrophonePermissionState::Undetermined,
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn os_query_microphone_permission() -> MicrophonePermissionState {
    MicrophonePermissionState::NotRequired
}

/// Deterministic mock microphone permission backend for headless tests.
#[derive(Debug, Clone)]
pub struct MockMicrophonePermission {
    current: Arc<AtomicU8>,
    on_request: Arc<AtomicU8>,
}

impl MockMicrophonePermission {
    pub fn new(
        initial: MicrophonePermissionState,
        after_request: MicrophonePermissionState,
    ) -> Self {
        Self {
            current: Arc::new(AtomicU8::new(encode_state(initial))),
            on_request: Arc::new(AtomicU8::new(encode_state(after_request))),
        }
    }

    pub fn set_current(&self, state: MicrophonePermissionState) {
        self.current.store(encode_state(state), Ordering::SeqCst);
    }
}

impl MicrophonePermissionBackend for MockMicrophonePermission {
    fn query(&self) -> MicrophonePermissionState {
        decode_state(self.current.load(Ordering::SeqCst))
    }

    fn request_on_enable(&self) -> MicrophonePermissionState {
        let cur = decode_state(self.current.load(Ordering::SeqCst));
        if cur == MicrophonePermissionState::Undetermined {
            let next = self.on_request.load(Ordering::SeqCst);
            self.current.store(next, Ordering::SeqCst);
            decode_state(next)
        } else {
            cur
        }
    }
}

const fn encode_state(state: MicrophonePermissionState) -> u8 {
    match state {
        MicrophonePermissionState::NotRequired => 0,
        MicrophonePermissionState::Undetermined => 1,
        MicrophonePermissionState::Granted => 2,
        MicrophonePermissionState::Denied => 3,
    }
}

const fn decode_state(raw: u8) -> MicrophonePermissionState {
    match raw {
        1 => MicrophonePermissionState::Undetermined,
        2 => MicrophonePermissionState::Granted,
        3 => MicrophonePermissionState::Denied,
        _ => MicrophonePermissionState::NotRequired,
    }
}
