//! Reaching Telegram through a proxy (`proxy`): SOCKS5, HTTP and Telegram's
//! own MTProto proxies, for every account of the root alike.
//!
//! The rule: with a proxy chosen, nothing goes to Telegram past it.
//!
//! - The list is this app's (`.proxies.json` in the root). Each TDLib client
//!   is given the one in use before its parameters, so TDLib takes it up
//!   while it starts, before it asks Telegram anything; TDLib also stores it
//!   and starts with it the next time.
//! - A client that does not take it has its network taken away
//!   (`networkTypeNone`), and gets it back only with a proxy it takes, or
//!   once the person chose to go without.
//! - A file that cannot be read is no "no proxy": every client stays off
//!   the network until a list is saved again.
//!
//! Our TDLib is patched to resolve no names (docs/plans/tdlib-network.md),
//! so a proxy is an IP address. A name is looked up only when the person
//! asks for that ([`Client::look_up_proxy`]): the DNS server learns it.
//!
//! The browser's TDLib has no proxies, so the web shell offers none.

use std::io::ErrorKind;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crm_chat_core::{Proxy, ProxyKind, ProxyList};
use tdlib_rs::{enums, functions, types};

use crate::rt::{self, blocking};
use crate::{public_error, Client, Shared};

pub(crate) const KINDS: &[ProxyKind] = &[ProxyKind::Secret, ProxyKind::Socks5, ProxyKind::Http];

/// How long a proxy being tried may take.
const TRY: Duration = Duration::from_secs(15);

/// The data center a proxy is tried against: any will do.
const TRY_DC: i32 = 2;

const UNREADABLE: &str = "The saved proxies cannot be read, so Telegram stays offline. \
                          Choose a proxy again, or none.";

fn path(root: &Path) -> PathBuf {
    root.join(".proxies.json")
}

/// The saved list; none saved is an empty one, one that cannot be read an
/// error.
fn read(root: &Path) -> Result<ProxyList, String> {
    match std::fs::read(path(root)) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|_| UNREADABLE.into()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(ProxyList::default()),
        Err(_) => Err(UNREADABLE.into()),
    }
}

/// Whole or not at all, and for this user only: it may hold a password.
fn write(root: &Path, list: &ProxyList) -> std::io::Result<()> {
    std::fs::create_dir_all(root)?;
    let bytes = serde_json::to_vec(list).expect("a list serializes");
    crm_chat_network::whole::write(&path(root), &bytes)
}

fn is_secret(secret: &str) -> bool {
    // Hexadecimal, or base64 as links have it.
    secret.len() >= 22
        && secret
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"+/-_=".contains(&byte))
}

/// What TDLib is given; what it cannot take is refused here in words.
fn td_proxy(proxy: &Proxy) -> Result<types::Proxy, String> {
    let server = proxy.server.trim();
    let address = server.trim_matches(['[', ']']);
    if address.parse::<IpAddr>().is_err() {
        return Err(
            "The proxy's address must be numbers, such as 192.0.2.1. Look the name up first."
                .into(),
        );
    }
    if proxy.port == 0 {
        return Err("The proxy needs a port.".into());
    }
    let r#type = match proxy.kind {
        ProxyKind::Socks5 => enums::ProxyType::Socks5(types::ProxyTypeSocks5 {
            username: proxy.user.clone(),
            password: proxy.password.clone(),
        }),
        ProxyKind::Http => enums::ProxyType::Http(types::ProxyTypeHttp {
            username: proxy.user.clone(),
            password: proxy.password.clone(),
            http_only: false,
        }),
        ProxyKind::Secret => {
            let secret = proxy.secret.trim();
            if !is_secret(secret) {
                return Err("This is not an MTProto proxy's secret.".into());
            }
            enums::ProxyType::Mtproto(types::ProxyTypeMtproto {
                secret: secret.into(),
            })
        }
    };
    Ok(types::Proxy {
        server: address.into(),
        port: i32::from(proxy.port),
        r#type,
    })
}

