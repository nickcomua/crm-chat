//! The one forum a network's runs make through the app's own doing
//! (`RunForums`): Discord's server.
//!
//! Making servers, inviting and joining are what Discord watches on new
//! accounts, so there is one of each, with a pause before it, and every
//! scenario that needs a forum shares it, whatever it calls it. It is titled
//! as a made group is (`crate::groups`), so it is known again: a run that
//! had failures leaves it up, the next one takes it over, and the run that
//! passes takes it down. Only a forum so titled *and* owned by A is ever
//! taken over or taken down.
//!
//! `CRM_CHAT_SERVER=keep` leaves it up after a run that passed too, `=drop`
//! takes it down whatever the scenarios did, even if none asked for it.

use std::collections::BTreeSet;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use anyhow::{anyhow, bail, ensure, Context as _, Result};
use crm_chat_core::{Joined, LinkRules, NewTopic, TopicKind};
use crm_chat_network::{Network, RunForums};

use crate::eventually;
use crate::groups::{is_made_title, title_for};
use crate::world::{ready, Run};

/// What it is called, before the run's mark.
const NAME: &str = "Test server";
/// The topic the scenarios of any forum talk in.
const TOPIC: &str = "Test topic";
/// Between two things the network watches.
const PAUSE: Duration = Duration::from_secs(20);
const LISTED: Duration = Duration::from_secs(60);

#[derive(Debug, Clone)]
struct Server {
    title: String,
    a_chat: String,
}

#[derive(Debug, Default)]
struct Known {
    server: Option<Server>,
    /// What the scenarios call it.
    aliases: BTreeSet<String>,
}

#[derive(Debug, Default)]
pub struct Servers(Mutex<Known>);

fn runs(run: &Run) -> Result<&dyn RunForums> {
    run.a
        .run_forums()
        .ok_or_else(|| anyhow!("the network has no runForums"))
}

/// Whether a row of A's is a server a run made. That A owns it is asked of the
/// network ([`owned`]).
fn is_made(title: &str, forum: bool) -> bool {
    forum && is_made_title(title) && title.starts_with(NAME)
}

async fn owned(run: &Run, chat: &str) -> bool {
    match runs(run) {
        Ok(forums) => forums
            .forum_rule(&run.a_id, chat)
            .await
            .is_ok_and(|rule| rule.delete),
        Err(_) => false,
    }
}

async fn lists(network: &dyn Network, id: &str, title: &str) -> Result<bool> {
    let rows = network.chat_previews(id).await?;
    Ok(rows.iter().any(|row| row.title == title && row.forum))
}

/// The server an earlier run left up for this one.
async fn left_up(run: &Run) -> Result<Option<Server>> {
    for row in run.a.chat_previews(&run.a_id).await? {
        if is_made(&row.title, row.forum) && owned(run, &row.id).await {
            return Ok(Some(Server {
                title: row.title,
                a_chat: row.id,
            }));
        }
    }
    Ok(None)
}

