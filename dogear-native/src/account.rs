//! A single macOS event-loop connection. Secrets stay inside the system bridge.
use dogear_core::AppState;
use std::ffi::{c_char, CStr, CString};

extern "C" {
    fn de_connect();
    fn de_disconnect();
    fn de_account_init();
    fn de_event() -> *const c_char;
    fn de_sync(message: *const c_char);
}

pub fn init() {
    unsafe { de_account_init() }
}
pub fn connect() {
    unsafe { de_connect() }
}
pub fn disconnect() {
    unsafe { de_disconnect() }
}
pub fn send(message: &str) -> bool {
    let Ok(message) = CString::new(message) else {
        return false;
    };
    unsafe { de_sync(message.as_ptr()) }
    true
}

pub fn poll(state: &AppState) {
    // Limit work per frame if another page of a large library arrives.
    for _ in 0..8 {
        let p = unsafe { de_event() };
        if p.is_null() {
            break;
        }
        // The pointer stays valid until the next de_event call.
        let bytes = unsafe { CStr::from_ptr(p) }.to_bytes();
        let Ok(event) = serde_json::from_slice::<serde_json::Value>(bytes) else {
            continue;
        };
        if let Some(request) = event["request"].as_str() {
            state.site_replied(
                request,
                event["status"].as_u64().unwrap_or_default() as u16,
                event["body"].as_str().unwrap_or_default(),
            );
        } else if let Some(error) = event["error"].as_str() {
            state.connection_error(error);
        } else if event["changed"] == true {
            state.connection_changed();
        } else if event["refresh"] == true {
            state.site_ready();
        }
    }
}
