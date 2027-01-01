//! A login window on the Linux desktop as the browser window a person's
//! login expects. A network puts its checks (a captcha) in frames of other
//! sites: those load, and keep their cookies while the window is open.
//! WebKitGTK's own default refuses such cookies, and a captcha without its
//! cookie turns down every answer.
//!
//! The window itself still shows the network's own sites only. wry asks
//! about a frame's address and the window's with the same words, so the
//! window's own is held here, by what the web view is about to show.

use crm_chat_network::WindowCookie;
use gtk::glib;
use gtk::prelude::{BoxExt, LabelExt, ObjectExt, ObjectType, ToValue, WidgetExt};
use tauri::Url;
use webkit2gtk::{
    CookieAcceptPolicy, CookieManager, CookieManagerExt, UserContentInjectedFrames,
    UserContentManagerExt, UserScript, UserScriptInjectionTime, WebView, WebViewExt,
    WebsiteDataManagerExt,
};

/// Whether a frame, or the window, may load `url` at all: web pages, and
/// what a page writes itself. Not another app's links.
pub(crate) fn loads(url: &Url) -> bool {
    matches!(url.scheme(), "https" | "about" | "blob" | "data")
}

/// Sets the web view up, before its first page. `shows`: whether the window
/// itself may show a page.
pub(crate) fn prepare(view: &WebView, shows: impl Fn(&Url) -> bool + 'static) {
    // The window's cookies are its own, and go with it unless its browser is
    // kept.
    if let Some(cookies) = view
        .website_data_manager()
        .and_then(|data| data.cookie_manager())
    {
        cookies.set_accept_policy(CookieAcceptPolicy::Always);
    }
    // At its start, each redirect, and once it is there.
    view.connect_load_changed(move |view, _| {
        let Some(url) = view.uri().and_then(|uri| Url::parse(&uri).ok()) else {
            return;
        };
        if !shows(&url) {
            view.stop_loading();
            eprintln!(
                "login window: did not go to {}",
                url.host_str().unwrap_or(url.scheme())
            );
        }
    });
}

/// Has the web view run `script` in each page of `site` (an address with
/// `*`) once the page is there, from the next one on, and hands on the text it
/// posts to the message handler `name`. Unlike one that is evaluated, such a
/// script is no gesture of the person's: `navigator.userActivation` stays as
/// they leave it (measured in WebKitGTK, 2026-12-22).
///
/// The handler is one that replies, though nobody needs the reply: Tauri's own
/// hears every message to the other kind, and answers what is not for it by
/// evaluating an error in the page.
pub(crate) fn run_in_pages(
    view: &WebView,
    name: &str,
    script: &str,
    site: &str,
    hears: impl Fn(String) + 'static,
) -> Result<(), String> {
    let content = view
        .user_content_manager()
        .ok_or("the window takes no scripts")?;
    let signal = format!("script-message-with-reply-received::{name}");
    content.connect_local(&signal, false, move |heard| {
        if let Some(Ok(said)) = heard.get(1).map(glib::Value::get::<javascriptcore::Value>) {
            hears(said.to_string());
        }
        Some(true.to_value())
    });
    let name = std::ffi::CString::new(name).map_err(|error| error.to_string())?;
    // SAFETY: both pointers are good for the call, and no world's name is the
    // page's own, which the binding cannot say.
    let registered = unsafe {
        webkit2gtk::ffi::webkit_user_content_manager_register_script_message_handler_with_reply(
            content.as_ptr(),
            name.as_ptr(),
            std::ptr::null(),
        )
    };
    if registered == glib::ffi::GFALSE {
        return Err("the window does not listen to its page".to_owned());
    }
    content.add_script(&UserScript::new(
        script,
        UserContentInjectedFrames::TopFrame,
        UserScriptInjectionTime::End,
        &[site],
        &[],
    ));
    Ok(())
}

/// Puts `words` above the page, in the window itself: no page can write or
/// see them.
pub(crate) fn say(window: &gtk::Box, words: &str) {
    let label = gtk::Label::new(Some(words));
    label.set_line_wrap(true);
    label.set_xalign(0.0);
    label.set_margin(12);
    window.pack_start(&label, false, false, 0);
    window.reorder_child(&label, 0);
    label.show();
}

