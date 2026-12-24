//! Groups the run makes for itself: a scenario that needs "Test group"
//! (`A and B are in the group "Test group"`) on a network whose
//! `network-half.json` has no alias for it, and where A has no group of
//! that title, gets one made through `GroupAdmin`, of A and B, the first
//! time a scenario asks. It is the alias's group for the rest of the
//! network's runs, and is taken down when they end (B leaves, A deletes
//! it, or leaves it where the network cannot delete a group).
//!
//! A made group is titled `<alias> (crm-chat <run nonce>)`. A run that
//! ended before taking its groups down (killed, crashed) leaves them
//! behind; the next run that makes a group takes down every group of A's
//! titled so first.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;
use std::time::Duration;

use anyhow::{anyhow, Context as _, Result};
use crm_chat_core::{ChatKind, ChatPreview};
use crm_chat_network::Network;

use crate::eventually;
use crate::world::{Other, Run};

/// The marker in a made group's title.
const MARK: &str = " (crm-chat ";

/// How long a made group may take to reach both chat lists.
const LISTED: Duration = Duration::from_secs(60);

/// How long one taken down may stay in A's list.
const GONE: Duration = Duration::from_secs(20);

/// A group the run made.
#[derive(Debug, Clone)]
pub struct Made {
    pub title: String,
    /// A's id of it; empty for one B made.
    pub a_chat: String,
    /// B made it, so A is a plain member.
    pub of_b: bool,
}

/// What `ensure_own` makes: all of A's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Own {
    /// A group that can have links, a log and tags, with B in it.
    Group,
    Forum,
    Channel,
}

/// The groups a network's runs made, by alias; shared by its runs (one per
/// dialog kind).
#[derive(Debug, Default)]
pub struct Groups {
    made: Mutex<BTreeMap<String, Made>>,
    /// Groups a scenario made and left (B too): their titles, by alias,
    /// for the checks after; nothing is left to take down.
    left: Mutex<BTreeMap<String, String>>,
    /// The aliases of those C had to be in for the network to make them.
    with_c: Mutex<BTreeSet<String>>,
    /// Leftovers of earlier runs were looked for.
    swept: Mutex<bool>,
}

/// Whether a title is one a run gave a group it made.
pub fn is_made_title(title: &str) -> bool {
    title
        .find(MARK)
        .is_some_and(|at| at > 0 && title.ends_with(')'))
}

/// The title a run gives the group it makes for `alias`.
pub fn title_for(alias: &str, nonce: &str) -> String {
    format!("{alias}{MARK}{nonce})")
}

/// Whether the run `nonce` made the group titled so, itself or in one of its
/// scenarios, whose number comes after the run's nonce.
fn is_of_run(title: &str, nonce: &str) -> bool {
    is_made_title(title)
        && title.rsplit_once(MARK).is_some_and(|(_, rest)| {
            rest.trim_end_matches(')')
                .strip_prefix(nonce)
                .is_some_and(|number| number.chars().all(|c| c.is_ascii_digit()))
        })
}

impl Groups {
    /// The title of the group made for `alias`, if one was.
    pub fn title(&self, alias: &str) -> Option<String> {
        self.lock()
            .get(alias)
            .map(|made| made.title.clone())
            .or_else(|| self.left_lock().get(alias).cloned())
    }

    /// Whether C is in the group made for `alias` too.
    pub fn has_c(&self, alias: &str) -> bool {
        let with_c = self.with_c.lock().unwrap_or_else(|e| e.into_inner());
        with_c.contains(alias)
    }

