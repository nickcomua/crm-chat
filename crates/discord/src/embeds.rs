//! The cards Discord puts under a message: what it found behind a link, and
//! what a bot or a webhook writes in one.
//!
//! Their pictures come through Discord's own proxy (`proxy_url`), as its
//! site shows them, so the sites linked to never hear of the reader.

use crm_chat_core::LinkPreview;
use twilight_model::channel::message::Embed;

use crate::model::{Media, MediaKind};
use crate::text::{shown, Names};

/// A picture this wide or wider goes across the card.
const LARGE: u64 = 400;

fn size(value: Option<u64>) -> Option<u32> {
    value.and_then(|value| u32::try_from(value).ok())
}

fn file(
    kind: MediaKind,
    url: &str,
    mime: &str,
    width: Option<u64>,
    height: Option<u64>,
) -> Option<Media> {
    let web = url.starts_with("https://") || url.starts_with("http://");
    let name = url.split(['?', '#']).next()?.rsplit('/').next()?;
    let mime = match crate::model::guess_mime(name) {
        "application/octet-stream" => mime,
        known if known.split('/').next() == mime.split('/').next() => known,
        _ => mime,
    };
    web.then(|| Media {
        // Discord gives it no id: its address is one.
        id: url.to_owned(),
        kind,
        url: url.to_owned(),
        proxy_url: None,
        filename: name.to_owned(),
        mime: mime.to_owned(),
        size: 0,
        width: size(width),
        height: size(height),
        duration_secs: None,
        waveform: Vec::new(),
        spoiler: false,
    })
}

fn picture(embed: &Embed) -> Option<Media> {
    let image = embed.image.as_ref().and_then(|image| {
        let url = image.proxy_url.as_ref().unwrap_or(&image.url);
        file(
            MediaKind::Photo,
            url,
            "image/png",
            image.width,
            image.height,
        )
    });
    image.or_else(|| {
        let small = embed.thumbnail.as_ref()?;
        let url = small.proxy_url.as_ref().unwrap_or(&small.url);
        file(
            MediaKind::Photo,
            url,
            "image/png",
            small.width,
            small.height,
        )
    })
}

/// A video Discord has a file of; YouTube's and others' are pages.
fn video(embed: &Embed, kind: MediaKind) -> Option<Media> {
    let video = embed.video.as_ref()?;
    file(
        kind,
        video.proxy_url.as_deref()?,
        "video/mp4",
        video.width,
        video.height,
    )
}

/// The GIF a message is, when its text is nothing but the GIF's address, as
/// Discord's GIF panel sends one.
pub fn gif(text: &str, embeds: &[Embed]) -> Option<Media> {
    let [embed] = embeds else {
        return None;
    };
    let text = text.trim();
    if embed.kind != "gifv" || embed.url.as_deref() != Some(text) {
        return None;
    }
    video(embed, MediaKind::Animation)
}

/// Kinds that are no card: a poll's result, what a server's rules stopped,
/// notices and offers of Discord's own.
fn is_card(embed: &Embed) -> bool {
    matches!(
        embed.kind.as_str(),
        "rich" | "link" | "article" | "image" | "video" | "gifv"
    )
}

fn site_of(url: &str) -> String {
    let host = url::Url::parse(url)
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned));
    let host = host.unwrap_or_default();
    host.strip_prefix("www.").unwrap_or(&host).to_owned()
}

/// A message's card and its pictures: the first of its embeds that says
/// something. A bot's has its fields and footer in the description.
pub fn card(embeds: &[Embed], names: &Names) -> Option<(LinkPreview, Vec<Media>)> {
    let embed = embeds.iter().find(|embed| is_card(embed))?;
    let words = |text: &Option<String>| shown(text.as_deref().unwrap_or(""), names).0;
    let url = embed.url.clone().unwrap_or_default();
    let author = embed.author.as_ref().map(|author| author.name.clone());
    let provider = embed.provider.as_ref().and_then(|site| site.name.clone());
    let mut parts = vec![words(&embed.description)];
    for field in &embed.fields {
        let (name, value) = (shown(&field.name, names).0, shown(&field.value, names).0);
        parts.push(format!("{name}\n{value}").trim().to_owned());
    }
    if let Some(footer) = &embed.footer {
        parts.push(footer.text.clone());
    }
    parts.retain(|part| !part.trim().is_empty());
    let kind = if embed.kind == "gifv" {
        MediaKind::Animation
    } else {
        MediaKind::Video
    };
    let media = video(embed, kind).or_else(|| picture(embed));
    let wide = media
        .as_ref()
        .and_then(|media| media.width)
        .is_some_and(|width| u64::from(width) >= LARGE);
    let large = embed.image.is_some() || embed.video.is_some() || (wide && embed.kind != "link");
    let preview = LinkPreview {
        display_url: site_of(&url),
        site: provider
            .or_else(|| author.clone())
            .filter(|site| !site.is_empty())
            .unwrap_or_else(|| site_of(&url)),
        title: words(&embed.title),
        description: parts.join("\n\n"),
        author: author.unwrap_or_default(),
        media: Vec::new(),
        large,
        resizable: false,
        media_above: false,
        above_text: false,
        article: false,
        url,
    };
    let says = !preview.title.is_empty() || !preview.description.is_empty() || media.is_some();
    says.then(|| (preview, media.into_iter().collect()))
}

