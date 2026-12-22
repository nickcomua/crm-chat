//! Google's check in the app's own windows, against a made-up Google: a proxy
//! on this machine that answers for Google's hosts, so that addresses, sites
//! and cookies are as they are at Google. Nothing leaves the machine.
//!
//! Needs a display, openssl and glib-networking, and is best given no
//! network at all (`unshare -Urn`, with `lo` up):
//! `WEBKIT_DISABLE_COMPOSITING_MODE=1 xvfb-run cargo test -p crm-chat-desktop
//! -- --ignored made_up_google`.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex};

use gtk::gio;
use gtk::prelude::*;
use serde_json::{json, Value};
use tauri::{WebviewUrl, WebviewWindowBuilder};
use webkit2gtk::{
    NetworkProxyMode, NetworkProxySettings, TLSErrorsPolicy, WebViewExt, WebsiteDataManagerExt,
};

use super::*;
use crate::login_browser::tests::certificate;

/// The check of the made-up Google: says what the page can see of its
/// browser, and gives a result.
const CHECK: &str = "window.madeUp = { a(program, done) {
  const seen = {
    agent: navigator.userAgent, vendor: navigator.vendor, platform: navigator.platform,
    webdriver: navigator.webdriver, languages: navigator.languages,
    hints: 'userAgentData' in navigator, chrome: 'chrome' in window,
    plugins: navigator.plugins.length, cores: navigator.hardwareConcurrency,
    state: document.visibilityState, focus: document.hasFocus(),
    inner: [innerWidth, innerHeight], outer: [outerWidth, outerHeight],
    screen: [screen.width, screen.height],
  };
  fetch('/seen', { method: 'POST', body: JSON.stringify(seen) }).then(() =>
    done((out, [about]) => out(about.selfId.length === 64 && about.salt.length === 64 ? 'made-up' : '')));
} };";

/// What came for messages.google.com's settings: the headers, and what the
/// check saw.
#[derive(Default)]
struct Seen {
    settings: Vec<String>,
    page: Vec<Value>,
}

/// Answers `(type, more headers, body)`.
fn google(host: &str, ask: &str, head: &str, body: &str, seen: &Mutex<Seen>) -> [String; 3] {
    let mut seen = seen.lock().expect("what was seen");
    let path = ask.split(' ').nth(1).unwrap_or_default();
    let json = |value: Value| ["application/json", "", &value.to_string()].map(str::to_owned);
    match (host, path) {
        ("messages.google.com", "/web/config") => {
            let cookies = head
                .lines()
                .find(|line| line.to_ascii_lowercase().starts_with("cookie:"))
                .unwrap_or_default();
            let cookies: Vec<_> = cookies
                .split_once(':')
                .map_or("", |(_, sent)| sent)
                .split(';')
                .map(str::trim)
                .collect();
            let logged_in = ["SID=made-up", "OSID=made-up"]
                .iter()
                .all(|cookie| cookies.contains(cookie));
            seen.settings.push(head.to_owned());
            let account = logged_in.then_some("me@example.org");
            let flags = json!([[["E7HgEf", [null, null, "a-check"]]]]);
            json(json!(["v", null, null, flags, [null, account]]))
        }
        ("messages.google.com", "/seen") => {
            seen.page.push(serde_json::from_str(body).expect("JSON"));
            json(json!([]))
        }
        ("waa-pa.googleapis.com", _) => {
            let place = "//www.google.com/js/check.js";
            let mut said = json(json!([[
                null,
                null,
                [null, null, null, place],
                null,
                "p",
                "madeUp"
            ]]));
            "Access-Control-Allow-Origin: https://messages.google.com\r\n\
             Access-Control-Allow-Headers: content-type,x-goog-api-key,x-user-agent\r\n"
                .clone_into(&mut said[1]);
            said
        }
        ("www.google.com", "/js/check.js") => ["text/javascript", "", CHECK].map(str::to_owned),
        _ => ["text/html", "", "<p>Google"].map(str::to_owned),
    }
}

fn head(reader: &mut impl BufRead) -> String {
    let mut head = String::new();
    while !head.ends_with("\r\n\r\n") {
        if !matches!(reader.read_line(&mut head), Ok(read) if read > 0) {
            break;
        }
    }
    head
}

