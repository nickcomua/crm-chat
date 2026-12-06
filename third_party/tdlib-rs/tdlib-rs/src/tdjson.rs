// Copyright 2020 - developers of the `grammers` project.
// Copyright 2021 - developers of the `tdlib-rs` project.
// Copyright 2024 - developers of the `tgt` project.
//
// Licensed under the Apache License, Version 2.0 <LICENSE-APACHE or
// https://www.apache.org/licenses/LICENSE-2.0> or the MIT license
// <LICENSE-MIT or https://opensource.org/licenses/MIT>, at your
// option. This file may not be copied, modified, or distributed
// except according to those terms.
use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_double, c_int};

unsafe extern "C" {
    fn td_create_client_id() -> c_int;
    fn td_send(client_id: c_int, request: *const c_char);
    fn td_receive(timeout: c_double) -> *const c_char;
    fn td_execute(request: *const c_char) -> *const c_char;
}

// crm-chat: shim in libtdwasm.a, td::ConcurrentScheduler's
// emscripten_get_main_timeout (see nix/tdlib-wasm-static.nix).
#[cfg(target_os = "emscripten")]
unsafe extern "C" {
    fn crm_td_main_timeout() -> c_double;
}

#[cfg(target_os = "emscripten")]
pub(crate) fn main_timeout() -> f64 {
    unsafe { crm_td_main_timeout() }
}

pub(crate) fn create_client() -> i32 {
    unsafe { td_create_client_id() }
}

#[cfg(not(target_os = "emscripten"))]
pub(crate) fn send(client_id: i32, request: String) {
    let cstring = CString::new(request).unwrap();
    unsafe { td_send(client_id, cstring.as_ptr()) }
}

// crm-chat: on emscripten TDLib runs on the caller's thread, and `td_receive`
// may be suspended (JSPI) in the middle of TDLib's scheduler while other tasks
// run. A request sent then must not reach TDLib until the receive returns, so
// requests are queued here and handed to TDLib by `flush_sends`, which the
// receive loop calls before each `td_receive`.
#[cfg(target_os = "emscripten")]
thread_local! {
    static PENDING: std::cell::RefCell<Vec<(i32, CString)>> = const { std::cell::RefCell::new(Vec::new()) };
    static SEND_WAKER: std::cell::Cell<Option<fn()>> = const { std::cell::Cell::new(None) };
}

#[cfg(target_os = "emscripten")]
pub(crate) fn set_send_waker(waker: fn()) {
    SEND_WAKER.with(|slot| slot.set(Some(waker)));
}

#[cfg(target_os = "emscripten")]
pub(crate) fn send(client_id: i32, request: String) {
    let cstring = CString::new(request).unwrap();
    PENDING.with(|pending| pending.borrow_mut().push((client_id, cstring)));
    if let Some(waker) = SEND_WAKER.with(std::cell::Cell::get) {
        waker();
    }
}

#[cfg(target_os = "emscripten")]
pub(crate) fn flush_sends() {
    let pending = PENDING.with(|pending| std::mem::take(&mut *pending.borrow_mut()));
    for (client_id, request) in pending {
        unsafe { td_send(client_id, request.as_ptr()) }
    }
}

pub(crate) fn receive(timeout: f64) -> Option<String> {
    unsafe {
        td_receive(timeout)
            .as_ref()
            .map(|response| CStr::from_ptr(response).to_string_lossy().into_owned())
    }
}

/// Synchronously runs a request TDLib documents as safe to call without a client.
///
/// TDLib invalidates the returned pointer on the next `td_receive` or `td_execute`,
/// so the response is copied before this returns. Do not call it while `receive` runs.
pub(crate) fn execute(request: &str) -> Option<String> {
    let cstring = CString::new(request).ok()?;
    unsafe {
        let response = td_execute(cstring.as_ptr());
        if response.is_null() {
            return None;
        }
        Some(CStr::from_ptr(response).to_string_lossy().into_owned())
    }
}
