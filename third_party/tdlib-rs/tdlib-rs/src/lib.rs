// Copyright 2020 - developers of the `grammers` project.
// Copyright 2021 - developers of the `tdlib-rs` project.
// Copyright 2024 - developers of the `tgt` and `tdlib-rs` projects.
//
// Licensed under the Apache License, Version 2.0 <LICENSE-APACHE or
// https://www.apache.org/licenses/LICENSE-2.0> or the MIT license
// <LICENSE-MIT or https://opensource.org/licenses/MIT>, at your
// option. This file may not be copied, modified, or distributed
// except according to those terms.
pub mod build;
mod generated;
mod observer;
mod payload;
mod tdjson;

pub use generated::{enums, functions, types};

use enums::Update;
use once_cell::sync::Lazy;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::sync::atomic::{AtomicU32, Ordering};

static EXTRA_COUNTER: AtomicU32 = AtomicU32::new(0);
/// The `@extra` of [`wake_receive`], whose answer nobody waits for.
const WAKE: &str = "wake";
static OBSERVER: Lazy<observer::Observer> = Lazy::new(observer::Observer::new);

/// Create a TdLib client returning its id. Note that to start receiving
/// updates for a client you need to send at least a request with it first.
pub fn create_client() -> i32 {
    tdjson::create_client()
}

/// Runs a request through `td_execute`. Only the generated `*_sync`
/// functions call this, for definitions TDLib documents as "Can be called
/// synchronously".
///
/// TDLib frees the response buffer on the next `receive` or `execute`, so the
/// response is copied before returning.
pub(crate) fn execute_request(request: Value) -> Value {
    tdjson::execute(&request.to_string())
        .and_then(|response| payload::parse(&response))
        .unwrap_or_else(|| request_failed("TDLib did not answer a synchronous request"))
}

/// Receive a single update or response from TdLib. If it's an update, it
/// returns a tuple with the `Update` and the associated `client_id`.
/// Note that to start receiving updates for a client you need to send
/// at least a request with it first.
pub fn receive() -> Option<(Update, i32)> {
    tdjson::receive(2.0).as_deref().and_then(decode_incoming)
}

/// crm-chat: one raw payload, waiting at most `timeout` seconds. With 0.0
/// this never blocks, which is how the single-threaded wasm build drains
/// TDLib. `None` means TDLib had nothing ready; pass a payload to
/// [`decode_incoming`].
pub fn receive_payload(timeout: f64) -> Option<String> {
    tdjson::receive(timeout)
}

/// crm-chat: ends a `receive` that is waiting, at once. TDLib answers a request
/// to a client that cannot exist with an error and opens no client for it.
#[cfg(not(target_os = "emscripten"))]
pub fn wake_receive() {
    let request = serde_json::json!({"@type": "getOption", "name": "version", "@extra": WAKE});
    tdjson::send_last(-1, request.to_string());
}

/// crm-chat: from now on requests go nowhere and wait for good, but for
/// [`wake_receive`] and [`send_close`]. Returns when no request is being
/// handed to TDLib any more. For the end of the program, before TDLib's
/// statics are destroyed: a request after that aborts it.
#[cfg(not(target_os = "emscripten"))]
pub fn shut() {
    tdjson::shut();
}

/// crm-chat: the id of the last client made, 0 before the first. TDLib counts
/// them from 1, so this names them all.
#[cfg(not(target_os = "emscripten"))]
pub fn newest_client() -> i32 {
    tdjson::newest_client()
}

/// crm-chat: `callback` gets TDLib's last message, on the thread that failed,
/// right before TDLib aborts the program. It may hold ids and must not call
/// TDLib. One callback per program.
#[cfg(not(target_os = "emscripten"))]
pub fn on_fatal(callback: extern "C" fn(std::os::raw::c_int, *const std::os::raw::c_char)) {
    tdjson::on_fatal(callback);
}

