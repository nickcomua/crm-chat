//! People, contacts by number, profile photos and stories between the spare
//! test accounts A and B, one small check at a time:
//!
//! ```text
//! cargo run --example people_live -- telegram find,match,block,photos,story
//! cargo run --example people_live -- whatsapp find,match,block,photos,status
//! PEOPLE_STORY_PHOTO=<a 720x1280 jpeg> cargo run --example people_live -- telegram story
//! ```
//!
//! Take the network's `live-<network>.lock` first; Telegram needs `TG_ID`
//! and `TG_HASH` (secretspec). What it prints is only whether each check
//! held and counts: never a name, username or number.
//!
//! - `find`: A finds B (Telegram by B's username, WhatsApp by B's number).
//! - `match`: A matches B's number to B, without adding a contact.
//! - `block`: A blocks B, sees B blocked, unblocks B, sees B unblocked.
//! - `photos`: how many profile photos of B A sees.
//! - `ownphoto`: B adds a made-up profile photo (`PEOPLE_PROFILE_PHOTO`, a
//!   square JPEG), A sees and downloads it, B deletes it, A sees it gone.
//! - `story` (Telegram): B posts a photo story only A may see, A loads it,
//!   B's viewer count must stay 0; A replies and reacts, the reply is
//!   deleted and the story taken down.
//! - `status` (WhatsApp): B posts a text status only A receives, A lists it,
//!   no read receipt may reach B; A replies, the reply is deleted and the
//!   status taken down.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{bail, ensure, Context, Result};
use crm_chat_core::{Contact, Person, PersonAction, Relation};
use crm_chat_integration_networks::config::{self, Config};
use crm_chat_integration_networks::registry;
use crm_chat_integration_networks::world::{ready, CONNECT};
use crm_chat_network::Network;

/// Between two calls that reach the network.
const PAUSE: Duration = Duration::from_secs(5);
/// How long a story or status may take to reach A.
const ARRIVAL: Duration = Duration::from_secs(90);

enum Concrete {
    Telegram(Arc<crm_chat_telegram::Telegram>),
    WhatsApp(Arc<crm_chat_whatsapp::page::Accounts>),
}

struct Side {
    network: Arc<dyn Network>,
    concrete: Concrete,
    id: String,
    /// The private chat with the other side.
    chat: String,
}

async fn open(network: &str, root: &Path, config: &Config, b: bool) -> Result<Side> {
    let dir = root.join(network);
    let account = if b {
        &config.accounts.b
    } else {
        &config.accounts.a
    };
    let dir = dir.join(account);
    let concrete = match network {
        "telegram" => Concrete::Telegram(registry::telegram_network(&dir)?),
        "whatsapp" => {
            let root = registry::accounts_root("whatsapp", &dir, "session.db")?;
            Concrete::WhatsApp(Arc::new(crm_chat_whatsapp::page::Accounts::new(root)))
        }
        other => bail!("{other} has no people check here"),
    };
    let opened: Arc<dyn Network> = match &concrete {
        Concrete::Telegram(network) => network.clone(),
        Concrete::WhatsApp(network) => network.clone(),
    };
    let kind = config.kinds(opened.dialog_kinds())?[0];
    let direct = config.direct(kind).context("their chat")?;
    let chat = if b { &direct.b } else { &direct.a }.clone();
    let accounts = opened.restore().await?;
    let role = if b { "b" } else { "a" };
    let id = match config.account_ids.get(role) {
        Some(id) => id.clone(),
        None => accounts.first().context("no account")?.id.clone(),
    };
    ready(opened.as_ref(), &id, CONNECT).await;
    Ok(Side {
        network: opened,
        concrete,
        id,
        chat,
    })
}

/// The other side as `side` sees it, from their private chat.
async fn other(side: &Side) -> Result<Person> {
    let people = side.network.people().context("no people")?;
    people
        .person_of_chat(&side.id, &side.chat)
        .await?
        .context("the chat is with nobody")
}

/// WhatsApp: the address in a direct chat key (`a:<number>@s.whatsapp.net`).
fn address(chat: &str) -> &str {
    chat.split_once(':').map_or(chat, |(_, address)| address)
}

fn number(chat: &str) -> String {
    address(chat)
        .split('@')
        .next()
        .unwrap_or_default()
        .to_owned()
}

