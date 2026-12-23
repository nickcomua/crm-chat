//! A signed-in account behind a proxy, for strace (docs/plans/tdlib-network.md).
//! It does what the lines on its input say, so that whoever runs it can put
//! proxies up and take them away between them, and prints counts and states
//! only. It reads; it sends and marks nothing.

use std::io::BufRead;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use crm_chat_core::{Connection, Proxy, ProxyKind, ProxyList};
use tdlib_rs::{enums, functions};

use crate::{Client, Phase};

const ID: &str = "b";

fn list(kind: &str, port: &str, secret: &str) -> ProxyList {
    ProxyList {
        proxies: vec![Proxy {
            kind: match kind {
                "socks5" => ProxyKind::Socks5,
                "http" => ProxyKind::Http,
                _ => ProxyKind::Secret,
            },
            server: "127.0.0.1".into(),
            port: port.parse().expect("a port"),
            user: String::new(),
            password: String::new(),
            secret: secret.into(),
        }],
        using: Some(0),
    }
}

async fn wait(client: &Client, limit: Duration) -> String {
    let started = Instant::now();
    loop {
        let now = client.connection(ID);
        if matches!(now, Ok(Connection::Ready)) || started.elapsed() > limit {
            return format!("{now:?} after {} ms", started.elapsed().as_millis());
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

async fn histories(client: &Client) -> String {
    let chats = client.chat_previews(ID).await.unwrap_or_default();
    let mut read = 0;
    for chat in chats.iter().take(5) {
        let asked = client.messages(ID, &chat.id, None);
        if let Ok(Ok(messages)) = tokio::time::timeout(Duration::from_secs(10), asked).await {
            read += messages.len();
        }
    }
    format!("{} chats, {read} messages", chats.len())
}

/// Small chat photos anew: files have connections of their own.
async fn photos(client: &Client, client_id: i32) -> String {
    let chats = client.chat_previews(ID).await.unwrap_or_default();
    let (mut asked, mut came) = (0, 0);
    for file in chats.iter().filter_map(|chat| chat.photo).take(4) {
        asked += 1;
        let _ = functions::delete_file(file, client_id).await;
        let load = functions::download_file(file, 32, 0, 0, true, client_id);
        if let Ok(Ok(enums::File::File(file))) =
            tokio::time::timeout(Duration::from_secs(15), load).await
        {
            came += i32::from(file.local.is_downloading_completed);
        }
    }
    format!("{came} of {asked} photos")
}

async fn stored(client_id: i32) -> Vec<(i32, bool)> {
    match functions::get_proxies(client_id).await {
        Ok(enums::AddedProxies::AddedProxies(found)) => found
            .proxies
            .iter()
            .map(|proxy| (proxy.id, proxy.is_enabled))
            .collect(),
        Err(_) => panic!("the stored proxies cannot be read"),
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "run by hand under strace, on a test account"]
async fn a_signed_in_account_goes_by_its_proxy_only() {
    let root = PathBuf::from(std::env::var("TRACE_ROOT").expect("TRACE_ROOT"));
    let api_id: i32 = std::env::var("TG_ID").expect("TG_ID").parse().unwrap();
    let api_hash = std::env::var("TG_HASH").expect("TG_HASH");
    let client = Client::open(root).unwrap();
    let mut client_id = 0;
    for line in std::io::stdin().lock().lines() {
        let line = line.unwrap();
        let words: Vec<&str> = line.split(' ').collect();
        let said = match words[..] {
            ["proxy", kind, port, secret] => {
                let set = client.set_proxies(list(kind, port, secret)).await;
                format!("{:?}", set.map(drop))
            }
            ["none"] => format!(
                "{:?}",
                client.set_proxies(ProxyList::default()).await.map(drop)
            ),
            // Not `restore_accounts`: that sends what waits in the outbox.
            ["open"] => {
                client_id = client.ensure(ID, api_id, &api_hash).await.unwrap();
                let phase = client
                    .wait_until(client_id, Duration::from_secs(30), |_, phase| {
                        !matches!(phase, Phase::Opening)
                    })
                    .await;
                format!("signed in: {}", matches!(phase, Ok(Phase::Ready)))
            }
            ["wait", seconds] => wait(&client, Duration::from_secs(seconds.parse().unwrap())).await,
            ["history"] => histories(&client).await,
            ["photos"] => photos(&client, client_id).await,
            // As when the machine changes its network.
            ["network"] => format!(
                "{:?}",
                functions::set_network_type(Some(enums::NetworkType::Other), client_id)
                    .await
                    .is_ok()
            ),
            ["stored"] => {
                let found = stored(client_id).await;
                let on = found.iter().filter(|(_, on)| *on).count();
                format!("{} stored, {on} in use", found.len())
            }
            ["clean"] => {
                let _ = functions::disable_proxy(client_id).await;
                for (id, _) in stored(client_id).await {
                    let _ = functions::remove_proxy(id, client_id).await;
                }
                format!("{} left", stored(client_id).await.len())
            }
            ["close"] => {
                client.close_account(ID).await;
                "closed".into()
            }
            _ => panic!("what is {:?}?", words[0]),
        };
        println!("\n@{} {said}", words[0]);
    }
}
