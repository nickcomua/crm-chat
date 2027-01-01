//! What a scenario needs B's account to do that the trait has no call for,
//! since the app never does it: put up a story or a post, and hear who was
//! told to have seen it. Each network's own test hooks do it
//! (`testing` features); a network without them says to do it by hand.
//!
//! What goes up only A may see, and it stays up for the rest of the
//! network's runs, so that scenarios share it; [`take_down`] takes it away
//! at their end, with the profile photo B got for the photo scenario.
//! Telegram's story stays up for its day, and later runs use it again: an
//! account may post only a few a week (`WeeklyLimitExceeded`).
//! `CRM_CHAT_STORY_DOWN=1` takes one this run posted away as well.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use anyhow::{anyhow, Context as _, Result};
use crm_chat_network::Network;
use futures::future::BoxFuture;

use crate::world::Run;

/// B's account, beyond the trait.
pub trait Hands: Send + Sync {
    /// Whether a story stays up after the run, for the next one.
    fn leaves_up(&self) -> bool;

    /// The story B has up already, or puts up a story only A may see, for a day, and where the network has
    /// posts on B's profile too. Answers its id as A's network names it.
    fn post_story<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Result<String>>;

    /// How many people B's account was told have seen the story.
    fn seen_by<'a>(&'a self, id: &'a str, story: &'a str) -> BoxFuture<'a, Result<usize>>;

    /// The emoji A gave B's story, as B's account has it.
    fn reaction<'a>(
        &'a self,
        _id: &'a str,
        _story: &'a str,
    ) -> BoxFuture<'a, Result<Option<String>>> {
        Box::pin(async { Err(anyhow!("the network's test hooks read no story reactions")) })
    }

    fn take_down<'a>(&'a self, id: &'a str, story: &'a str) -> BoxFuture<'a, Result<()>>;

    /// Sets how long new messages in B's chat with A stay (0: for ever).
    fn set_timer<'a>(&'a self, _id: &'a str, _seconds: u32) -> BoxFuture<'a, Result<()>> {
        Box::pin(async { Err(anyhow!("the network's test hooks set no chat timer")) })
    }

    /// The posts of a channel of the account `id`'s own (A's too: both are
    /// open on the network's one client) say who wrote them from now on.
    fn sign_posts<'a>(&'a self, _id: &'a str, _chat: &'a str) -> BoxFuture<'a, Result<()>> {
        Box::pin(async { Err(anyhow!("the network's test hooks sign no posts")) })
    }

    /// The name of the folder a link gives and how many chats are in it, as
    /// `id` sees it. Nothing is joined.
    fn read_folder_link<'a>(
        &'a self,
        _id: &'a str,
        _link: &'a str,
    ) -> BoxFuture<'a, Result<(String, usize)>> {
        Box::pin(async { Err(anyhow!("the network's test hooks open no folder link")) })
    }

    /// Ends a link to a folder of `id`'s.
    fn end_folder_link<'a>(
        &'a self,
        _id: &'a str,
        _folder: i32,
        _link: &'a str,
    ) -> BoxFuture<'a, Result<()>> {
        Box::pin(async { Err(anyhow!("the network's test hooks end no folder link")) })
    }
}

/// B's network with its hands; `a` is A's address as B's chat with A names
/// it.
pub type OpenHands = fn(PathBuf, String) -> Result<(Arc<dyn Network>, Arc<dyn Hands>)>;

/// What the runs put up on B's account.
#[derive(Debug, Default)]
pub struct Up {
    pub story: Option<String>,
    /// B's own id of the profile photo it was given.
    pub photo: Option<String>,
    /// A's own id of a profile photo a scenario gave it and did not delete.
    pub a_photo: Option<String>,
    /// The bios A and B had before the run first changed them.
    pub a_bio: Option<String>,
    pub b_bio: Option<String>,
    /// Why no bio may be changed any more: the network refused, or one that
    /// was written read back as something else.
    pub bios_unread: Option<String>,
    /// A group whose description a scenario changed and has not put back:
    /// its id at A, and what it said.
    pub described: Option<(String, String)>,
    /// A's name and birthday, and who saw A's bio, before a scenario changed
    /// them and until it put them back (`steps/settings.rs`).
    pub a_details: Option<crm_chat_core::OwnDetails>,
    pub a_privacy: Option<crm_chat_core::PrivacySetting>,
    /// Who could add B to groups, likewise (`steps/rooms.rs`).
    pub b_privacy: Option<crm_chat_core::PrivacySetting>,
    /// Whether A and B showed when they were online, before a scenario
    /// turned it on, likewise (`steps/live_online.rs`).
    pub a_activity: Option<crm_chat_core::PrivacySetting>,
    pub b_activity: Option<crm_chat_core::PrivacySetting>,
    /// The folders made on A, and the links to them, that no scenario has
    /// taken away again (`steps/live_rooms.rs`).
    pub a_folders: Vec<i32>,
    pub a_folder_links: Vec<(i32, String)>,
    /// The timer A's new chats started with, likewise.
    pub a_new_chats: Option<i32>,
    /// B's chat with A has a timer that a scenario has not turned off.
    pub timer: bool,
}

