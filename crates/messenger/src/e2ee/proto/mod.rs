//! Meta's encrypted-message payloads ("Armadillo"), as prost types.
//!
//! The `.proto` files in `crates/messenger/proto/` were written out from
//! the protobuf specs Messenger's web client carries (its `WA*.pb` modules)
//! by a generator run in that client. The Rust here is generated from them
//! with prost-build (0.14) and checked in, so the build needs no protoc:
//!
//! ```text
//! protogen crates/messenger/proto crates/messenger/src/e2ee/proto \
//!   WACommon.proto WAMsgTransport.proto WAMsgApplication.proto \
//!   WAConsumerApplication.proto WAMediaTransport.proto
//! ```
//!
//! (`protogen` is a five-line program calling `prost_build::Config::
//! compile_protos`, run with protoc on the PATH.)

#![allow(clippy::all, clippy::pedantic, missing_docs, rustdoc::all)]

pub mod wa_common {
    include!("wa_common.rs");
}
pub mod wa_consumer_application {
    include!("wa_consumer_application.rs");
}
pub mod wa_media_transport {
    include!("wa_media_transport.rs");
}
pub mod wa_msg_application {
    include!("wa_msg_application.rs");
}
pub mod wa_msg_transport {
    include!("wa_msg_transport.rs");
}
/// The login payload. `WAWa5.proto` is a hand-trimmed copy of the web
/// client's spec (its enum fields kept as varints).
pub mod wa_wa5 {
    include!("wa_wa5.rs");
}
