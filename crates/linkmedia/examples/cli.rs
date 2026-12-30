//! Resolves a TikTok, Instagram, YouTube Shorts or YouTube Music link and
//! downloads its media.
//!
//! ```text
//! cargo run -p crm-chat-linkmedia --example cli -- <url> [--dir DIR] [--json] [--no-download]
//!     [--instagram-cookies FILE]
//! ```
//!
//! Files go to `DIR` (default `~/.local/share/crm-chat-dev/linkmedia/`).
//! `--instagram-cookies` reads a `Cookie` header value for www.instagram.com
//! (`sessionid=…; csrftoken=…; ds_user_id=…`) from a file, to use a session.

use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;

use crm_chat_linkmedia::{Client, InstagramSession, Item, LinkMedia, Progress};

struct Args {
    url: String,
    dir: PathBuf,
    json: bool,
    download: bool,
    instagram_cookies: Option<PathBuf>,
}

fn usage() -> ! {
    eprintln!(
        "usage: cli <url> [--dir DIR] [--json] [--no-download] [--instagram-cookies FILE]\n\
         Downloads the video, music or photos behind a TikTok, Instagram,\n\
         YouTube Shorts or YouTube Music link."
    );
    std::process::exit(2)
}

fn parse_args() -> Args {
    let mut url = None;
    let mut dir = None;
    let mut json = false;
    let mut download = true;
    let mut instagram_cookies = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--dir" => dir = Some(PathBuf::from(args.next().unwrap_or_else(|| usage()))),
            "--json" => json = true,
            "--no-download" => download = false,
            "--instagram-cookies" => {
                instagram_cookies = Some(PathBuf::from(args.next().unwrap_or_else(|| usage())))
            }
            "-h" | "--help" => usage(),
            _ if url.is_none() && !arg.starts_with("--") => url = Some(arg),
            _ => usage(),
        }
    }
    let dir = dir.unwrap_or_else(|| {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default();
        home.join(".local/share/crm-chat-dev/linkmedia")
    });
    Args {
        url: url.unwrap_or_else(|| usage()),
        dir,
        json,
        download,
        instagram_cookies,
    }
}

fn describe(media: &LinkMedia) {
    println!("{} {:?}: {}", media.site, media.kind, media.url);
    if let Some(title) = &media.title {
        let short: String = title.chars().take(120).collect();
        println!("  title:    {short}");
    }
    if let Some(author) = &media.author {
        match &author.handle {
            Some(handle) => println!("  author:   {} (@{handle})", author.name),
            None => println!("  author:   {}", author.name),
        }
    }
    if let Some(duration) = media.duration {
        println!("  duration: {duration:.1} s");
    }
    for item in &media.items {
        print_item("item", item);
    }
    if let Some(thumbnail) = &media.thumbnail {
        print_item("cover", thumbnail);
    }
}

fn print_item(label: &str, item: &Item) {
    let size = item
        .size
        .map(|s| format!(", {s} bytes"))
        .unwrap_or_default();
    let dims = match (item.width, item.height) {
        (Some(w), Some(h)) => format!(", {w}x{h}"),
        _ => String::new(),
    };
    let duration = item
        .duration
        .map(|d| format!(", {d:.1} s"))
        .unwrap_or_default();
    let muxed = matches!(item.source, crm_chat_linkmedia::Source::Muxed { .. });
    println!(
        "  {label}:{:>5} {:?} {} ({}{size}{dims}{duration}{})",
        "",
        item.kind,
        item.file_name,
        item.mime,
        if muxed {
            ", video+audio joined on download"
        } else {
            ""
        }
    );
}

#[tokio::main]
async fn main() {
    let args = parse_args();
    let mut client = Client::new().unwrap_or_else(|e| {
        eprintln!("client: {e}");
        std::process::exit(1)
    });
    if let Some(path) = &args.instagram_cookies {
        let cookies = std::fs::read_to_string(path).unwrap_or_else(|e| {
            eprintln!("{}: {e}", path.display());
            std::process::exit(1)
        });
        client = client.with_instagram_auth(Arc::new(InstagramSession {
            cookies: cookies.trim().to_owned(),
            user_agent: None,
        }));
    }
    let mut media = match client.resolve(&args.url).await {
        Ok(media) => media,
        Err(error) => {
            eprintln!("resolve: {error}");
            std::process::exit(1)
        }
    };
    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&media).expect("LinkMedia serialises")
        );
    } else {
        describe(&media);
    }
    if !args.download {
        return;
    }
    let items = media.items.len();
    let cover = media.thumbnail.clone();
    for (index, item) in media.items.clone().iter().chain(&cover).enumerate() {
        let started = std::time::Instant::now();
        let mut last = 0u64;
        let before = media.items.get(index).map(|item| item.source.clone());
        let show = |progress: Progress| {
            if progress.done < last {
                last = 0;
            }
            if progress.done - last >= 512 * 1024 || Some(progress.done) == progress.total {
                last = progress.done;
                match progress.total {
                    Some(total) => eprint!(
                        "\r  {}: {} / {} bytes   ",
                        item.file_name, progress.done, total
                    ),
                    None => eprint!("\r  {}: {} bytes   ", item.file_name, progress.done),
                }
                let _ = std::io::stderr().flush();
            }
        };
        let result = if index < items {
            client
                .download_from(&args.url, &mut media, index, &args.dir, show)
                .await
        } else {
            client.download(item, &args.dir, show).await
        };
        eprintln!();
        if media.items.get(index).map(|item| item.source.clone()) != before {
            println!("the site refused its first address; asked for a new one");
        }
        match result {
            Ok(done) => println!(
                "saved {} ({} bytes, {:.1} s)",
                done.path.display(),
                done.size,
                started.elapsed().as_secs_f64()
            ),
            Err(error) => {
                eprintln!("download {}: {error}", item.file_name);
                std::process::exit(1)
            }
        }
    }
}
