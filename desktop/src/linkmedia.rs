//! Link media: the play and download button on TikTok, Instagram and
//! YouTube (Shorts, Music) links in Telegram and Instagram messages
//! (`docs/plans/networks.md`, "Link media"). `crates/linkmedia` resolves
//! and downloads; the account's client (`crates/telegram`'s `linked.rs`,
//! `crates/instagram`'s `page.rs`) keeps the files with the message, so
//! they show, play and save like the network's own media.
//!
//! Nothing is fetched until the person presses the button: recognising a
//! link is the URL alone (`link_media_sites`).

use std::path::Path;
use std::sync::{Arc, OnceLock};

use crm_chat_core::{LinkMedia, Media, MediaKind, Message};
use crm_chat_linkmedia as linkmedia;
use tauri::Manager;

use crate::{client, on_heap};

/// The downloader, made on first use.
pub(crate) fn downloader(app: &tauri::AppHandle) -> Result<linkmedia::Client, String> {
    static CLIENT: OnceLock<linkmedia::Client> = OnceLock::new();
    if let Some(client) = CLIENT.get() {
        return Ok(client.clone());
    }
    let mut client = linkmedia::Client::new().map_err(|error| error.to_string())?;
    if let Some(auth) = instagram_auth(app) {
        client = client.with_instagram_auth(auth);
    }
    Ok(CLIENT.get_or_init(|| client).clone())
}

/// The person's Instagram login, when an Instagram account is in the app
/// (`<app data>/instagram/<account>/session.json`, `crates/instagram`):
/// private posts and fewer refusals. Read each time it is asked for, so a
/// login made after the app started counts.
fn instagram_auth(app: &tauri::AppHandle) -> Option<Arc<dyn linkmedia::InstagramAuth>> {
    let root = app.path().app_data_dir().ok()?.join("instagram");
    Some(Arc::new(InstagramLogin { root }))
}

struct InstagramLogin {
    root: std::path::PathBuf,
}

impl linkmedia::InstagramAuth for InstagramLogin {
    fn session(&self) -> Option<linkmedia::InstagramSession> {
        let site = url::Url::parse(crm_chat_instagram::ORIGIN).ok()?;
        std::fs::read_dir(&self.root)
            .ok()?
            .filter_map(Result::ok)
            // One Instagram has turned down is of no use here.
            .filter(|entry| !crm_chat_instagram::page::logged_out(&entry.path()))
            .filter_map(|entry| {
                crm_chat_instagram::Session::load(&entry.path())
                    .ok()
                    .flatten()
            })
            .find_map(|session| {
                Some(linkmedia::InstagramSession {
                    cookies: session.cookies.header_for(&site)?,
                    user_agent: Some(session.identity.user_agent.clone()),
                })
            })
    }
}

/// Which of `urls` have a play or download button, by their site
/// (`tikTok`, `instagram`, `youTube`, `youTubeMusic`); null for the rest.
/// The URL alone decides: nothing is fetched.
#[tauri::command]
pub(crate) fn link_media_sites(urls: Vec<String>) -> Vec<Option<linkmedia::Site>> {
    urls.iter().map(|url| linkmedia::recognize(url)).collect()
}

/// Downloads a message's link (the person pressed play or download) and
/// keeps it with the message. Returns the message with `linkMedia`.
/// Progress arrives as `Progress` updates for `progress_id`, an id the
/// page chose (negative, apart from Telegram's files).
#[tauri::command]
pub(crate) async fn telegram_link_media(
    app: tauri::AppHandle,
    id: String,
    chat_id: String,
    message_id: String,
    url: String,
    progress_id: i32,
) -> Result<Message, String> {
    on_heap(async move {
        let telegram = client(&app)?;
        let target = telegram.link_target(&id, &chat_id, &message_id)?;
        if let Some(kept) = target.kept().await {
            if kept.url == url {
                return telegram.keep_link_media(&id, &target, kept).await;
            }
        }
        let kept = fetch(
            &app,
            url,
            &target.staging(),
            |index| Ok(target.file(index)),
            // The page watches this id for the download's progress.
            |done, total, complete| {
                telegram.link_progress(&id, progress_id, done, total, complete);
            },
        )
        .await?;
        telegram.keep_link_media(&id, &target, kept).await
    })
    .await
}