/// Gives one client the list's proxy, or none. An error leaves the client
/// without a network.
async fn give(client_id: i32, list: Result<ProxyList, String>) -> Result<(), String> {
    let given = match list {
        Ok(list) => match list.in_use() {
            Some(proxy) => match td_proxy(proxy) {
                Ok(proxy) => functions::add_proxy(proxy, true, String::new(), client_id)
                    .await
                    .map(drop)
                    .map_err(public_error),
                Err(error) => Err(error),
            },
            None => functions::disable_proxy(client_id)
                .await
                .map(drop)
                .map_err(public_error),
        },
        Err(error) => Err(error),
    };
    if given.is_err() {
        let _ = functions::set_network_type(Some(enums::NetworkType::None), client_id).await;
    }
    given
}

/// Gives a client the proxy at its start. Asked before TDLib has its
/// parameters, so its first poll sends the request ahead of them.
pub(crate) async fn at_start(shared: &Shared, root: &Path, client_id: i32) {
    let given = give(client_id, read(root)).await;
    note(shared, client_id, given.is_err());
}

fn note(shared: &Shared, client_id: i32, stopped: bool) {
    let mut unproxied = shared.unproxied.lock().expect("unproxied");
    if stopped {
        unproxied.insert(client_id);
    } else {
        unproxied.remove(&client_id);
    }
}

impl Client {
    pub async fn proxies(&self) -> Result<ProxyList, String> {
        let root = self.root.clone();
        blocking(move || read(&root)).await
    }

    /// Saves the list and has every running client go by it. When one does
    /// not take the proxy, the earlier list is back, and the error says why.
    pub async fn set_proxies(&self, list: ProxyList) -> Result<ProxyList, String> {
        if list.using.is_some_and(|at| at >= list.proxies.len()) {
            return Err("No such proxy".into());
        }
        if let Some(proxy) = list.in_use() {
            td_proxy(proxy)?;
        }
        // One list at a time, until every client goes by it: a list that is
        // refused brings the one before it back.
        static SETTING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
        let _one = SETTING.lock().await;
        let root = self.root.clone();
        let before = {
            let list = list.clone();
            blocking(move || {
                let before = read(&root);
                write(&root, &list).map(|()| before)
            })
            .await
            .map_err(|_| "The proxies could not be saved".to_owned())?
        };
        if let Err(error) = self.give_all(&Ok(list.clone())).await {
            // A list that could not be read is not brought back.
            if let Ok(before) = before {
                let root = self.root.clone();
                let saved = before.clone();
                let _ = blocking(move || write(&root, &saved)).await;
                let _ = self.give_all(&Ok(before)).await;
            }
            return Err(error);
        }
        Ok(list)
    }

    /// Every running client's; the first error, after all were tried.
    async fn give_all(&self, list: &Result<ProxyList, String>) -> Result<(), String> {
        let clients: Vec<i32> = self.ids().values().copied().collect();
        let mut all = Ok(());
        for client_id in clients {
            let given = give(client_id, list.clone()).await;
            note(&self.shared, client_id, given.is_err());
            if given.is_ok() {
                // One without a network has it again.
                let _ = functions::set_network_type(None, client_id).await;
            }
            all = all.and(given);
        }
        all
    }

    /// Whether the client may have its network back: a client that did not
    /// take its proxy is given it once more first.
    pub(crate) async fn goes_by_proxy(&self, client_id: i32) -> Result<(), String> {
        let stopped = self
            .shared
            .unproxied
            .lock()
            .expect("unproxied")
            .contains(&client_id);
        if !stopped {
            return Ok(());
        }
        let root = self.root.clone();
        let list = blocking(move || read(&root)).await;
        let given = give(client_id, list).await;
        note(&self.shared, client_id, given.is_err());
        given
    }