/// The part of a private chat's id that names the other side
/// (`b:<user id>`, `b:<number>@s.whatsapp.net`).
pub fn address(direct: &str) -> &str {
    direct.split_once(':').map_or(direct, |(_, rest)| rest)
}

fn failed(error: String) -> anyhow::Error {
    anyhow!(error)
}

struct TelegramHands {
    network: Arc<crm_chat_telegram::Telegram>,
    a: i64,
    /// What came of posting a story: it is tried once a run, a refusal stays.
    posted: OnceLock<std::result::Result<String, String>>,
}

impl TelegramHands {
    async fn post(&self, id: &str) -> std::result::Result<String, String> {
        // The runner may run away from its sources: the picture is in it.
        let photo = std::env::temp_dir().join(format!("crm-chat-story-{}.jpg", std::process::id()));
        std::fs::write(&photo, STORY).map_err(|error| error.to_string())?;
        let client = self.network.client();
        let story = client.post_test_story(id, &photo, self.a, true).await;
        let _ = std::fs::remove_file(&photo);
        Ok(story?.to_string())
    }
}

impl Hands for TelegramHands {
    fn leaves_up(&self) -> bool {
        let down = std::env::var("CRM_CHAT_STORY_DOWN").is_ok_and(|v| v == "1");
        !(down && matches!(self.posted.get(), Some(Ok(_))))
    }

    fn post_story<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Result<String>> {
        Box::pin(async move {
            let up = self.network.client().test_story_up(id).await;
            if let Some(story) = up.map_err(failed)? {
                return Ok(story.to_string());
            }
            if let Some(posted) = self.posted.get() {
                return posted.clone().map_err(failed);
            }
            let posted = self.post(id).await;
            self.posted.get_or_init(|| posted).clone().map_err(failed)
        })
    }

    fn seen_by<'a>(&'a self, id: &'a str, story: &'a str) -> BoxFuture<'a, Result<usize>> {
        Box::pin(async move {
            let seen = self
                .network
                .client()
                .test_story_viewers(id, story.parse()?)
                .await
                .map_err(failed)?;
            Ok(usize::try_from(seen)?)
        })
    }

    fn reaction<'a>(
        &'a self,
        id: &'a str,
        story: &'a str,
    ) -> BoxFuture<'a, Result<Option<String>>> {
        Box::pin(async move {
            let client = self.network.client();
            let given = client.test_story_reaction(id, story.parse()?, self.a).await;
            given.map_err(failed)
        })
    }

    fn take_down<'a>(&'a self, id: &'a str, story: &'a str) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            self.network
                .client()
                .delete_test_story(id, story.parse()?)
                .await
                .map_err(failed)
        })
    }

    fn sign_posts<'a>(&'a self, id: &'a str, chat: &'a str) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            let client = self.network.client();
            client.sign_test_posts(id, chat).await.map_err(failed)
        })
    }

    fn read_folder_link<'a>(
        &'a self,
        id: &'a str,
        link: &'a str,
    ) -> BoxFuture<'a, Result<(String, usize)>> {
        Box::pin(async move {
            let client = self.network.client();
            client.read_test_folder_link(id, link).await.map_err(failed)
        })
    }

    fn end_folder_link<'a>(
        &'a self,
        id: &'a str,
        folder: i32,
        link: &'a str,
    ) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            self.network
                .client()
                .end_test_folder_link(id, folder, link)
                .await
                .map_err(failed)
        })
    }
}

/// A made-up picture of a phone's shape.
const STORY: &[u8] = include_bytes!("../samples/story.jpg");