/// One connection through the proxy, of one request.
fn serve(stream: &gio::SocketConnection, certificate: &Path, seen: &Mutex<Seen>) {
    let none = gio::Cancellable::NONE;
    // Byte by byte: what follows is the other protocol's.
    let mut asked = Vec::new();
    while !asked.ends_with(b"\r\n\r\n") {
        match stream.input_stream().read_bytes(1, none) {
            Ok(byte) if !byte.is_empty() => asked.extend_from_slice(&byte),
            _ => return,
        }
    }
    let asked = String::from_utf8_lossy(&asked).into_owned();
    let Some((host, _)) = asked
        .strip_prefix("CONNECT ")
        .and_then(|rest| rest.split_once(':'))
    else {
        return;
    };
    let _ = stream
        .output_stream()
        .write_all(b"HTTP/1.1 200 OK\r\n\r\n", none);
    let certificate = gio::TlsCertificate::from_file(certificate).expect("a certificate");
    let secure = gio::TlsServerConnection::new(stream, Some(&certificate))
        .expect("glib-networking (GIO_EXTRA_MODULES)");
    if secure.handshake(none).is_err() {
        return;
    }
    let mut reader = BufReader::new(secure.input_stream().into_read());
    let head = head(&mut reader);
    let length = head
        .lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, length)| length.trim().parse().ok())
        .unwrap_or(0);
    let mut body = vec![0; length];
    let _ = reader.read_exact(&mut body);
    let ask = head.lines().next().unwrap_or_default();
    let [kind, more, body] = google(host, ask, &head, &String::from_utf8_lossy(&body), seen);
    let _ = write!(
        secure.output_stream().into_write(),
        "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\n{more}Content-Length: {}\r\n\
         Connection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = secure.close(none);
}

fn proxy(seen: Arc<Mutex<Seen>>) -> u16 {
    let certificate = certificate();
    let (tell, port) = mpsc::channel();
    std::thread::spawn(move || {
        let listener = gio::SocketListener::new();
        let any = gio::InetSocketAddress::from_string("127.0.0.1", 0).expect("an address");
        let bound = listener
            .add_address(
                &any,
                gio::SocketType::Stream,
                gio::SocketProtocol::Tcp,
                gio::glib::Object::NONE,
            )
            .expect("a port")
            .downcast::<gio::InetSocketAddress>()
            .expect("an address");
        tell.send(bound.port()).expect("the test waits");
        while let Ok((stream, _)) = listener.accept(gio::Cancellable::NONE) {
            serve(&stream, &certificate, &seen);
        }
    });
    port.recv().expect("a port")
}

/// Leads the browser of `profile` to the made-up Google, for as long as the
/// app runs: all windows of a profile share it.
fn lead(app: &tauri::AppHandle, profile: &Path, port: u16) -> tauri::WebviewWindow {
    let blank = WebviewUrl::External("about:blank".parse().expect("url"));
    let label = format!("lead-{}", profile.file_name().expect("a name").display());
    let window = WebviewWindowBuilder::new(app, label, blank)
        .data_directory(profile.to_owned())
        .visible(false)
        .build()
        .expect("a window");
    let (said, hears) = mpsc::channel();
    window
        .with_webview(move |view| {
            let data = view.inner().website_data_manager().expect("its data");
            let mut there =
                NetworkProxySettings::new(Some(&format!("http://127.0.0.1:{port}")), &[]);
            data.set_network_proxy_settings(NetworkProxyMode::Custom, Some(&mut there));
            data.set_tls_errors_policy(TLSErrorsPolicy::Ignore);
            said.send(()).expect("the test waits");
        })
        .expect("a web view");
    hears.recv().expect("the proxy is set");
    window
}

/// A login kept for the next try, with these cookies: name and domain.
fn kept(root: &Path, id: &str, cookies: &[(&str, &str)]) -> PathBuf {
    let profile = crm_chat_gmessages::login_profile(root, id, None).expect("a profile");
    write(&profile, cookies);
    profile
}

fn write(profile: &Path, cookies: &[(&str, &str)]) {
    let cookies: Vec<Value> = cookies
        .iter()
        .map(|(name, domain)| {
            json!({
                "name": name, "value": "made-up", "domain": domain, "path": "/",
                "expires": 4_000_000_000_i64, "secure": true, "httpOnly": true,
            })
        })
        .collect();
    let browser = json!({
        "userAgent": "", "clientHints": [], "acceptLanguage": "", "timeZone": "",
    });
    let saved = json!({ "cookies": cookies, "browser": browser });
    std::fs::write(profile.join("google.json"), saved.to_string()).expect("a file");
}