#[cfg(test)]
mod tests {
    use super::{card, gif};
    use crate::model::MediaKind;
    use crate::text::Names;
    use twilight_model::channel::message::Embed;

    fn embeds(json: &str) -> Vec<Embed> {
        serde_json::from_str(json).expect("embeds")
    }

    #[test]
    fn a_link_has_its_card_and_its_picture_from_discords_proxy() {
        let embeds = embeds(
            r#"[{"type":"article","url":"https://www.example.org/a","title":"A *page*",
                "description":"About it","provider":{"name":"Example"},
                "thumbnail":{"url":"https://example.org/p.jpg",
                    "proxy_url":"https://images-ext-1.discordapp.net/external/x/https/example.org/p.jpg",
                    "width":1200,"height":630}}]"#,
        );
        let (card, media) = card(&embeds, &Names::default()).expect("a card");
        assert_eq!(
            (card.site.as_str(), card.title.as_str()),
            ("Example", "A page")
        );
        assert_eq!(card.display_url, "example.org");
        assert!(card.large);
        assert!(media[0]
            .url
            .starts_with("https://images-ext-1.discordapp.net/"));
        assert_eq!(media[0].mime, "image/jpeg");
    }

    #[test]
    fn a_page_that_plays_a_video_is_not_a_file() {
        let embeds = embeds(
            r#"[{"type":"video","url":"https://www.youtube.com/watch?v=1","title":"Clip",
                "provider":{"name":"YouTube"},"author":{"name":"Ann"},
                "thumbnail":{"url":"https://i.ytimg.com/vi/1/m.jpg","width":1280,"height":720},
                "video":{"url":"https://www.youtube.com/embed/1","width":1280,"height":720}}]"#,
        );
        let (card, media) = card(&embeds, &Names::default()).expect("a card");
        assert_eq!(media[0].kind, MediaKind::Photo);
        assert_eq!(
            (card.site.as_str(), card.author.as_str()),
            ("YouTube", "Ann")
        );
    }

    #[test]
    fn a_bots_card_has_its_fields_and_names() {
        let mut names = Names::default();
        names.people.insert("1".into(), "Ann".into());
        let embeds = embeds(
            r#"[{"type":"rich","title":"Build","description":"**done** by <@1>",
                "fields":[{"name":"Branch","value":"`main`","inline":true}],
                "footer":{"text":"CI"},"color":5}]"#,
        );
        let (card, media) = card(&embeds, &names).expect("a card");
        assert_eq!(card.description, "done by @Ann\n\nBranch\nmain\n\nCI");
        assert_eq!(card.url, "");
        assert!(media.is_empty());
    }

    #[test]
    fn a_gif_of_the_panel_is_a_gif_and_no_link() {
        let list = r#"[{"type":"gifv","url":"https://tenor.com/view/hi-1","provider":{"name":"Tenor"},
            "video":{"url":"https://media.tenor.com/a/hi.mp4",
                "proxy_url":"https://images-ext-1.discordapp.net/external/y/https/media.tenor.com/a/hi.mp4",
                "width":498,"height":280}}]"#;
        let found = gif(" https://tenor.com/view/hi-1", &embeds(list)).expect("a GIF");
        assert_eq!(
            (found.kind, found.mime.as_str()),
            (MediaKind::Animation, "video/mp4")
        );
        assert_eq!(gif("look https://tenor.com/view/hi-1", &embeds(list)), None);
    }

    #[test]
    fn notices_and_offers_are_no_cards() {
        for kind in [
            "poll_result",
            "auto_moderation_message",
            "gift",
            "sponsored",
        ] {
            let list = format!(r#"[{{"type":"{kind}","title":"Buy","url":"https://a.example"}}]"#);
            assert_eq!(card(&embeds(&list), &Names::default()), None, "{kind}");
        }
        assert_eq!(
            card(&embeds(r#"[{"type":"rich"}]"#), &Names::default()),
            None
        );
    }
}