pub fn telegram(dir: PathBuf, a: String) -> Result<(Arc<dyn Network>, Arc<dyn Hands>)> {
    let network = crate::registry::telegram_network(&dir)?;
    let a = a.parse().context("A's user id in B's chat with A")?;
    let hands = TelegramHands {
        network: network.clone(),
        a,
        posted: OnceLock::new(),
    };
    Ok((network, Arc::new(hands)))
}

struct WhatsAppHands {
    network: Arc<crm_chat_whatsapp::page::Accounts>,
    a: String,
}

impl Hands for WhatsAppHands {
    fn leaves_up(&self) -> bool {
        false
    }

    fn post_story<'a>(&'a self, id: &'a str) -> BoxFuture<'a, Result<String>> {
        Box::pin(async move {
            self.network
                .post_test_status(id, "A test status", &self.a)
                .await
                .map_err(failed)
        })
    }

    fn seen_by<'a>(&'a self, _: &'a str, story: &'a str) -> BoxFuture<'a, Result<usize>> {
        Box::pin(async move {
            let reads = self.network.test_status_reads();
            Ok(reads.iter().filter(|read| *read == story).count())
        })
    }

    // Only A may see the status, so what is on it is A's.
    fn reaction<'a>(
        &'a self,
        id: &'a str,
        story: &'a str,
    ) -> BoxFuture<'a, Result<Option<String>>> {
        Box::pin(async move {
            let given = self.network.test_status_reactions(id, story).await;
            Ok(given.map_err(failed)?.pop())
        })
    }

    fn take_down<'a>(&'a self, id: &'a str, story: &'a str) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            self.network
                .revoke_test_status(id, story, &self.a)
                .await
                .map_err(failed)
        })
    }

    fn set_timer<'a>(&'a self, id: &'a str, seconds: u32) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            self.network
                .set_test_timer(id, &self.a, seconds)
                .await
                .map_err(failed)
        })
    }
}

pub fn whatsapp(dir: PathBuf, a: String) -> Result<(Arc<dyn Network>, Arc<dyn Hands>)> {
    let root = crate::registry::accounts_root("whatsapp", &dir, "session.db")?;
    let network = Arc::new(crm_chat_whatsapp::page::Accounts::new(root));
    let hands = WhatsAppHands {
        network: network.clone(),
        a,
    };
    Ok((network, Arc::new(hands)))
}

/// Signal's library posts no stories; the timer is the app's own to set.
#[cfg(feature = "agpl-signal")]
struct SignalHands {
    network: Arc<crm_chat_signal::Accounts<crm_chat_signal::Signal>>,
    a: String,
}

#[cfg(feature = "agpl-signal")]
fn no_stories<'a, T: 'a>() -> BoxFuture<'a, Result<T>> {
    Box::pin(async { Err(anyhow!("Signal's library posts no stories")) })
}

#[cfg(feature = "agpl-signal")]
impl Hands for SignalHands {
    fn leaves_up(&self) -> bool {
        false
    }

    fn post_story<'a>(&'a self, _: &'a str) -> BoxFuture<'a, Result<String>> {
        no_stories()
    }

    fn seen_by<'a>(&'a self, _: &'a str, _: &'a str) -> BoxFuture<'a, Result<usize>> {
        no_stories()
    }

    fn take_down<'a>(&'a self, _: &'a str, _: &'a str) -> BoxFuture<'a, Result<()>> {
        no_stories()
    }

    fn set_timer<'a>(&'a self, id: &'a str, seconds: u32) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            let timer = self.network.auto_delete();
            let timer = timer.ok_or_else(|| anyhow!("Signal has no timers"))?;
            let chat = format!("{id}:{}", self.a);
            Ok(timer
                .set_auto_delete(id, &chat, i32::try_from(seconds)?)
                .await?)
        })
    }
}

#[cfg(feature = "agpl-signal")]
pub fn signal(dir: PathBuf, a: String) -> Result<(Arc<dyn Network>, Arc<dyn Hands>)> {
    let network = crate::registry::signal_network(&dir)?;
    let hands = SignalHands {
        network: network.clone(),
        a,
    };
    Ok((network, Arc::new(hands)))
}