    /// Tries a proxy on a TDLib client made for that alone, so that no
    /// account goes through it.
    pub async fn test_proxy(&self, proxy: &Proxy) -> Result<u32, String> {
        let proxy = td_proxy(proxy)?;
        let client_id = tdlib_rs::create_client();
        let started = Instant::now();
        let tried = rt::timeout(
            TRY + Duration::from_secs(2),
            functions::test_proxy(proxy, TRY_DC, TRY.as_secs_f64(), client_id),
        )
        .await;
        let took = u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX);
        let _ = rt::timeout(Duration::from_secs(2), functions::close(client_id)).await;
        match tried {
            Ok(Ok(_)) => Ok(took),
            _ => Err("Telegram does not answer through this proxy.".into()),
        }
    }

    /// The addresses a proxy's name has, from the system's DNS server,
    /// which learns the name.
    pub async fn look_up_proxy(&self, server: &str) -> Result<Vec<String>, String> {
        let server = server.trim().to_owned();
        let plain = !server.is_empty()
            && server
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_'));
        if !plain {
            return Err("This is not the name of a server.".into());
        }
        let found = blocking(move || {
            use std::net::ToSocketAddrs;
            (server.as_str(), 443).to_socket_addrs().map(|found| {
                let mut addresses: Vec<String> =
                    found.map(|address| address.ip().to_string()).collect();
                addresses.dedup();
                addresses
            })
        })
        .await;
        match found {
            Ok(found) if !found.is_empty() => Ok(found),
            _ => Err("No address was found for this name.".into()),
        }
    }
}

/// A `%xx` and `+` decoded query value.
fn decoded(value: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(value.len());
    let mut rest = value.bytes();
    while let Some(byte) = rest.next() {
        bytes.push(match byte {
            b'%' => {
                let digit = |byte: u8| char::from(byte).to_digit(16);
                let (high, low) = (digit(rest.next()?)?, digit(rest.next()?)?);
                (high * 16 + low) as u8
            }
            b'+' => b' ',
            byte => byte,
        });
    }
    String::from_utf8(bytes).ok()
}