/// crm-chat: asks a client to close, for a caller that takes the payloads
/// itself (`receive_payload`) and waits for `authorizationStateClosed` there.
#[cfg(not(target_os = "emscripten"))]
pub fn send_close(client_id: i32) {
    let request = serde_json::json!({"@type": "close"});
    tdjson::send_last(client_id, request.to_string());
}

/// crm-chat: seconds until TDLib's scheduler wants the next receive. Only the
/// emscripten build has a scheduler on the caller's thread.
#[cfg(target_os = "emscripten")]
pub fn main_timeout() -> f64 {
    tdjson::main_timeout()
}

/// crm-chat: hands requests queued since the last call to TDLib. On emscripten
/// requests are not sent to TDLib directly; call this before each
/// [`receive_payload`], never while one is running.
#[cfg(target_os = "emscripten")]
pub fn flush_sends() {
    tdjson::flush_sends()
}

/// crm-chat: on emscripten, `waker` runs whenever a request is queued, so the
/// receive loop can hand it to TDLib at once instead of at its next poll.
#[cfg(target_os = "emscripten")]
pub fn set_send_waker(waker: fn()) {
    tdjson::set_send_waker(waker)
}

/// Decodes one TDLib JSON payload.
///
/// A request response (`@extra`) is delivered to its waiter and yields `None`.
/// Malformed JSON, a missing client id, and an unknown update also yield `None`.
/// Nothing from the payload is written to the log.
pub fn decode_incoming(response_str: &str) -> Option<(Update, i32)> {
    let Some(response) = payload::parse(response_str) else {
        log::warn!("dropped a TDLib payload that could not be read");
        // Whoever asked is not to wait for good.
        if let Some(extra) = payload::extra(response_str) {
            let mut failed = request_failed("TDLib's answer could not be read");
            failed["@extra"] = Value::from(extra);
            OBSERVER.notify(failed);
        }
        return None;
    };
    if response.get("@extra").and_then(Value::as_str) == Some(WAKE) {
        return None;
    }
    if response.get("@extra").is_some() {
        OBSERVER.notify(response);
        return None;
    }
    let Some(client_id) = response
        .get("@client_id")
        .and_then(Value::as_i64)
        .and_then(|client_id| i32::try_from(client_id).ok())
    else {
        log::warn!("dropped a TDLib update without a client id");
        return None;
    };
    match payload::roomy(|| serde_json::from_value(response)) {
        Ok(update) => Some((update, client_id)),
        Err(_) => {
            log::warn!("dropped a TDLib update that could not be decoded");
            None
        }
    }
}

pub(crate) async fn send_request(client_id: i32, mut request: Value) -> Value {
    let extra = EXTRA_COUNTER.fetch_add(1, Ordering::Relaxed);
    request["@extra"] = Value::from(extra);

    let receiver = OBSERVER.subscribe(extra);
    tdjson::send(client_id, request.to_string());

    receiver
        .await
        .unwrap_or_else(|_| request_failed("TDLib dropped the request"))
}

/// A local error in TDLib's own `error` shape. The message is fixed text,
/// never request or response contents.
fn request_failed(message: &str) -> Value {
    serde_json::json!({"@type": "error", "code": 500, "message": message})
}

fn decode_error(response: Value) -> types::Error {
    serde_json::from_value(response).unwrap_or(types::Error {
        code: 500,
        message: "TDLib returned an error that could not be decoded".into(),
    })
}

/// Decodes a typed result. An `error` response, or a response that does not
/// match the result type, is returned as `Err` instead of panicking.
pub(crate) fn decode_response<T: DeserializeOwned>(response: Value) -> Result<T, types::Error> {
    if response["@type"] == "error" {
        return Err(decode_error(response));
    }
    payload::roomy(|| serde_json::from_value(response)).map_err(|_| types::Error {
        code: 500,
        message: "TDLib returned a response that could not be decoded".into(),
    })
}

/// Decodes a result whose TL type is `Ok`.
pub(crate) fn decode_ok(response: Value) -> Result<(), types::Error> {
    if response["@type"] == "error" {
        return Err(decode_error(response));
    }
    Ok(())
}