/// Takes down what the runs put up on B's account; answers what stayed.
pub async fn take_down(run: &Run) -> Vec<(String, String)> {
    let mut up = std::mem::take(&mut *run.up.lock().await);
    if run.hands.as_ref().is_some_and(|hands| hands.leaves_up()) {
        up.story = None;
    }
    let mut stayed = Vec::new();
    put_back_bios(run, &mut up, &mut stayed).await;
    crate::steps::settings::put_back(run, &mut up, &mut stayed).await;
    if let (Some(photo), Some(own)) = (up.a_photo.take(), run.a.own_photos()) {
        println!("  deleting A's test photo");
        let _ = run.a.restore().await;
        crate::world::ready(run.a.as_ref(), &run.a_id, run.connect).await;
        if let Err(error) = own.delete_own_photo(&run.a_id, &photo).await {
            stayed.push(("A's profile photo".to_owned(), error.to_string()));
        }
    }
    crate::steps::live_rooms::put_back(run, &mut up, &mut stayed).await;
    if up.photo.is_none() && up.story.is_none() && !up.timer {
        return stayed;
    }
    let b = &run.b;
    let _ = b.network.restore().await;
    crate::world::ready(b.network.as_ref(), &b.id, run.connect).await;
    if let Some(hands) = &run.hands {
        if up.timer {
            println!("  turning the chat's timer off");
            if let Err(error) = hands.set_timer(&b.id, 0).await {
                stayed.push(("the chat's timer".to_owned(), format!("{error:#}")));
            }
        }
        if let Some(story) = up.story {
            println!("  taking down B's story");
            if let Err(error) = hands.take_down(&b.id, &story).await {
                stayed.push((format!("B's story {story}"), format!("{error:#}")));
            }
        }
    }
    if let (Some(photo), Some(own)) = (up.photo, b.network.own_photos()) {
        println!("  deleting B's profile photo");
        if let Err(error) = own.delete_own_photo(&b.id, &photo).await {
            stayed.push(("B's profile photo".to_owned(), error.to_string()));
        }
    }
    stayed
}

/// Whether a refusal is one after which an account is left alone: a captcha, a
/// check of the person, a limit, or the end of the login.
fn wants_the_person(why: &str) -> bool {
    let why = why.to_lowercase();
    [
        "captcha",
        "confirm",
        "429",
        "rate limit",
        "authentication",
        "logged out",
    ]
    .iter()
    .any(|sign| why.contains(sign))
}

/// Puts back the bios and the description a failed scenario left changed.
async fn put_back_bios(run: &Run, up: &mut Up, stayed: &mut Vec<(String, String)>) {
    let person = up.bios_unread.clone().filter(|why| wants_the_person(why));
    let sides = [
        ("A's bio", &run.a, &run.a_id, up.a_bio.take()),
        ("B's bio", &run.b.network, &run.b.id, up.b_bio.take()),
    ];
    for (what, network, id, before) in sides {
        let (Some(before), Some(bio)) = (before, network.bio()) else {
            continue;
        };
        if let Some(why) = &person {
            stayed.push((format!("{what}, which was {before:?},"), why.clone()));
            continue;
        }
        let _ = network.restore().await;
        crate::world::ready(network.as_ref(), id, run.connect).await;
        let put = match bio.own_bio_now(id).await {
            Ok(now) if now.text == before => continue,
            Ok(_) => bio.set_own_bio(id, &before).await.map(|_| ()),
            Err(error) => Err(error),
        };
        println!("  putting back {what}");
        if let Err(error) = put {
            stayed.push((what.to_owned(), error.to_string()));
        }
    }
    let Some((chat, before)) = up.described.take() else {
        return;
    };
    let _ = run.a.restore().await;
    crate::world::ready(run.a.as_ref(), &run.a_id, run.connect).await;
    if let Some(profiles) = run.a.profiles() {
        println!("  putting back a group's description");
        if let Err(error) = profiles.set_description(&run.a_id, &chat, &before).await {
            stayed.push(("a group's description".to_owned(), error.to_string()));
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_chat_names_its_other_side() {
        assert_eq!(super::address("b:123"), "123");
        assert_eq!(super::address("b:1@s.whatsapp.net"), "1@s.whatsapp.net");
    }

    #[test]
    fn after_a_check_or_a_limit_the_account_is_left_alone() {
        for why in [
            "Discord asks for a captcha for this. Do it in Discord itself.",
            "Discord wants you to confirm something on its own site first",
            "Discord API error (HTTP 429, code None): rate limited",
            "Discord rejected authentication: 401",
        ] {
            assert!(super::wants_the_person(why), "{why}");
        }
        assert!(!super::wants_the_person(
            "B's bio was set to \"a\" and reads \"b\""
        ));
    }
}