/// B's own number: on Telegram as B's account has it, on WhatsApp from
/// A's chat with B.
async fn b_number(network: &str, a: &Side, b: &Side) -> Result<String> {
    if network == "whatsapp" {
        return Ok(number(&a.chat));
    }
    let people = b.network.people().context("no people")?;
    let a_seen_by_b = other(b).await?;
    // B's own person: the user A sees, asked of B's account.
    let b_seen_by_a = other(a).await?;
    ensure!(a_seen_by_b.user != b_seen_by_a.user, "A and B are one");
    let me = people.person(&b.id, &b_seen_by_a.user).await?;
    me.phones
        .first()
        .cloned()
        .context("B's account shows no number of its own")
}

/// `from` looks for `target` by `query`.
async fn look_for(from: &Side, target: &Person, query: &str, how: &str) -> Result<()> {
    let people = from.network.people().context("no people")?;
    let found = people.find_people(&from.id, query).await?;
    let hit = found.iter().any(|person| person.user == target.user);
    println!(
        "find {how}: {} found, the one wanted among them: {hit}",
        found.len()
    );
    ensure!(hit, "not found {how}");
    Ok(())
}

/// Telegram: by username where either has one (A finds B, else B finds
/// A), and A finds B by name; WhatsApp: A finds B by number.
async fn find(network: &str, a: &Side, b: &Side) -> Result<()> {
    let target = other(a).await?;
    if network != "telegram" {
        return look_for(a, &target, &b_number(network, a, b).await?, "by number").await;
    }
    let me_a = {
        let a_in_b = other(b).await?;
        let people = a.network.people().context("no people")?;
        (people.person(&a.id, &a_in_b.user).await?, a_in_b)
    };
    let people_b = b.network.people().context("no people")?;
    let me_b = people_b.person(&b.id, &target.user).await?;
    if !me_b.username.is_empty() {
        look_for(a, &target, &format!("@{}", me_b.username), "by username").await?;
    } else if !me_a.0.username.is_empty() {
        look_for(b, &me_a.1, &format!("@{}", me_a.0.username), "by username").await?;
    } else {
        println!("find by username: neither has a username");
    }
    tokio::time::sleep(PAUSE).await;
    look_for(a, &target, &target.name, "by name").await
}

async fn matched(network: &str, a: &Side, b: &Side) -> Result<()> {
    let target = other(a).await?;
    let phone = b_number(network, a, b).await?;
    let matcher = a.network.match_contact().context("no matchContacts")?;
    let contacts = [Contact {
        name: "Test person".into(),
        phones: vec![phone],
        user: String::new(),
    }];
    let found = matcher.match_contacts(&a.id, &contacts).await?;
    let hit = found.iter().any(|m| m.person.user == target.user);
    println!("match: {} matched, B among them: {hit}", found.len());
    ensure!(hit, "B's number did not match B");
    Ok(())
}

async fn block(a: &Side) -> Result<()> {
    let people = a.network.people().context("no people")?;
    let target = other(a).await?;
    let before = people.person(&a.id, &target.user).await?;
    ensure!(
        before.relation != Relation::Blocked,
        "B is blocked already: unblock by hand first"
    );
    let blocked = people
        .relate(&a.id, &target.user, PersonAction::Block, "")
        .await?;
    tokio::time::sleep(PAUSE).await;
    let now = people.person(&a.id, &target.user).await?;
    println!(
        "block: answered blocked {}, then blocked {}",
        blocked.relation == Relation::Blocked,
        now.relation == Relation::Blocked
    );
    let unblocked = people
        .relate(&a.id, &target.user, PersonAction::Unblock, "")
        .await?;
    tokio::time::sleep(PAUSE).await;
    let after = people.person(&a.id, &target.user).await?;
    println!(
        "unblock: answered unblocked {}, then unblocked {}, relation as before {}",
        unblocked.relation != Relation::Blocked,
        after.relation != Relation::Blocked,
        after.relation == before.relation
    );
    ensure!(
        blocked.relation == Relation::Blocked && now.relation == Relation::Blocked,
        "block did not hold"
    );
    ensure!(after.relation != Relation::Blocked, "B is still blocked");
    Ok(())
}

async fn photos(a: &Side, b: &Side) -> Result<()> {
    photos_of(a, "B").await?;
    tokio::time::sleep(PAUSE).await;
    photos_of(b, "A").await
}

async fn photos_of(a: &Side, whose: &str) -> Result<()> {
    let target = other(a).await?;
    let photos = a.network.photos_of().context("no profilePhotos")?;
    let page = photos.profile_photos(&a.id, &target.user, None).await?;
    let readable = match page.photos.first().and_then(|m| m.media.as_ref()) {
        Some(media) => a.network.file_path(&a.id, media.file_id).await.is_ok(),
        None => false,
    };
    println!(
        "photos: {} of {whose}, more pages {}, the newest has a file {readable}",
        page.photos.len(),
        page.next.is_some()
    );
    Ok(())
}