impl Servers {
    fn lock(&self) -> MutexGuard<'_, Known> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn title(&self, alias: &str) -> Option<String> {
        let known = self.lock();
        let server = known.server.as_ref()?;
        known.aliases.contains(alias).then(|| server.title.clone())
    }

    fn server(&self) -> Result<Server> {
        let server = self.lock().server.clone();
        server.ok_or_else(|| anyhow!("the run has no forum of its own"))
    }

    /// The run's forum, which `alias` names from now on: the one there is,
    /// one an earlier run left up, or a new one.
    pub async fn ensure(&self, run: &Run, alias: &str) -> Result<()> {
        let known = self.lock().server.is_some();
        if !known {
            let server = match left_up(run).await? {
                Some(server) => {
                    println!("  taking over {:?}, left up for this run", server.title);
                    server
                }
                None => make(run).await?,
            };
            self.lock().server = Some(server);
        }
        self.lock().aliases.insert(alias.to_owned());
        let server = self.server()?;
        eventually!(LISTED, {
            ensure!(
                lists(run.a.as_ref(), &run.a_id, &server.title).await?,
                "A does not list {:?}",
                server.title
            );
            Ok(())
        })
    }

    /// The invite into it: one that still lets people in, whichever run made
    /// it, else a new one.
    pub async fn invite(&self, run: &Run) -> Result<String> {
        let server = self.server()?;
        let invites = run
            .a
            .invites()
            .ok_or_else(|| anyhow!("the network has no inviteLinks"))?;
        let known = invites.invite_links(&run.a_id, &server.a_chat).await?;
        if let Some(valid) = known.into_iter().find(|link| !link.ended) {
            return Ok(valid.link);
        }
        tokio::time::sleep(PAUSE).await;
        let day = 24 * 60 * 60;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_secs();
        let rules = LinkRules {
            expires: i64::try_from(now)? + day,
            // More than B alone: an invite that is used up is gone, and could
            // not be ended by the scenario.
            limit: 5,
            ..LinkRules::default()
        };
        let made = invites
            .make_link(&run.a_id, &server.a_chat, &rules)
            .await
            .context("making the invite")?;
        Ok(made.link)
    }

    /// B is in it, by the invite unless it is already.
    pub async fn let_b_in(&self, run: &Run) -> Result<()> {
        let title = self.server()?.title;
        let b = &run.b;
        if lists(b.network.as_ref(), &b.id, &title).await? {
            return Ok(());
        }
        let link = self.invite(run).await?;
        tokio::time::sleep(PAUSE).await;
        println!("  B comes into {title:?} by the invite");
        let joined = b
            .network
            .joining()
            .ok_or_else(|| anyhow!("the network has no invites"))?
            .join_by_invite(&b.id, &link)
            .await
            .context("B joining by the invite")?;
        ensure!(!matches!(joined, Joined::Requested), "B has to ask first");
        eventually!(LISTED, {
            ensure!(
                lists(b.network.as_ref(), &b.id, &title).await?,
                "B does not list {title:?}"
            );
            Ok(())
        })
    }

    /// The topic the scenarios of any forum talk in.
    pub async fn ensure_topic(&self, run: &Run) -> Result<()> {
        let chat = self.server()?.a_chat;
        if crate::world::topic_id(run.a.as_ref(), &run.a_id, &chat, TOPIC)
            .await
            .is_ok()
        {
            return Ok(());
        }
        let topic = NewTopic {
            name: TOPIC.to_owned(),
            kind: TopicKind::Text,
            group: String::new(),
        };
        runs(run)?
            .new_topic(&run.a_id, &chat, &topic)
            .await
            .context("making the topic")?;
        Ok(())
    }

    /// Takes the server down, unless scenarios failed (`failed`): then it is
    /// left up for the next run. Answers what should have gone and did not.
    pub async fn take_down(&self, run: &Run, failed: bool) -> Vec<(String, String)> {
        let asked = std::env::var("CRM_CHAT_SERVER").unwrap_or_default();
        let drop = asked == "drop";
        let known = self.lock().server.clone();
        if run.a.run_forums().is_none() || (known.is_none() && !drop) {
            return Vec::new();
        }
        // The last scenario may have left A offline.
        let _ = run.a.restore().await;
        ready(run.a.as_ref(), &run.a_id, run.connect).await;
        let server = match known {
            Some(server) => server,
            None => match left_up(run).await {
                Ok(Some(server)) => server,
                Ok(None) => return Vec::new(),
                Err(error) => return vec![(NAME.to_owned(), format!("{error:#}"))],
            },
        };
        if !drop && (failed || asked == "keep") {
            println!(
                "  leaving {:?} up for the next run, which takes it over",
                server.title
            );
            return Vec::new();
        }
        println!("  A deletes {:?}", server.title);
        match delete(run, &server).await {
            Ok(()) => {
                *self.lock() = Known::default();
                Vec::new()
            }
            Err(error) => vec![(server.title, format!("{error:#}"))],
        }
    }
}

async fn make(run: &Run) -> Result<Server> {
    let forums = runs(run)?;
    let title = title_for(NAME, &run.nonce);
    tokio::time::sleep(PAUSE).await;
    println!("  A makes {title:?}");
    let a_chat = forums
        .new_forum(&run.a_id, &title, None)
        .await
        .with_context(|| format!("making {title:?}"))?;
    Ok(Server { title, a_chat })
}

/// Deletes it if it is, as the network has it now, a run's own.
async fn delete(run: &Run, server: &Server) -> Result<()> {
    let rows = run.a.chat_previews(&run.a_id).await?;
    let row = rows.into_iter().find(|row| row.id == server.a_chat);
    let Some(row) = row else {
        bail!("A does not list it");
    };
    ensure!(
        is_made(&row.title, row.forum),
        "it is called {:?} now: left alone",
        row.title
    );
    ensure!(owned(run, &row.id).await, "A does not own it: left alone");
    run.a
        .group_admin()
        .ok_or_else(|| anyhow!("the network has no groupAdmin"))?
        .delete_group(&run.a_id, &row.id)
        .await?;
    let gone = [(&run.a, &run.a_id), (&run.b.network, &run.b.id)];
    for (network, id) in gone {
        eventually!(LISTED, {
            ensure!(
                !lists(network.as_ref(), id, &server.title).await?,
                "{id} still lists it"
            );
            Ok(())
        })?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_server_with_the_mark_is_a_runs_own() {
        assert!(is_made("Test server (crm-chat ab3cd)", true));
        assert!(!is_made("Test server", true));
        assert!(!is_made("Friends (crm-chat ab3cd)", true));
        // A group chat of a run is `crate::groups`'s to take down.
        assert!(!is_made("Test server (crm-chat ab3cd)", false));
    }
}
