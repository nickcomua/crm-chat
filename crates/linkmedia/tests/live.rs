//! Live tests against the real sites, one or more per site, on stable
//! public posts. They need the network and are ignored by default:
//!
//! ```text
//! LINKMEDIA_LIVE_DIR=/some/dir cargo test -p crm-chat-linkmedia --test live -- --ignored --test-threads 1
//! ```
//!
//! Downloads go to `LINKMEDIA_LIVE_DIR` (default: a temporary directory).
//! Every post is an official account's (TikTok, NASA, Instagram, YouTube
//! channels of public figures). The TikTok share-link test takes its link
//! from `LINKMEDIA_TIKTOK_SHORT_LINK`: share links are made only by the
//! TikTok app, and none of an official account's could be found published;
//! make one with Share → Copy link on an official post.

use std::path::PathBuf;

use crm_chat_linkmedia::{Client, Item, ItemKind, Kind, LinkMedia, Site, Source};

fn out_dir(name: &str) -> PathBuf {
    let base = std::env::var_os("LINKMEDIA_LIVE_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("linkmedia-live"));
    base.join(name)
}

async fn resolve(url: &str) -> (Client, LinkMedia) {
    let client = Client::new().unwrap();
    let media = client
        .resolve(url)
        .await
        .unwrap_or_else(|e| panic!("{url}: {e}"));
    println!("{}", serde_json::to_string_pretty(&media).unwrap());
    (client, media)
}

/// Downloads every item and the cover; checks each file's first bytes.
async fn download_all(client: &Client, media: &LinkMedia, name: &str) {
    let dir = out_dir(name);
    for item in media.items.iter().chain(media.thumbnail.iter()) {
        let done = client
            .download(item, &dir, |_| {})
            .await
            .unwrap_or_else(|e| panic!("{}: {e}", item.file_name));
        let bytes = std::fs::read(&done.path).unwrap();
        println!("{} {} bytes", done.path.display(), bytes.len());
        assert!(bytes.len() > 1000, "{} is too small", item.file_name);
        if let Some(size) = item.size {
            if matches!(item.source, Source::Http(_)) {
                assert_eq!(bytes.len() as u64, size, "{}", item.file_name);
            }
        }
        check_magic(item, &done.mime, &bytes);
    }
}

fn check_magic(item: &Item, mime: &str, bytes: &[u8]) {
    let ok = match mime {
        "video/mp4" | "audio/mp4" => &bytes[4..8] == b"ftyp",
        "audio/webm" | "video/webm" => bytes.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]),
        "image/jpeg" => bytes.starts_with(&[0xff, 0xd8]) || &bytes[8..12] == b"WEBP",
        "image/webp" => &bytes[8..12] == b"WEBP",
        "audio/mpeg" => {
            bytes.starts_with(b"ID3")
                || (bytes[0] == 0xff && bytes[1] & 0xe0 == 0xe0)
                || &bytes[4..8] == b"ftyp"
        }
        _ => true,
    };
    assert!(
        ok,
        "{} does not look like {mime}: {:02x?}",
        item.file_name,
        &bytes[..12]
    );
}

#[tokio::test]
#[ignore = "network: TikTok"]
async fn tiktok_video() {
    let (client, media) = resolve("https://www.tiktok.com/@nasa/video/7719178386123312398").await;
    assert_eq!((media.site, media.kind), (Site::TikTok, Kind::Video));
    assert_eq!(media.items.len(), 1);
    assert!(media.thumbnail.is_some());
    download_all(&client, &media, "tiktok-video").await;
}

#[tokio::test]
#[ignore = "network: TikTok"]
async fn tiktok_photo_post() {
    // @tiktok's own photo post. Its music is licensed, so TikTok gives the web
    // no play URL and there is no music item; the music path is covered by
    // the photo-post fixture.
    let (client, media) = resolve("https://www.tiktok.com/@tiktok/photo/7715589198731939103").await;
    assert_eq!((media.site, media.kind), (Site::TikTok, Kind::Photos));
    assert!(
        media
            .items
            .iter()
            .filter(|i| i.kind == ItemKind::Photo)
            .count()
            >= 2
    );
    let audio = media.items.iter().position(|i| i.kind == ItemKind::Audio);
    assert!(
        audio.is_none_or(|at| at == media.items.len() - 1),
        "music comes last"
    );
    download_all(&client, &media, "tiktok-photo").await;
}