/// B's profile photo: B adds a made-up one, A sees it and downloads it, B
/// deletes it again and A sees it gone.
async fn own_photo(a: &Side, b: &Side) -> Result<()> {
    let path = std::env::var_os("PEOPLE_PROFILE_PHOTO")
        .context("PEOPLE_PROFILE_PHOTO: a square JPEG to use")?;
    let bytes = std::fs::read(path)?;
    let upload: crm_chat_core::Upload = serde_json::from_value(serde_json::json!({
        "kind": "photo",
        "name": "photo.jpg",
        "data": base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &bytes),
    }))?;
    let own = b.network.own_photos().context("no ownPhotos")?;
    let before = own_count(a).await?;
    let added = own.add_own_photo(&b.id, upload).await?;
    let mine = added
        .photos
        .first()
        .context("B's page shows no photo")?
        .id
        .clone();
    println!("ownphoto: B added one, B's page has {}", added.photos.len());
    let result = async {
        tokio::time::sleep(Duration::from_secs(10)).await;
        let target = other(a).await?;
        let photos = a.network.photos_of().context("no profilePhotos")?;
        let page = photos.profile_photos(&a.id, &target.user, None).await?;
        let file = match page.photos.first().and_then(|m| m.media.as_ref()) {
            Some(media) => a.network.file_path(&a.id, media.file_id).await.ok(),
            None => None,
        };
        let size = file
            .as_deref()
            .and_then(|file| std::fs::metadata(file).ok())
            .map_or(0, |meta| meta.len());
        println!(
            "ownphoto: A sees {} (before {before}), the newest downloaded {} bytes",
            page.photos.len(),
            size
        );
        ensure!(page.photos.len() > before, "A does not see the new photo");
        ensure!(size > 0, "A could not download it");
        Ok(())
    }
    .await;
    let deleted = own.delete_own_photo(&b.id, &mine).await;
    println!(
        "ownphoto: B deleted it {}, B's page has {}",
        deleted.is_ok(),
        deleted.as_ref().map_or(0, |page| page.photos.len())
    );
    tokio::time::sleep(PAUSE).await;
    let after = own_count(a).await?;
    println!("ownphoto: A sees {after} afterwards");
    result?;
    deleted?;
    ensure!(after == before, "the photo is still there");
    Ok(())
}

/// How many photos of B A sees.
async fn own_count(a: &Side) -> Result<usize> {
    let target = other(a).await?;
    let photos = a.network.photos_of().context("no profilePhotos")?;
    Ok(photos
        .profile_photos(&a.id, &target.user, None)
        .await?
        .photos
        .len())
}

/// Waits until A lists the story or status `wanted` of B.
async fn a_sees(a: &Side, user: &str, wanted: &str) -> Result<bool> {
    let feed = a.network.story_feed().context("no stories")?;
    let end = tokio::time::Instant::now() + ARRIVAL;
    loop {
        let stories = feed.stories(&a.id, user).await?;
        if stories.iter().any(|story| story.message.id == wanted) {
            return Ok(true);
        }
        if tokio::time::Instant::now() > end {
            return Ok(false);
        }
        tokio::time::sleep(PAUSE).await;
    }
}

/// A answers the story, then the answer is deleted again on both sides.
async fn reply(a: &Side, user: &str, story: &str) -> Result<()> {
    let feed = a.network.story_feed().context("no stories")?;
    let sent = feed
        .reply_to_story(&a.id, user, story, "A test reply")
        .await?;
    println!("reply: sent, quotes the story {}", sent.reply.is_some());
    tokio::time::sleep(PAUSE).await;
    // The id it was sent under may have changed once the network took it.
    let lines = a.network.messages(&a.id, &a.chat, None).await?;
    let ids: Vec<String> = lines
        .iter()
        .rev()
        .find(|line| line.outgoing && line.text == "A test reply")
        .map(|line| vec![line.id.clone()])
        .unwrap_or_else(|| vec![sent.id.clone()]);
    if let Some(deletes) = a.network.deletes() {
        let gone = deletes.delete_messages(&a.id, &a.chat, &ids, true).await;
        println!("reply: deleted again {}", gone.is_ok());
    }
    Ok(())
}