/// `telegram_link_media` for a message of an Instagram account.
pub(crate) async fn instagram(
    app: &tauri::AppHandle,
    accounts: &crm_chat_instagram::page::Accounts,
    id: &str,
    chat_id: &str,
    message_id: &str,
    url: String,
    progress_id: i32,
) -> Result<Message, String> {
    let target = accounts.link_target(id, chat_id, message_id).await?;
    if let Some(message) = target.kept(&url)? {
        return Ok(message);
    }
    let kept = fetch(
        app,
        url,
        &target.staging(),
        |index| target.file(index),
        |done, total, complete| target.progress(progress_id, done, total, complete),
    )
    .await?;
    target.keep(kept)
}

/// A network's `link_media` in a test build: the mock keeps the media
/// (`LinkDownloads`), and [`resolved`] asks no site.
#[cfg(feature = "mock-network")]
pub(crate) async fn pretended(
    app: &tauri::AppHandle,
    network: &dyn crm_chat_network::Network,
    args: PretendedLink,
) -> Result<Message, String> {
    let words = |error: crm_chat_network::Error| error.to_string();
    let target = network
        .link_downloads()
        .ok_or("This network has no link media.")?
        .link_target(&args.id, &args.chat_id, &args.message_id)
        .await
        .map_err(words)?;
    if let Some(message) = target.kept(&args.url).await.map_err(words)? {
        return Ok(message);
    }
    let kept = fetch(
        app,
        args.url,
        &target.staging(),
        |index| target.file(index).map_err(words),
        |done, total, complete| target.progress(args.progress_id, done, total, complete),
    )
    .await?;
    target.keep(kept).await.map_err(words)
}

/// What the page sends with `link_media`.
#[cfg(feature = "mock-network")]
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PretendedLink {
    id: String,
    chat_id: String,
    message_id: String,
    url: String,
    progress_id: i32,
}

/// What a link leads to, as its site says it.
#[cfg(not(feature = "mock-network"))]
async fn resolved(
    downloader: &linkmedia::Client,
    url: &str,
) -> Result<linkmedia::LinkMedia, String> {
    downloader.resolve(url).await.map_err(public)
}

/// In a test build the scenario says it instead of the site
/// (`integration/ui/links.mjs`): `links.json` in the mock's folder, by the
/// link, with the files on this machine. They are downloaded and put
/// together as a site's are.
#[cfg(feature = "mock-network")]
async fn resolved(_: &linkmedia::Client, url: &str) -> Result<linkmedia::LinkMedia, String> {
    let known = std::env::var("CRM_CHAT_MOCK_ROOT")
        .ok()
        .and_then(|root| std::fs::read(Path::new(&root).join("links.json")).ok())
        .and_then(|text| serde_json::from_slice::<serde_json::Value>(&text).ok())
        .and_then(|links| links.get(url).cloned())
        .ok_or("This is a test build: it asks no real site for a link's media.")?;
    serde_json::from_value(known).map_err(|error| error.to_string())
}

/// Downloads a link's media: each file through `staging` to the id and
/// place `file` gives it, reporting bytes done, the total and the end.
async fn fetch(
    app: &tauri::AppHandle,
    url: String,
    staging: &Path,
    file: impl Fn(usize) -> Result<(i32, std::path::PathBuf), String> + Sync,
    report: impl Fn(i64, i64, bool) + Sync,
) -> Result<LinkMedia, String> {
    let site = linkmedia::recognize(&url).ok_or("This link has no media to download.")?;
    let downloader = downloader(app)?;
    let mut resolved = resolved(&downloader, &url).await?;
    let total: u64 = resolved.items.iter().filter_map(|item| item.size).sum();
    let mut media = Vec::with_capacity(resolved.items.len());
    let mut done_before = 0u64;
    for index in 0..resolved.items.len() {
        let moved = |progress: linkmedia::Progress| {
            let whole = if total > 0 {
                total
            } else {
                progress.total.unwrap_or(0)
            };
            report((done_before + progress.done) as i64, whole as i64, false);
        };
        let downloaded = downloader
            .download_from(&url, &mut resolved, index, staging, moved)
            .await
            .map_err(public)?;
        done_before += downloaded.size;
        let (file_id, path) = file(index)?;
        move_file(&downloaded.path, &path).await?;
        let item = &resolved.items[index];
        media.push(media_of(item, &downloaded, file_id, &resolved));
    }
    let _ = tokio::fs::remove_dir_all(staging).await;
    report(done_before as i64, done_before as i64, true);
    Ok(LinkMedia {
        url,
        site: site_name(site),
        title: resolved.title.clone().unwrap_or_default(),
        author: resolved
            .author
            .as_ref()
            .map(|author| author.name.clone())
            .unwrap_or_default(),
        media,
    })
}

