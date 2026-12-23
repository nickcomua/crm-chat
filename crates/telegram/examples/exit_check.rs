//! Opens TDLib, keeps it busy and ends the program while the receive thread
//! still runs, as the app does when the person quits. For a loop that counts
//! how often that ends in a crash; no account, no network.
#[allow(clippy::disallowed_methods)]
fn main() {
    let wait = std::env::args().nth(1).and_then(|ms| ms.parse().ok());
    let dir = std::env::temp_dir().join(format!("crm-chat-exit-{}", std::process::id()));
    let client = crm_chat_telegram::Client::open(dir.clone()).expect("opens");
    let busy = tdlib_rs::create_client();
    let runtime = tokio::runtime::Runtime::new().expect("a runtime");
    for _ in 0..4 {
        runtime.spawn(async move {
            loop {
                let _ = tdlib_rs::functions::get_option("version".into(), busy).await;
            }
        });
    }
    std::thread::sleep(std::time::Duration::from_millis(wait.unwrap_or(50)));
    let _ = std::fs::remove_dir_all(dir);
    std::mem::forget((client, runtime));
    std::process::exit(0);
}