/// The proxy of a `t.me/proxy?…`, `t.me/socks?…` or `tg://` link of the
/// same.
pub(crate) fn proxy_link(url: &str) -> Option<Proxy> {
    let rest = url.trim();
    let (what, query) = match rest.strip_prefix("tg://") {
        Some(rest) => rest.split_once('?')?,
        None => {
            let rest = rest
                .strip_prefix("https://")
                .or_else(|| rest.strip_prefix("http://"))
                .unwrap_or(rest);
            let (host, rest) = rest.split_once('/')?;
            if !crate::join::HOSTS.contains(&host.to_ascii_lowercase().as_str()) {
                return None;
            }
            rest.split_once('?')?
        }
    };
    let kind = match what.trim_end_matches('/') {
        "proxy" => ProxyKind::Secret,
        "socks" => ProxyKind::Socks5,
        _ => return None,
    };
    let query = query.split('#').next().unwrap_or_default();
    let value = |name: &str| {
        query
            .split('&')
            .filter_map(|part| part.split_once('='))
            .find(|(key, _)| *key == name)
            .and_then(|(_, value)| {
                // A base64 secret may hold a bare '+'.
                if name == "secret" {
                    decoded(&value.replace('+', "%2B"))
                } else {
                    decoded(value)
                }
            })
            .unwrap_or_default()
    };
    let proxy = Proxy {
        kind,
        server: value("server"),
        port: value("port").parse().ok()?,
        user: value("user"),
        password: value("pass"),
        secret: value("secret"),
    };
    let whole = !proxy.server.is_empty()
        && proxy.port > 0
        && (kind != ProxyKind::Secret || is_secret(&proxy.secret));
    whole.then_some(proxy)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "dd00112233445566778899aabbccddeeff";

    fn proxy(kind: ProxyKind, server: &str) -> Proxy {
        Proxy {
            kind,
            server: server.into(),
            port: 1080,
            user: String::new(),
            password: String::new(),
            secret: SECRET.into(),
        }
    }

    #[test]
    fn a_name_is_refused_before_tdlib_and_an_address_taken() {
        let error = td_proxy(&proxy(ProxyKind::Socks5, "proxy.example.org")).unwrap_err();
        assert!(error.contains("Look the name up"), "{error}");
        assert!(td_proxy(&proxy(ProxyKind::Socks5, "192.0.2.1")).is_ok());
        let six = td_proxy(&proxy(ProxyKind::Http, "[2001:db8::1]")).unwrap();
        assert_eq!(six.server, "2001:db8::1");
        let bare = Proxy {
            secret: "short".into(),
            ..proxy(ProxyKind::Secret, "192.0.2.1")
        };
        assert!(td_proxy(&bare).is_err());
    }

    #[test]
    fn links_to_proxies_are_read() {
        let found = proxy_link(&format!(
            "https://t.me/proxy?server=proxy.example.org&port=443&secret={SECRET}"
        ))
        .expect("a proxy");
        assert_eq!(found.kind, ProxyKind::Secret);
        assert_eq!(
            (found.server.as_str(), found.port),
            ("proxy.example.org", 443)
        );
        assert_eq!(found.secret, SECRET);
        let socks = proxy_link("tg://socks?server=192.0.2.1&port=1080&user=a%20b&pass=c%26d")
            .expect("a proxy");
        assert_eq!(socks.kind, ProxyKind::Socks5);
        assert_eq!(
            (socks.user.as_str(), socks.password.as_str()),
            ("a b", "c&d")
        );
        for other in [
            "https://t.me/example",
            "https://t.me/proxy?server=192.0.2.1&port=443&secret=no",
            "https://t.me/socks?server=192.0.2.1&port=0",
            "https://example.org/socks?server=192.0.2.1&port=1",
            "",
        ] {
            assert_eq!(proxy_link(other), None, "{other}");
        }
    }

    /// For strace, in a namespace with no network but its own loopback
    /// (docs/plans/tdlib-network.md): a new account's client, with a proxy
    /// nobody answers at. The trace is to show no other address.
    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "run by hand under strace, without a network"]
    async fn a_new_account_reaches_for_its_proxy_only() {
        let root = std::env::temp_dir().join(format!("crm-chat-only-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let list = ProxyList {
            proxies: vec![proxy(ProxyKind::Socks5, "127.0.0.1")],
            using: Some(0),
        };
        write(&root, &list).unwrap();
        let client = Client::open(root.clone()).unwrap();
        // Made-up numbers: Telegram is not reached, so nobody reads them.
        let begun = client.begin_qr("new", 1, "00000000000000000000000000000000");
        let _ = tokio::time::timeout(Duration::from_secs(20), begun).await;
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_broken_file_is_no_permission_to_go_without() {
        let root = std::env::temp_dir().join(format!("crm-chat-proxy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(read(&root), Ok(ProxyList::default()));
        let list = ProxyList {
            proxies: vec![proxy(ProxyKind::Socks5, "192.0.2.1")],
            using: Some(0),
        };
        write(&root, &list).unwrap();
        assert_eq!(read(&root), Ok(list));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(path(&root)).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        std::fs::write(path(&root), "{").unwrap();
        assert!(read(&root).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_list_that_cannot_be_written_leaves_the_one_before() {
        let root = std::env::temp_dir().join(format!("crm-chat-proxies-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let list = |servers: usize| ProxyList {
            proxies: vec![proxy(ProxyKind::Socks5, "192.0.2.1"); servers],
            using: None,
        };
        std::thread::scope(|scope| {
            for servers in 1..9 {
                let (root, list) = (&root, &list);
                scope.spawn(move || {
                    for _ in 0..10 {
                        write(root, &list(servers)).unwrap();
                    }
                });
            }
        });
        let kept = read(&root).expect("one whole list");
        assert!(!kept.proxies.is_empty());
        std::fs::create_dir(root.join(format!(".proxies.json.{}.tmp", std::process::id())))
            .unwrap();
        assert!(write(&root, &list(0)).is_err());
        assert_eq!(read(&root), Ok(kept));
        let _ = std::fs::remove_dir_all(&root);
    }
}
