//! The closed app that stays connected (`@needs:news`): what Android's
//! service (`StayConnected.kt`) does, asked of the network by the same calls:
//! `news`, a moment for the events to settle, then `unread_since`.

use std::process::Command;
use std::time::{Duration, Instant};

use anyhow::{anyhow, ensure, Context as _, Result};
use crm_chat_core::NoticeGroup;
use crm_chat_network::notices;

use super::Args;
use crate::text::plain;
use crate::world::World;

/// The service's own pause after news (`SETTLE_MS`).
const SETTLE: Duration = Duration::from_millis(300);

/// The closed app.
#[derive(Debug, Clone, Copy)]
pub struct Closed {
    /// When it left the screen (Unix seconds).
    since: i64,
    /// The last answer of `news`.
    seen: u64,
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |time| i64::try_from(time.as_secs()).unwrap_or(0))
}

async fn news(w: &World, seen: u64, wait: Duration) -> Result<u64> {
    w.a.news(seen, wait)
        .await
        .ok_or_else(|| anyhow!("the network cannot say when something happened (news)"))
}

pub async fn closes(w: &mut World, _: Args) -> Result<()> {
    if let Some(status) = w.a.online_status() {
        status.set_online(&w.aid, false).await?;
    }
    w.closed = Some(Closed {
        since: now(),
        seen: news(w, 0, Duration::ZERO).await?,
    });
    Ok(())
}

pub async fn comes_back(w: &mut World, _: Args) -> Result<()> {
    w.closed = None;
    Ok(())
}

/// The chat's notification as the service would post it now.
async fn look(w: &World, chat: &str) -> Result<Option<NoticeGroup>> {
    let closed = w.closed.ok_or_else(|| anyhow!("the app is not closed"))?;
    let unread = notices::unread_since(w.a.as_ref(), &w.aid, closed.since).await?;
    Ok(unread.groups.into_iter().find(|g| g.chat_id == chat))
}

pub async fn shows(w: &mut World, a: Args) -> Result<()> {
    let text = plain(a.text(0));
    let chat = w.a_chat(&a.chat(1)?).await?;
    // Counted from the moment the action before it returned.
    let end = w.action_done + a.bound();
    loop {
        // Only news makes it look, as on the phone: a message nobody told
        // of is not found by asking again and again.
        let closed = w.closed.ok_or_else(|| anyhow!("the app is not closed"))?;
        let left = end.saturating_duration_since(Instant::now());
        let seen = news(w, closed.seen, left).await?;
        ensure!(
            seen != closed.seen,
            "nothing told the closed app of {text:?} within {:?}",
            a.bound()
        );
        tokio::time::sleep(SETTLE).await;
        // The count as it was before the look: what comes meanwhile is
        // looked for again.
        let seen = news(w, 0, Duration::ZERO).await?;
        w.closed = Some(Closed { seen, ..closed });
        let group = look(w, &chat).await?;
        if group.is_some_and(|g| g.notices.iter().any(|n| w.is(&n.text, &text))) {
            println!("      shown after {:.2?}", w.action_done.elapsed());
            return Ok(());
        }
    }
}

pub async fn shows_nothing(w: &mut World, a: Args) -> Result<()> {
    let chat = w.a_chat(&a.chat(0)?).await?;
    crate::eventually!(a.bound(), {
        let group = look(w, &chat).await?;
        ensure!(group.is_none(), "it shows {:?}", group.map(|g| g.notices));
        Ok(())
    })
}

/// Stops the whole process, as a phone in deep sleep does, and lets it go on
/// after `seconds`. B's client sleeps with it.
pub async fn sleeps(_: &mut World, a: Args) -> Result<()> {
    let seconds = u64::try_from(a.n(0)?).context("seconds")?;
    let me = std::process::id();
    let start = Instant::now();
    Command::new("sh")
        .args(["-c", &format!("sleep {seconds}; kill -CONT {me}")])
        .spawn()
        .context("the alarm")?;
    let stopped = Command::new("sh")
        .args(["-c", &format!("kill -STOP {me}")])
        .status()
        .context("stopping")?;
    ensure!(stopped.success(), "the process did not stop");
    // The stop takes effect a moment after the signal is sent.
    tokio::time::sleep(Duration::from_millis(200)).await;
    ensure!(
        start.elapsed() + Duration::from_secs(1) >= Duration::from_secs(seconds),
        "the process slept only {:?}",
        start.elapsed()
    );
    Ok(())
}