/// The page's name for a site, as `link_media_sites` gives it.
fn site_name(site: linkmedia::Site) -> String {
    serde_json::to_value(site)
        .ok()
        .and_then(|name| name.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// What the person sees when a download fails: the downloader's words,
/// short (they name the site's refusal, never a secret).
pub(crate) fn public(error: linkmedia::Error) -> String {
    error.to_string().chars().take(200).collect()
}

async fn move_file(from: &Path, to: &Path) -> Result<(), String> {
    let failed = |_| "could not save the media".to_owned();
    if let Some(dir) = to.parent() {
        tokio::fs::create_dir_all(dir).await.map_err(failed)?;
    }
    if tokio::fs::rename(from, to).await.is_err() {
        tokio::fs::copy(from, to).await.map_err(failed)?;
        let _ = tokio::fs::remove_file(from).await;
    }
    Ok(())
}

/// A downloaded item as message media: a video or photo shows in the
/// bubble, a track plays in the Player.
fn media_of(
    item: &linkmedia::Item,
    downloaded: &linkmedia::Downloaded,
    file_id: i32,
    resolved: &linkmedia::LinkMedia,
) -> Media {
    let kind = match item.kind {
        linkmedia::ItemKind::Video => MediaKind::Video,
        linkmedia::ItemKind::Photo => MediaKind::Photo,
        linkmedia::ItemKind::Audio => MediaKind::Audio,
    };
    let name = match (kind, &resolved.title, &resolved.author) {
        (MediaKind::Audio, Some(title), Some(author)) => format!("{} – {title}", author.name),
        (MediaKind::Audio, Some(title), None) => title.clone(),
        _ => item.file_name.clone(),
    };
    Media {
        kind,
        file_id,
        thumb_file_id: None,
        mini: None,
        width: item.width.map_or(0, |width| width as i32),
        height: item.height.map_or(0, |height| height as i32),
        duration: item
            .duration
            .or(resolved.duration)
            .map_or(0, |seconds| seconds.round() as i32),
        name,
        mime: downloaded.mime.clone(),
        size: downloaded.size as i64,
        caption: String::new(),
        secret: false,
        spoiler: false,
        destruct: None,
        kept: true,
        destroyed: false,
        waveform: Vec::new(),
        set_id: None,
        listened: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crm_chat_linkmedia::InstagramAuth;

    #[test]
    fn kept_media_names_its_site_as_the_page_does() {
        assert_eq!(site_name(linkmedia::Site::TikTok), "tikTok");
        assert_eq!(site_name(linkmedia::Site::Instagram), "instagram");
        assert_eq!(site_name(linkmedia::Site::YouTube), "youTube");
        assert_eq!(site_name(linkmedia::Site::YouTubeMusic), "youTubeMusic");
    }

    #[test]
    fn instagram_links_use_an_instagram_account_in_the_app() {
        let root = std::env::temp_dir().join(format!(
            "crm-chat-linkmedia-ig-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or_default()
        ));
        let login = InstagramLogin { root: root.clone() };
        // No Instagram account: the logged-out route.
        assert!(login.session().is_none());
        let cookies = crm_chat_instagram::CookieJar::import(
            r#"{"sessionid":"s","csrftoken":"c","ds_user_id":"42"}"#,
            ".instagram.com",
        )
        .unwrap();
        let identity = crm_chat_instagram::BrowserIdentity::default();
        let user_agent = identity.user_agent.clone();
        crm_chat_instagram::Session::from_cookies(cookies, identity)
            .unwrap()
            .save(&root.join("account"))
            .unwrap();
        let session = login.session().expect("the account's session");
        assert!(session.cookies.contains("sessionid=s"));
        assert!(session.cookies.contains("ds_user_id=42"));
        assert_eq!(session.user_agent, Some(user_agent));
        std::fs::remove_dir_all(root).unwrap();
    }
}