async fn story(a: &Side, b: &Side) -> Result<()> {
    let (Concrete::Telegram(network_b), Concrete::Telegram(_)) = (&b.concrete, &a.concrete) else {
        bail!("stories are checked on Telegram; WhatsApp has status");
    };
    let target = other(a).await?;
    let a_user = other(b).await?.user;
    let a_id: i64 = a_user
        .rsplit(':')
        .next()
        .and_then(|id| id.parse().ok())
        .context("A's user id")?;
    // A story wants a phone-shaped picture; the icon is the fallback.
    let photo = std::env::var_os("PEOPLE_STORY_PHOTO").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../desktop/icons/256x256.png"),
        std::path::PathBuf::from,
    );
    let client = network_b.client();
    let posted = client
        .post_test_story(&b.id, &photo, a_id, false)
        .await
        .map_err(anyhow::Error::msg)?;
    println!("story: posted by B");
    let result = async {
        let seen = a_sees(a, &target.user, &posted.to_string()).await?;
        println!("story: A lists it {seen}");
        let feed = a.network.story_feed().context("no stories")?;
        let authors = feed.story_authors(&a.id).await?;
        println!(
            "story: B among A's story authors {}",
            authors
                .iter()
                .any(|author| author.person.user == target.user)
        );
        tokio::time::sleep(Duration::from_secs(15)).await;
        let viewers = client
            .test_story_viewers(&b.id, posted)
            .await
            .map_err(anyhow::Error::msg)?;
        println!("story: B's viewers after A looked: {viewers}");
        ensure!(seen, "A never saw the story");
        ensure!(viewers == 0, "looking told B");
        reply(a, &target.user, &posted.to_string()).await?;
        tokio::time::sleep(PAUSE).await;
        feed.react_to_story(&a.id, &target.user, &posted.to_string(), "👍")
            .await?;
        println!("story: reacted");
        tokio::time::sleep(PAUSE).await;
        let after = client
            .test_story_viewers(&b.id, posted)
            .await
            .map_err(anyhow::Error::msg)?;
        println!("story: B's viewers after the reply and reaction: {after}");
        Ok(())
    }
    .await;
    let deleted = client.delete_test_story(&b.id, posted).await;
    println!("story: taken down {}", deleted.is_ok());
    result
}

async fn status(a: &Side, b: &Side) -> Result<()> {
    let Concrete::WhatsApp(network_b) = &b.concrete else {
        bail!("status is WhatsApp's; Telegram has story");
    };
    let target = other(a).await?;
    let to = address(&b.chat).to_owned();
    let posted = network_b
        .post_test_status(&b.id, "A test status", &to)
        .await
        .map_err(anyhow::Error::msg)?;
    println!("status: posted by B");
    let result = async {
        let seen = a_sees(a, &target.user, &posted).await?;
        println!("status: A lists it {seen}");
        let feed = a.network.story_feed().context("no stories")?;
        let authors = feed.story_authors(&a.id).await?;
        println!(
            "status: B among A's story authors {}",
            authors
                .iter()
                .any(|author| author.person.user == target.user)
        );
        tokio::time::sleep(Duration::from_secs(20)).await;
        let told = network_b.test_status_reads().contains(&posted);
        println!("status: B heard A read it {told}");
        ensure!(seen, "A never saw the status");
        ensure!(!told, "looking told B");
        reply(a, &target.user, &posted).await
    }
    .await;
    let revoked = network_b.revoke_test_status(&b.id, &posted, &to).await;
    println!("status: taken down {}", revoked.is_ok());
    result
}

#[tokio::main]
async fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let network = args.next().context("which network: telegram or whatsapp")?;
    let steps = args.next().context("which checks, e.g. find,match")?;
    let root = config::default_root();
    let config = Config::load(&root.join(&network))?;
    let a = open(&network, &root, &config, false).await?;
    let b = open(&network, &root, &config, true).await?;
    let mut failed = 0;
    for step in steps.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let outcome = match step {
            "find" => find(&network, &a, &b).await,
            "match" => matched(&network, &a, &b).await,
            "block" => block(&a).await,
            "photos" => photos(&a, &b).await,
            "ownphoto" => own_photo(&a, &b).await,
            "story" => story(&a, &b).await,
            "status" => status(&a, &b).await,
            other => Err(anyhow::anyhow!("no check called {other:?}")),
        };
        match outcome {
            Ok(()) => println!("{step}: ok"),
            Err(error) => {
                failed += 1;
                println!("{step}: FAILED: {error:#}");
            }
        }
        tokio::time::sleep(PAUSE).await;
    }
    a.network.close().await;
    b.network.close().await;
    ensure!(failed == 0, "{failed} checks failed");
    Ok(())
}