fn names(window: &LoginWindow, site: &str) -> Vec<String> {
    let mut names: Vec<_> = window
        .cookies(site)
        .expect("cookies")
        .iter()
        .map(|cookie| cookie.name().to_owned())
        .collect();
    names.sort();
    names
}

fn steps(app: &tauri::AppHandle, root: &Path, port: u16, seen: &Mutex<Seen>) {
    start(app);
    let check = |root: &Path| {
        let tried = crm_chat_gmessages::self_test(root, Arc::new(Windows), true);
        tauri::async_runtime::block_on(tried).to_string()
    };
    let osid = ("OSID", "messages.google.com");

    // The owner's login of 2026-12-22: Tauri's own way leaves the cookies of
    // a domain at the bare domain, and nobody was logged in at
    // messages.google.com.
    let bare = root.join("bare");
    let profile = kept(&bare, "a", &[("SID", "google.com"), osid]);
    let window = lead(app, &profile, port);
    let given = tauri::webview::Cookie::build(("GIVEN", "made-up")).domain(".google.com");
    window.set_cookie(given.build()).expect("sets");
    let reaches = |site: &str| {
        let cookies = window.cookies_for_url(site.parse().expect("url"));
        cookies.expect("cookies").len() == 1
    };
    assert!(reaches("https://google.com/") && !reaches("https://messages.google.com/"));
    assert_eq!(check(&bare), "FAIL code=none stage=check check=account");

    let whole = root.join("whole");
    let profile = kept(&whole, "a", &[("SID", ".google.com"), osid]);
    lead(app, &profile, port);
    assert_eq!(check(&whole), "PASS");
    // The browser itself is still logged in, without being told.
    write(&profile, &[]);
    assert_eq!(check(&whole), "PASS");
    // On disk, for the next start of the app.
    let file = std::fs::read_to_string(profile.join("cookies")).expect("its cookies");
    assert!(file.contains("SID") && file.contains("OSID"));

    // The next login's window has the login, and Google has to let it in anew.
    let page = &crate::trait_login::GOOGLE_MESSAGES;
    let again = Kept {
        profile: profile.clone(),
        without: &[crm_chat_gmessages::ARRIVAL],
    };
    page.open_kept(app, "b", None, Some(again)).expect("opens");
    let window = LoginWindow::get(app, page, "b")
        .expect("asks")
        .expect("is there");
    assert_eq!(names(&window, "https://messages.google.com/"), ["SID"]);
    window.close();

    let seen = seen.lock().expect("what was seen");
    for page in &seen.page {
        println!("the page saw: {page}");
        assert_eq!(page["webdriver"], false);
        assert_eq!(page["state"], "visible");
        assert_ne!(page["inner"][0], 0);
    }
    println!("Google saw: {}", seen.settings.last().expect("a request"));
}

#[test]
#[ignore = "opens web views: needs a display"]
fn a_kept_login_is_logged_in_where_the_check_runs_at_a_made_up_google() {
    let root = std::env::temp_dir().join(format!("google-check-{}", std::process::id()));
    let seen = Arc::new(Mutex::new(Seen::default()));
    let mut context = crate::context();
    context.config_mut().app.windows.clear();
    let app = tauri::Builder::default()
        .any_thread()
        .setup(|app| {
            crate::webgl::guard(app);
            Ok(())
        })
        .build(context)
        .expect("an app");
    let (handle, dir) = (app.handle().clone(), root.clone());
    let port = proxy(Arc::clone(&seen));
    let steps = std::thread::spawn(move || {
        let went = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            steps(&handle, &dir, port, &seen);
        }));
        handle.exit(0);
        went
    });
    app.run_return(|_, event| {
        if let tauri::RunEvent::ExitRequested {
            code: None, api, ..
        } = event
        {
            api.prevent_exit();
        }
    });
    let went = steps.join().expect("the steps end");
    let _ = std::fs::remove_dir_all(&root);
    if let Err(why) = went {
        std::panic::resume_unwind(why);
    }
}