    fn left_lock(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, String>> {
        self.left.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A group a scenario made itself (`A makes a group … with B`): taken
    /// down with the others unless the scenario leaves it.
    pub fn note(&self, alias: &str, made: Made) {
        self.left_lock().remove(alias);
        self.lock().insert(alias.to_owned(), made);
    }

    /// A made group is called this now.
    pub fn renamed(&self, alias: &str, title: &str) {
        if let Some(made) = self.lock().get_mut(alias) {
            made.title = title.to_owned();
        }
    }

    /// The scenario left the group it made, and B did too.
    pub fn left(&self, alias: &str) {
        if let Some(made) = self.lock().remove(alias) {
            self.left_lock().insert(alias.to_owned(), made.title);
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, Made>> {
        self.made.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Makes the group for `alias` (A and B in it) unless made already;
    /// waits until both list it.
    pub async fn ensure(&self, run: &Run, alias: &str) -> Result<Made> {
        if let Some(made) = self.lock().get(alias).cloned() {
            return Ok(made);
        }
        let a_admin = run.a.group_admin().ok_or_else(|| {
            anyhow!(
                "no group {alias:?} is configured and the network cannot make one (no groupAdmin)"
            )
        })?;
        let b_admin = run
            .b
            .network
            .group_admin()
            .ok_or_else(|| anyhow!("the network has no groupAdmin"))?;
        self.sweep(run).await;
        let b_user = b_admin
            .own_user_id(&run.b.id)
            .await
            .context("B's user id")?;
        let title = title_for(alias, &run.nonce);
        println!("  making the group {title:?} for {alias:?}");
        let chat = match a_admin
            .create_group(&run.a_id, &title, std::slice::from_ref(&b_user))
            .await
        {
            Ok(chat) => chat,
            // Some networks (Instagram) make a group of three people or
            // more only: the stranger joins it, where there is one.
            Err(error) => {
                let third = run
                    .third
                    .as_ref()
                    .and_then(|third| Some((third, third.network.group_admin()?)));
                let Some((third, admin)) = third else {
                    return Err(anyhow!(error).context(format!("making the group {title:?}")));
                };
                println!("  {error}; again with C");
                let _ = third.network.restore().await;
                crate::world::ready(third.network.as_ref(), &third.id, run.connect).await;
                let c_user = admin.own_user_id(&third.id).await.context("C's user id")?;
                let made = a_admin
                    .create_group(&run.a_id, &title, &[b_user, c_user])
                    .await
                    .with_context(|| format!("making the group {title:?}"))?;
                let mut with_c = self.with_c.lock().unwrap_or_else(|e| e.into_inner());
                with_c.insert(alias.to_owned());
                made
            }
        };
        anyhow::ensure!(
            chat.kind == ChatKind::Group,
            "making the group {title:?} answered a {:?} chat, {}",
            chat.kind,
            chat.id
        );
        let made = Made {
            title: title.clone(),
            a_chat: chat.id.clone(),
            of_b: false,
        };
        // Noted at once, so it is taken down even if it never lists.
        self.lock().insert(alias.to_owned(), made.clone());
        eventually!(LISTED, {
            listed(run.a.as_ref(), &run.a_id, &title).await?;
            listed(run.b.network.as_ref(), &run.b.id, &title).await
        })
        .with_context(|| format!("the made group {title:?} is not listed by both"))?;
        Ok(made)
    }

    /// Looks for leftovers of earlier runs, once.
    async fn sweep(&self, run: &Run) {
        let sweep = {
            let mut swept = self.swept.lock().unwrap_or_else(|e| e.into_inner());
            !std::mem::replace(&mut *swept, true)
        };
        if sweep {
            sweep_leftovers(run).await;
        }
    }

    /// Makes a group, forum or channel of A's own, unless made already;
    /// waits until A lists it. The caller sees to B being in it.
    pub async fn ensure_own(&self, run: &Run, alias: &str, own: Own) -> Result<Made> {
        if let Some(made) = self.lock().get(alias).cloned() {
            return Ok(made);
        }
        self.sweep(run).await;
        let title = title_for(alias, &run.nonce);
        println!("  A makes {title:?} for {alias:?}");
        let joining = run.a.joining().filter(|joining| joining.makes_channels());
        let a_chat = match (own, joining) {
            (Own::Forum, _) => {
                run.a
                    .forums()
                    .ok_or_else(|| anyhow!("the network has no forums"))?
                    .create_forum(&run.a_id, &title)
                    .await?
            }
            (_, Some(joining)) => {
                joining
                    .create_chat(&run.a_id, &title, "", own == Own::Channel)
                    .await?
                    .id
            }
            (Own::Channel, None) => return Err(anyhow!("the network makes no channels")),
            // A network with one kind of group.
            (Own::Group, None) => return self.ensure(run, alias).await,
        };
        let made = Made {
            title: title.clone(),
            a_chat,
            of_b: false,
        };
        self.lock().insert(alias.to_owned(), made.clone());
        eventually!(LISTED, {
            let rows = run.a.chat_previews(&run.a_id).await?;
            anyhow::ensure!(
                rows.iter().any(|row| row.title == title),
                "A does not list it"
            );
            Ok(())
        })
        .with_context(|| format!("the made {title:?} is not listed"))?;
        Ok(made)
    }

    /// Makes a group of B's with A in it, unless made already; waits until
    /// both list it.
    pub async fn ensure_of_b(&self, run: &Run, alias: &str) -> Result<Made> {
        if let Some(made) = self.lock().get(alias).cloned() {
            return Ok(made);
        }
        let missing = || anyhow!("the network has no groupAdmin");
        let a_user = run
            .a
            .group_admin()
            .ok_or_else(missing)?
            .own_user_id(&run.a_id)
            .await
            .context("A's user id")?;
        let title = title_for(alias, &run.nonce);
        println!("  B makes the group {title:?} for {alias:?}");
        run.b
            .network
            .group_admin()
            .ok_or_else(missing)?
            .create_group(&run.b.id, &title, &[a_user])
            .await
            .with_context(|| format!("B making the group {title:?}"))?;
        let made = Made {
            title: title.clone(),
            a_chat: String::new(),
            of_b: true,
        };
        self.lock().insert(alias.to_owned(), made.clone());
        eventually!(LISTED, {
            listed(run.a.as_ref(), &run.a_id, &title).await?;
            listed(run.b.network.as_ref(), &run.b.id, &title).await
        })
        .with_context(|| format!("the made group {title:?} is not listed by both"))?;
        Ok(made)
    }

    /// Takes down every group the runs made: B leaves, then A deletes it
    /// (or leaves, where the network cannot delete one). Answers what
    /// failed, by title.
    pub async fn take_down(&self, run: &Run) -> Vec<(String, String)> {
        let made: Vec<Made> = std::mem::take(&mut *self.lock()).into_values().collect();
        let mut failed = Vec::new();
        if made.is_empty() {
            return failed;
        }
        // The last scenario may have left A or B offline.
        for (network, id) in [(&run.a, &run.a_id), (&run.b.network, &run.b.id)] {
            let _ = network.restore().await;
            crate::world::ready(network.as_ref(), id, run.connect).await;
        }
        for group in made {
            println!("  taking down the made group {:?}", group.title);
            let taken = if group.of_b {
                take_down_of_b(run, &group.title).await
            } else {
                take_down(run, &group.title, Some(&group.a_chat)).await
            };
            if let Err(error) = taken {
                failed.push((group.title, format!("{error:#}")));
            }
        }
        failed
    }
}

/// The id of the group or channel a list has under `title`.
fn newest(rows: &[ChatPreview], title: &str) -> Option<String> {
    let mut rows = rows.iter();
    rows.find(|row| row.title == title && matches!(row.kind, ChatKind::Group | ChatKind::Channel))
        .map(|row| row.id.clone())
}

async fn listed(network: &dyn Network, id: &str, title: &str) -> Result<String> {
    network
        .chat_previews(id)
        .await?
        .into_iter()
        .find(|row| row.title == title && row.kind == ChatKind::Group)
        .map(|row| row.id)
        .ok_or_else(|| anyhow!("{id} does not list {title:?}"))
}

/// B leaves the group titled `title` (if B lists it), then A deletes it
/// (`a_chat`, or found by title).
async fn take_down(run: &Run, title: &str, a_chat: Option<&str>) -> Result<()> {
    let a_admin = run
        .a
        .group_admin()
        .ok_or_else(|| anyhow!("the network has no groupAdmin"))?;
    let mut problems = Vec::new();
    if let Err(error) = leave(&run.b, title).await {
        problems.push(format!("B did not leave: {error:#}"));
    }
    // Under its newest id, as in `take_down_of_b`: deleting the small group
    // it was once answers well and leaves the group it became.
    let rows = run.a.chat_previews(&run.a_id).await.unwrap_or_default();
    let a_chat = newest(&rows, title)
        .or_else(|| a_chat.map(str::to_owned))
        .ok_or_else(|| anyhow!("A does not list {title:?}"))?;
    let deleted = if a_admin.deletes_groups() {
        a_admin.delete_group(&run.a_id, &a_chat).await
    } else {
        Err(crm_chat_network::Error::unsupported("deleteGroup"))
    };
    if let Err(error) = deleted {
        if a_admin.deletes_groups() {
            problems.push(format!("A did not delete it: {error}"));
        }
        if let Err(error) = a_admin.leave_group(&run.a_id, &a_chat).await {
            problems.push(format!("A did not leave: {error}"));
        }
    }
    // An answer without an error is not yet a group that is gone. One that
    // stays in the list to be read only is.
    let gone: Result<()> = eventually!(GONE, {
        let mut rows = run.a.chat_previews(&run.a_id).await?;
        rows.retain(|row| row.closed.is_none());
        anyhow::ensure!(newest(&rows, title).is_none(), "A is still in it");
        Ok(())
    });
    if let Err(error) = gone {
        problems.push(error.to_string());
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(anyhow!(problems.join("; ")))
    }
}

/// B deletes the group it made, titled `title`, or both leave it.
async fn take_down_of_b(run: &Run, title: &str) -> Result<()> {
    let b = &run.b;
    let admin = b
        .network
        .group_admin()
        .ok_or_else(|| anyhow!("the network has no groupAdmin"))?;
    // Under its newest id: slow mode makes a small group another chat.
    let chat = listed(b.network.as_ref(), &b.id, title).await?;
    if admin.deletes_groups() {
        return Ok(admin.delete_group(&b.id, &chat).await?);
    }
    if let (Some(admin), Ok(chat)) = (
        run.a.group_admin(),
        listed(run.a.as_ref(), &run.a_id, title).await,
    ) {
        admin.leave_group(&run.a_id, &chat).await?;
    }
    Ok(admin.leave_group(&b.id, &chat).await?)
}

/// Another account leaves the group titled `title`, if it lists it.
async fn leave(other: &Other, title: &str) -> Result<()> {
    let admin = other
        .network
        .group_admin()
        .ok_or_else(|| anyhow!("the network has no groupAdmin"))?;
    let Ok(chat) = listed(other.network.as_ref(), &other.id, title).await else {
        return Ok(());
    };
    admin.leave_group(&other.id, &chat).await?;
    Ok(())
}

/// Whether `CRM_CHAT_KEEP_GROUPS` (parts of titles, `a|b`) asks to leave an
/// earlier run's group alone: another may still be looking at it.
fn is_kept(title: &str, keep: &str) -> bool {
    keep.split('|')
        .any(|part| !part.is_empty() && title.contains(part))
}

/// Takes down the groups earlier runs made and left behind, but those
/// [`is_kept`] names.
async fn sweep_leftovers(run: &Run) {
    let rows = match run.a.chat_previews(&run.a_id).await {
        Ok(rows) => rows,
        Err(error) => {
            println!("  could not look for groups earlier runs left: {error}");
            return;
        }
    };
    for row in rows {
        let made = matches!(row.kind, ChatKind::Group | ChatKind::Channel);
        if !made || !is_made_title(&row.title) || is_of_run(&row.title, &run.nonce) {
            continue;
        }
        // One made through `RunForums` waits for a run to take it over.
        if row.forum && run.a.run_forums().is_some() {
            continue;
        }
        let keep = std::env::var("CRM_CHAT_KEEP_GROUPS").unwrap_or_default();
        if is_kept(&row.title, &keep) {
            println!("  leaving {:?}, as asked", row.title);
            continue;
        }
        println!("  taking down {:?}, left by an earlier run", row.title);
        if let Err(error) = take_down(run, &row.title, Some(&row.id)).await {
            println!("    it stays: {error:#}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{is_kept, is_made_title, is_of_run, title_for};

    #[test]
    fn a_group_another_needs_is_left_alone() {
        let title = "Read by all (crm-chat rcs6t4)";
        assert!(is_kept(title, "rcs6t4"));
        assert!(is_kept(title, "Other|Read by all"));
        assert!(!is_kept(title, "Other"));
        assert!(!is_kept(title, ""));
        assert!(!is_kept(title, "|"));
    }

    #[test]
    fn a_group_of_this_run_is_no_leftover() {
        assert!(is_of_run("Own group (crm-chat 7avqg)", "7avqg"));
        // A scenario's own, with its number.
        assert!(is_of_run("Some days (crm-chat 7avqg0)", "7avqg"));
        assert!(is_of_run("Some days (crm-chat 7avqg12)", "7avqg"));
        assert!(!is_of_run("Read by all (crm-chat rcs6t4)", "7avqg"));
        assert!(!is_of_run("Some days (crm-chat 7avqgx)", "7avqg"));
        assert!(!is_of_run("Some days", "7avqg"));
    }

    #[test]
    fn made_titles_are_known_again() {
        let title = title_for("Test group", "ab3cd");
        assert_eq!(title, "Test group (crm-chat ab3cd)");
        assert!(is_made_title(&title));
        assert!(!is_made_title("Test group"));
        assert!(!is_made_title("Family (crm-chat fans"));
        assert!(!is_made_title(" (crm-chat x)"));
    }
}