#[tokio::test]
#[ignore = "network: TikTok"]
async fn tiktok_short_link() {
    let link = std::env::var("LINKMEDIA_TIKTOK_SHORT_LINK").expect(
        "set LINKMEDIA_TIKTOK_SHORT_LINK to a vm.tiktok.com or vt.tiktok.com share link of an official account's post",
    );
    let (_, media) = resolve(&link).await;
    assert_eq!(media.site, Site::TikTok);
    assert!(!media.items.is_empty());
}

#[tokio::test]
#[ignore = "network: Instagram"]
async fn instagram_photo() {
    let (client, media) = resolve("https://www.instagram.com/p/BYEswcABpQZ/").await;
    assert_eq!((media.site, media.kind), (Site::Instagram, Kind::Photos));
    assert_eq!(media.items.len(), 1);
    assert_eq!(media.items[0].kind, ItemKind::Photo);
    download_all(&client, &media, "instagram-photo").await;
}

#[tokio::test]
#[ignore = "network: Instagram"]
async fn instagram_collection() {
    let (client, media) = resolve("https://www.instagram.com/p/BQ0eAlwhDrw/").await;
    assert_eq!((media.site, media.kind), (Site::Instagram, Kind::Photos));
    assert_eq!(media.items.len(), 3);
    download_all(&client, &media, "instagram-collection").await;
}

#[tokio::test]
#[ignore = "network: Instagram"]
async fn instagram_reel() {
    let (client, media) = resolve("https://www.instagram.com/reel/Dfc1mYxFevS/").await;
    assert_eq!((media.site, media.kind), (Site::Instagram, Kind::Video));
    download_all(&client, &media, "instagram-reel").await;
}

#[tokio::test]
#[ignore = "network: YouTube"]
async fn youtube_short() {
    let (client, media) = resolve("https://www.youtube.com/shorts/BGQWPY4IigY").await;
    assert_eq!((media.site, media.kind), (Site::YouTube, Kind::Video));
    assert!(matches!(media.items[0].source, Source::Muxed { .. }));
    download_all(&client, &media, "youtube-short").await;
}

#[tokio::test]
#[ignore = "network: YouTube"]
async fn youtube_music_song() {
    let (client, media) = resolve("https://music.youtube.com/watch?v=lYBUbBu4W08").await;
    assert_eq!((media.site, media.kind), (Site::YouTubeMusic, Kind::Audio));
    assert_eq!(media.items[0].mime, "audio/mp4");
    assert_eq!(
        media.author.as_ref().map(|a| a.name.as_str()),
        Some("Rick Astley")
    );
    download_all(&client, &media, "youtube-music").await;
}

#[tokio::test]
#[ignore = "network: YouTube"]
async fn youtube_watch_link_of_a_song() {
    let (_, media) = resolve("https://www.youtube.com/watch?v=lYBUbBu4W08").await;
    assert_eq!((media.site, media.kind), (Site::YouTube, Kind::Audio));
}

/// What the music library shows of a link: no music is fetched.
#[tokio::test]
#[ignore = "network: the music sites' public data"]
async fn song_details_of_each_music_site() {
    let client = Client::new().unwrap();
    for (url, artist) in [
        (
            "https://music.youtube.com/watch?v=dQw4w9WgXcQ",
            "Rick Astley",
        ),
        (
            "https://open.spotify.com/track/4cOdK2wGLETKBW3PvgPWqT",
            "Rick Astley",
        ),
        ("https://soundcloud.com/forss/flickermood", "Forss"),
        (
            "https://music.apple.com/us/album/a/1440805760?i=1440806723",
            "Lilla Crawford",
        ),
        ("https://www.deezer.com/track/3135556", "Daft Punk"),
    ] {
        let details = client
            .song_details(url)
            .await
            .unwrap_or_else(|e| panic!("{url}: {e}"));
        let cover = client.song_cover(&details).await;
        println!("{details:?} cover {:?}", cover.as_ref().map(Vec::len));
        assert_eq!(details.artist, artist, "{url}");
        assert!(!details.title.is_empty() && cover.is_some(), "{url}");
    }
}