/// Gives the window's browser these cookies, and takes those of `without`
/// (host and name) from it; then says so to `done`, on this thread.
///
/// Not by Tauri's own `set_cookie`: that loses the dot a domain's cookie
/// begins with, and libsoup then keeps it for the bare domain alone. Google's
/// login, for `.google.com`, was sent to google.com and never to
/// messages.google.com (2026-12-22).
pub(crate) fn set_cookies(
    view: &WebView,
    cookies: Vec<WindowCookie>,
    without: &'static [(&'static str, &'static str)],
    done: impl FnOnce(Result<(), String>) + 'static,
) {
    let Some(manager) = view
        .website_data_manager()
        .and_then(|data| data.cookie_manager())
    else {
        done(Err("the window has no cookies".to_owned()));
        return;
    };
    glib::MainContext::default().spawn_local(async move {
        let set = put(&manager, &cookies, without).await;
        done(set.map_err(|error| error.to_string()));
    });
}

async fn put(
    manager: &CookieManager,
    cookies: &[WindowCookie],
    without: &[(&str, &str)],
) -> Result<(), glib::Error> {
    for cookie in cookies {
        let host = cookie.domain.trim_start_matches('.');
        let there = manager
            .cookies_future(&format!("https://{host}{}", cookie.path))
            .await?
            .into_iter()
            .find_map(|mut there| {
                let same = there.name().as_deref() == Some(&cookie.name)
                    && there.domain().as_deref() == Some(&cookie.domain)
                    && there.path().as_deref() == Some(&cookie.path);
                same.then_some(there)
            });
        // What the browser was given itself says more than what is kept here
        // of it (`SameSite`): only a newer value takes its place.
        let mut set = match there {
            Some(mut there) => {
                if there.value().as_deref() == Some(&cookie.value) {
                    continue;
                }
                there.set_value(&cookie.value);
                there
            }
            None => {
                let (name, value) = (&cookie.name, &cookie.value);
                let mut new = soup::Cookie::new(name, value, &cookie.domain, &cookie.path, -1);
                new.set_secure(cookie.secure);
                new.set_http_only(cookie.http_only);
                new
            }
        };
        if let Some(at) = cookie
            .expires
            .and_then(|at| glib::DateTime::from_unix_utc(at).ok())
        {
            set.set_expires(&at);
        }
        manager.add_cookie_future(&mut set).await?;
    }
    for (host, name) in without {
        for mut there in manager.cookies_future(&format!("https://{host}/")).await? {
            if there.name().as_deref() == Some(name) {
                manager.delete_cookie_future(&mut there).await?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use std::io::{BufRead, BufReader, Write};
    use std::path::{Path, PathBuf};
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use gtk::gio;
    use gtk::prelude::*;
    use webkit2gtk::{TLSErrorsPolicy, WebContext};

    use super::*;

    #[test]
    fn frames_load_web_pages_only() {
        let loads = |url: &str| loads(&url.parse().expect("url"));
        assert!(loads("https://www.google.com/recaptcha/enterprise/anchor"));
        assert!(loads("about:srcdoc"));
        assert!(loads("blob:https://www.instagram.com/1"));
        assert!(!loads("http://www.google.com/"));
        assert!(!loads("tauri://localhost/"));
        assert!(!loads("file:///etc/passwd"));
        assert!(!loads("intent://x"));
    }

    /// A captcha's frame, in small: it sets a cookie, and its next request
    /// has to bring it back; and it keeps a value in its storage.
    const FRAME: &str = "<script>
      localStorage.setItem('kept', 'yes');
      fetch('/answer', { credentials: 'include' }).then(r => r.text()).then(cookie =>
        parent.postMessage(cookie + ' storage:' + localStorage.getItem('kept'), '*'));
    </script>";

    fn page(host: &str, frame: u16) -> String {
        format!(
            "<iframe src='https://{host}:{frame}/frame'></iframe>
             <script>onmessage = e => {{ document.title = e.data }}</script>"
        )
    }

    /// The local servers' own certificate: a cookie of another site's frame
    /// is kept over https only.
    pub(crate) fn certificate() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("login-browser-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("a folder");
        let (key, cert) = (dir.join("key.pem"), dir.join("cert.pem"));
        let made = std::process::Command::new("openssl")
            .args([
                "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "2",
            ])
            .args(["-subj", "/CN=localhost", "-keyout"])
            .arg(&key)
            .arg("-out")
            .arg(&cert)
            .output()
            .expect("openssl on the PATH");
        assert!(made.status.success(), "openssl made no certificate");
        let both = [key, cert].map(|file| std::fs::read_to_string(file).expect("a file"));
        let file = dir.join("both.pem");
        std::fs::write(&file, both.concat()).expect("a file");
        file
    }

    fn answer(stream: &gio::SocketConnection, certificate: &Path, page: &str) {
        let none = gio::Cancellable::NONE;
        let certificate = gio::TlsCertificate::from_file(certificate).expect("a certificate");
        let secure = gio::TlsServerConnection::new(stream, Some(&certificate))
            .expect("glib-networking (GIO_EXTRA_MODULES)");
        if secure.handshake(none).is_err() {
            return;
        }
        let reader = BufReader::new(secure.input_stream().into_read());
        let mut lines = reader.lines().map_while(Result::ok);
        let path = lines.next().unwrap_or_default();
        let cookie = lines
            .take_while(|line| !line.is_empty())
            .filter(|line| {
                line.to_ascii_lowercase().starts_with("cookie:") && line.contains("seen=1")
            })
            .count()
            > 0;
        let (set, body) = match path.split(' ').nth(1).unwrap_or("") {
            "/frame" => (
                "Set-Cookie: seen=1; Path=/; Secure; SameSite=None\r\n",
                FRAME.to_owned(),
            ),
            "/answer" if cookie => ("", "cookie:yes".to_owned()),
            "/answer" => ("", "cookie:no".to_owned()),
            _ => ("", page.to_owned()),
        };
        let _ = write!(
            secure.output_stream().into_write(),
            "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\n{set}Content-Length: {}\r\n\
             Connection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = secure.close(none);
    }

    fn serve(certificate: &Path, page: String) -> u16 {
        let certificate = certificate.to_owned();
        let (tell, port) = mpsc::channel();
        // One request at a time: each answer closes its connection.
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
                .expect("a port");
            let bound = bound
                .downcast::<gio::InetSocketAddress>()
                .expect("an address");
            tell.send(bound.port()).expect("the test waits");
            while let Ok((stream, _)) = listener.accept(gio::Cancellable::NONE) {
                answer(&stream, &certificate, &page);
            }
        });
        port.recv().expect("a port")
    }

    /// Runs GTK until `done`, at most `seconds`.
    fn wait(seconds: u64, done: impl Fn() -> bool) -> bool {
        let end = Instant::now() + Duration::from_secs(seconds);
        while Instant::now() < end {
            while gtk::events_pending() {
                gtk::main_iteration_do(false);
            }
            if done() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        false
    }

    fn view() -> WebView {
        let view = WebView::with_context(&WebContext::new_ephemeral());
        // The local servers' certificate is nobody's.
        view.website_data_manager()
            .expect("the view's data")
            .set_tls_errors_policy(TLSErrorsPolicy::Ignore);
        view
    }

    fn title(view: &WebView, port: u16) -> String {
        view.load_uri(&format!("https://localhost:{port}/"));
        assert!(
            wait(20, || view
                .title()
                .is_some_and(|title| title.contains("storage"))),
            "the frame did not answer"
        );
        view.title().expect("a title").into()
    }

    /// Needs a display, openssl and glib-networking: `xvfb-run cargo test -p
    /// crm-chat-desktop -- --ignored a_captchas_frame`. Local pages only.
    #[test]
    #[ignore = "opens a web view: needs a display"]
    fn a_captchas_frame_keeps_its_cookie_and_the_window_its_site() {
        gtk::init().expect("a display");
        let certificate = certificate();
        let serve = |page| serve(&certificate, page);
        let frame = serve(String::new());
        let (other, own) = (
            serve(page("127.0.0.1", frame)),
            serve(page("localhost", frame)),
        );
        // WebKitGTK as it comes keeps the cookie of the page's own site, and
        // loses another site's: the captcha's.
        assert_eq!(title(&view(), own), "cookie:yes storage:yes");
        assert_eq!(title(&view(), other), "cookie:no storage:yes");

        let view = view();
        prepare(&view, |url| url.host_str() == Some("localhost"));
        assert_eq!(title(&view, other), "cookie:yes storage:yes");

        // The window itself stays on the network's site.
        view.load_uri(&format!("https://127.0.0.1:{other}/"));
        assert!(!wait(2, || {
            !view.is_loading() && view.uri().is_some_and(|uri| uri.contains("127.0.0.1"))
        }));
    }
}
