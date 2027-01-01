//! A Web Push receiver on this computer, in Rust: what a network pushes,
//! seen without a phone (as `integration/push-probe/run.sh`, without the
//! JVM).
//!
//! ```text
//! cargo run -p crm-chat-webpush --features receiver --example probe -- OUT [MINUTES]
//! ```
//!
//! Connects to Mozilla's push service as Sunup does, makes one address and
//! its keys, and writes the address to `OUT/address.json` (what
//! `push_check register` takes). Each push that comes within `MINUTES`
//! (10 by default) is decrypted and written to `OUT/push-N.json`; the
//! terminal gets only when it came, its encoding, its size, whether it
//! decrypted, and the names of its JSON fields, never its contents. Pushes
//! hold message contents: keep `OUT` private and use test accounts.

use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crm_chat_webpush::autopush::Receiver;
use crm_chat_webpush::{decrypt, Keys};

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let out = PathBuf::from(args.next().ok_or("usage: probe OUT [MINUTES]")?);
    let minutes: u64 = args
        .next()
        .map_or(Ok(10), |m| m.parse())
        .map_err(|_| "MINUTES is a number")?;
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    std::fs::set_permissions(&out, std::fs::Permissions::from_mode(0o700))
        .map_err(|e| e.to_string())?;

    let receiver = Receiver::connect().await.map_err(|e| e.text().to_owned())?;
    let keys = Keys::generate().map_err(|e| e.text().to_owned())?;
    let channel = receiver.register().await.map_err(|e| e.text().to_owned())?;
    let address = serde_json::json!({
        "endpoint": channel.endpoint,
        "p256dh": keys.p256dh(),
        "auth": keys.auth(),
    });
    std::fs::write(out.join("address.json"), address.to_string()).map_err(|e| e.to_string())?;
    println!(
        "probe: address written at {} ms; waiting {minutes} min",
        now_ms()
    );

    let until = Instant::now() + Duration::from_secs(minutes * 60);
    let mut count = 0;
    while let Some(left) = until.checked_duration_since(Instant::now()) {
        let Some(push) = receiver.next(left).await else {
            break;
        };
        count += 1;
        let opened = decrypt(&push.sealed(), &keys);
        let fields = opened
            .as_ref()
            .ok()
            .and_then(|plain| serde_json::from_slice::<serde_json::Value>(plain).ok())
            .and_then(|value| {
                value
                    .as_object()
                    .map(|o| o.keys().cloned().collect::<Vec<_>>())
            })
            .unwrap_or_default();
        println!(
            "probe: push {count} at {} ms, {}, {} bytes, {}, fields {:?}",
            now_ms(),
            push.encoding(),
            push.data.len(),
            if opened.is_ok() {
                "decrypted"
            } else {
                "did not decrypt"
            },
            fields,
        );
        if let Ok(plain) = opened {
            let file = out.join(format!("push-{count}.json"));
            std::fs::write(&file, plain).map_err(|e| e.to_string())?;
        }
    }
    println!("probe: {count} pushes");
    Ok(())
}
