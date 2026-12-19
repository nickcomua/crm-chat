//! The receiver against Mozilla's real push service: registers a channel,
//! sends itself an `aes128gcm` push through the endpoint (with `curl`), and
//! decrypts it. Needs the network, so it is ignored by default:
//!
//!   cargo test -p crm-chat-webpush --features receiver -- --ignored

#![cfg(feature = "receiver")]

use std::time::Duration;

use crm_chat_webpush::autopush::Receiver;
use crm_chat_webpush::{decrypt, encrypt_aes128gcm, Keys};

#[tokio::test]
#[ignore = "talks to push.services.mozilla.com"]
async fn a_push_through_mozilla_arrives_and_decrypts() {
    let receiver = Receiver::connect().await.expect("connects");
    let channel = receiver.register().await.expect("registers");
    assert!(channel.endpoint.starts_with("https://"), "{channel:?}");
    let keys = Keys::generate().expect("keys");
    let sender = Keys::generate().expect("keys");
    let sealed = encrypt_aes128gcm(
        b"hello through autopush",
        keys.public_bytes(),
        keys.auth_bytes(),
        &sender.private_bytes(),
        &[3u8; 16],
        4096,
    )
    .expect("seals");
    let body = std::env::temp_dir().join(format!("webpush-live-{}", channel.id));
    std::fs::write(&body, &sealed).expect("body written");
    let status = std::process::Command::new("curl")
        .args(["-sS", "-o", "/dev/null", "-w", "%{http_code}", "-X", "POST"])
        .args(["-H", "TTL: 60", "-H", "Content-Encoding: aes128gcm"])
        .arg("--data-binary")
        .arg(format!("@{}", body.display()))
        .arg(&channel.endpoint)
        .output()
        .expect("curl runs");
    let _ = std::fs::remove_file(&body);
    let code = String::from_utf8_lossy(&status.stdout).to_string();
    assert!(code.starts_with('2'), "the push service answered {code}");
    let push = receiver
        .next(Duration::from_secs(30))
        .await
        .expect("a push within 30 s");
    assert_eq!(push.channel, channel.id);
    let plain = decrypt(&push.sealed(), &keys).expect("decrypts");
    assert_eq!(plain, b"hello through autopush");
    receiver.unregister(&channel.id);
}
