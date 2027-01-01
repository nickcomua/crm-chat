//! The account's settings (`scenarios/settings.feature`): devices, own
//! details, privacy, the blocked, storage and the password's state, through
//! the trait (`crates/network/src/settings.rs`).
//!
//! Nothing here ends a login or changes a password or an e-mail: those
//! calls are not made in this crate at all. What a scenario changes is
//! noted in [`crate::hands::Up`] first; its last step puts it back, or the
//! run does at its end.

use std::time::Instant;

use anyhow::{anyhow, bail, ensure, Context as _, Result};
use crm_chat_core::{
    Audience, Birthday, DetailChange, DetailKey, OwnDetails, PrivacyKey, PrivacyRule,
    PrivacySetting, StorageClear,
};
use crm_chat_network::{AutoDelete, Network, OwnProfile, Privacy, Storage};

use super::Args;
use crate::hands::Up;
use crate::sentence::ChatRef;
use crate::world::{Run, World, POLL};

fn details(network: &dyn Network) -> Result<&dyn OwnProfile> {
    network
        .own_profile()
        .ok_or_else(|| anyhow!("the network has no ownDetails"))
}

fn privacy(network: &dyn Network) -> Result<&dyn Privacy> {
    network
        .privacy_rules()
        .ok_or_else(|| anyhow!("the network has no privacy"))
}

fn storage(network: &dyn Network) -> Result<&dyn Storage> {
    network
        .storage_use()
        .ok_or_else(|| anyhow!("the network has no storage"))
}

pub async fn this_device(w: &mut World, _: Args) -> Result<()> {
    let list =
        w.a.device_list()
            .ok_or_else(|| anyhow!("the network has no devices"))?
            .devices(&w.aid)
            .await?;
    let first = list.devices.first().context("the list is empty")?;
    ensure!(
        first.current && !first.can_end,
        "the first of {} devices is not this app",
        list.devices.len()
    );
    ensure!(
        list.devices.iter().filter(|device| device.current).count() == 1,
        "more than one device is this app"
    );
    Ok(())
}

/// A's details as they are, noted once a run before the first change.
async fn note_details(w: &World) -> Result<OwnDetails> {
    let now = details(w.a.as_ref())?.own_details(&w.aid).await?;
    w.run
        .up
        .lock()
        .await
        .a_details
        .get_or_insert_with(|| now.clone());
    Ok(now)
}

/// As the last name, or after the only one.
pub async fn adds_name(w: &mut World, a: Args) -> Result<()> {
    let now = note_details(w).await?;
    let change = if now.can.contains(&DetailKey::LastName) {
        DetailChange::Name {
            name: now.name,
            last_name: a.text(0).into(),
        }
    } else {
        DetailChange::Name {
            name: format!("{} {}", now.name, a.text(0)),
            last_name: String::new(),
        }
    };
    let after = details(w.a.as_ref())?
        .change_details(&w.aid, change)
        .await?;
    ensure!(
        after.last_name == a.text(0) || after.name.ends_with(a.text(0)),
        "the name reads {:?} {:?}",
        after.name,
        after.last_name
    );
    Ok(())
}

/// A's name as B sees it holds `part`, or does not.
pub async fn seen_name(w: &mut World, a: Args, holds: bool) -> Result<()> {
    let deadline = Instant::now() + a.bound();
    let other = &w.b_other;
    let direct = w.b_chat(&ChatRef::Direct).await?;
    let people = other
        .network
        .people()
        .ok_or_else(|| anyhow!("B's network has no people"))?;
    loop {
        let name = people
            .person_of_chat(&other.id, &direct)
            .await?
            .context("B's network does not say who A is")?
            .name;
        if name.contains(a.text(0)) == holds {
            return Ok(());
        }
        // A name B gave A themself hides A's own.
        ensure!(
            Instant::now() < deadline,
            "A's name at B still reads {name:?}"
        );
        tokio::time::sleep(POLL).await;
    }
}

const LEAP_DAY: Birthday = Birthday {
    day: 29,
    month: 2,
    year: None,
};

pub async fn birthday(w: &mut World, _: Args) -> Result<()> {
    note_details(w).await?;
    details(w.a.as_ref())?
        .change_details(
            &w.aid,
            DetailChange::Birthday {
                birthday: Some(LEAP_DAY),
            },
        )
        .await?;
    Ok(())
}

pub async fn birthday_is(w: &mut World, _: Args) -> Result<()> {
    let now = details(w.a.as_ref())?.own_details(&w.aid).await?.birthday;
    ensure!(now == Some(LEAP_DAY), "A's birthday is {now:?}");
    Ok(())
}

/// Puts back A's name and birthday where they changed.
async fn put_details_back(network: &dyn Network, id: &str, before: &OwnDetails) -> Result<()> {
    let own = details(network)?;
    let now = own.own_details(id).await?;
    if (&now.name, &now.last_name) != (&before.name, &before.last_name) {
        let change = DetailChange::Name {
            name: before.name.clone(),
            last_name: before.last_name.clone(),
        };
        own.change_details(id, change).await?;
    }
    if now.birthday != before.birthday {
        let change = DetailChange::Birthday {
            birthday: before.birthday,
        };
        own.change_details(id, change).await?;
    }
    Ok(())
}

pub async fn details_back(w: &mut World, _: Args) -> Result<()> {
    let before = w.run.up.lock().await.a_details.clone();
    let before = before.context("A's details were not changed")?;
    put_details_back(w.a.as_ref(), &w.aid, &before).await?;
    w.run.up.lock().await.a_details = None;
    Ok(())
}

fn rule_of(setting: &PrivacySetting) -> PrivacyRule {
    let users =
        |people: &[crm_chat_core::Named]| people.iter().map(|named| named.user.clone()).collect();
    PrivacyRule {
        audience: setting.audience,
        always: users(&setting.always),
        never: users(&setting.never),
    }
}

/// Changes who sees A's bio, noting the setting before the first change.
async fn set_bio_rule(w: &World, rule: PrivacyRule) -> Result<()> {
    let settings = privacy(w.a.as_ref())?;
    if w.run.up.lock().await.a_privacy.is_none() {
        let now = settings
            .privacy(&w.aid)
            .await?
            .into_iter()
            .find(|setting| setting.key == PrivacyKey::Bio)
            .context("the network has no setting for the bio")?;
        w.run.up.lock().await.a_privacy = Some(now);
    }
    let set = settings
        .set_privacy(&w.aid, PrivacyKey::Bio, rule.clone())
        .await?;
    ensure!(
        rule_of(&set) == rule,
        "the setting reads {:?}, with {} let and {} not",
        set.audience,
        set.always.len(),
        set.never.len()
    );
    Ok(())
}

pub async fn nobody_sees_bio(w: &mut World, _: Args) -> Result<()> {
    set_bio_rule(
        w,
        PrivacyRule {
            audience: Audience::Nobody,
            always: Vec::new(),
            never: Vec::new(),
        },
    )
    .await
}

pub async fn b_always_sees_bio(w: &mut World, _: Args) -> Result<()> {
    let b = super::people::known_b(w).await?.user;
    set_bio_rule(
        w,
        PrivacyRule {
            audience: Audience::Nobody,
            always: vec![b],
            never: Vec::new(),
        },
    )
    .await
}

pub(super) async fn put_privacy_back(
    network: &dyn Network,
    id: &str,
    before: &PrivacySetting,
) -> Result<()> {
    privacy(network)?
        .set_privacy(id, before.key, rule_of(before))
        .await?;
    Ok(())
}

pub async fn privacy_back(w: &mut World, _: Args) -> Result<()> {
    let before = w.run.up.lock().await.a_privacy.clone();
    let before = before.context("A's privacy was not changed")?;
    put_privacy_back(w.a.as_ref(), &w.aid, &before).await?;
    w.run.up.lock().await.a_privacy = None;
    Ok(())
}

fn new_chats(network: &dyn Network) -> Result<&dyn AutoDelete> {
    network
        .auto_delete()
        .filter(|auto| auto.new_chats())
        .ok_or_else(|| anyhow!("the network has no newChatTimer"))
}

async fn set_new_chats(network: &dyn Network, id: &str, seconds: i32) -> Result<()> {
    let set = new_chats(network)?.set_new_chat_timer(id, seconds).await?;
    ensure!(set == seconds, "the timer is {set}, not {seconds}");
    let now = new_chats(network)?.new_chat_timer(id).await?;
    ensure!(now == seconds, "the timer reads {now}, not {seconds}");
    Ok(())
}

pub async fn new_chats_delete(w: &mut World, _: Args) -> Result<()> {
    let before = new_chats(w.a.as_ref())?.new_chat_timer(&w.aid).await?;
    w.run.up.lock().await.a_new_chats.get_or_insert(before);
    set_new_chats(w.a.as_ref(), &w.aid, 86_400).await
}

pub async fn new_chats_back(w: &mut World, _: Args) -> Result<()> {
    let before = w.run.up.lock().await.a_new_chats;
    let before = before.context("A's timer for new chats was not changed")?;
    set_new_chats(w.a.as_ref(), &w.aid, before).await?;
    w.run.up.lock().await.a_new_chats = None;
    Ok(())
}

/// Puts back what a failed scenario left changed.
pub async fn put_back(run: &Run, up: &mut Up, stayed: &mut Vec<(String, String)>) {
    if let Some(before) = up.b_privacy.take() {
        println!("  putting back who may add B to groups");
        let b = &run.b;
        if let Err(error) = put_privacy_back(b.network.as_ref(), &b.id, &before).await {
            stayed.push(("who may add B to groups".into(), format!("{error:#}")));
        }
    }
    super::live_online::put_back(run, up, stayed).await;
    let (details, privacy) = (up.a_details.take(), up.a_privacy.take());
    let new_chats = up.a_new_chats.take();
    if details.is_none() && privacy.is_none() && new_chats.is_none() {
        return;
    }
    let _ = run.a.restore().await;
    crate::world::ready(run.a.as_ref(), &run.a_id, run.connect).await;
    if let Some(before) = details {
        println!("  putting back A's name and birthday");
        if let Err(error) = put_details_back(run.a.as_ref(), &run.a_id, &before).await {
            stayed.push(("A's name or birthday".into(), format!("{error:#}")));
        }
    }
    if let Some(before) = privacy {
        println!("  putting back who sees A's bio");
        if let Err(error) = put_privacy_back(run.a.as_ref(), &run.a_id, &before).await {
            stayed.push(("who sees A's bio".into(), format!("{error:#}")));
        }
    }
    if let Some(before) = new_chats {
        println!("  putting back the timer of A's new chats");
        if let Err(error) = set_new_chats(run.a.as_ref(), &run.a_id, before).await {
            stayed.push(("the timer of A's new chats".into(), format!("{error:#}")));
        }
    }
}

/// Whether the list of the blocked names B, looked through to its end.
async fn blocks_b(w: &World) -> Result<bool> {
    let b = super::people::known_b(w).await?.user;
    let list =
        w.a.blocked_list()
            .ok_or_else(|| anyhow!("the network has no blockedList"))?;
    let mut from = None;
    // No test account blocks thousands.
    for _ in 0..50 {
        let page = list.blocked(&w.aid, from.as_deref()).await?;
        if page.blocked.iter().any(|named| named.user == b) {
            return Ok(true);
        }
        match page.next {
            Some(next) => from = Some(next),
            None => return Ok(false),
        }
    }
    bail!("the list of the blocked has no end")
}

pub async fn blocked_names_b(w: &mut World, a: Args, names: bool) -> Result<()> {
    let deadline = Instant::now() + a.bound();
    while blocks_b(w).await? != names {
        ensure!(
            Instant::now() < deadline,
            "the blocked people {} B",
            if names { "do not name" } else { "still name" }
        );
        tokio::time::sleep(POLL).await;
    }
    Ok(())
}

pub async fn unblocks_from_list(w: &mut World, _: Args) -> Result<()> {
    let b = super::people::known_b(w).await?.user;
    w.a.blocked_list()
        .ok_or_else(|| anyhow!("the network has no blockedList"))?
        .unblock(&w.aid, &b)
        .await?;
    w.b_person = None;
    Ok(())
}

pub async fn clears_chat(w: &mut World, _: Args) -> Result<()> {
    let chat = w.a_chat(&ChatRef::Direct).await?;
    let clear = StorageClear {
        chats: vec![chat],
        ..StorageClear::default()
    };
    storage(w.a.as_ref())?.clear_storage(&w.aid, &clear).await?;
    Ok(())
}

pub async fn clears_all(w: &mut World, _: Args) -> Result<()> {
    storage(w.a.as_ref())?
        .clear_storage(&w.aid, &StorageClear::default())
        .await?;
    Ok(())
}

pub async fn chat_takes_nothing(w: &mut World, _: Args) -> Result<()> {
    let chat = w.a_chat(&ChatRef::Direct).await?;
    let use_now = storage(w.a.as_ref())?.storage(&w.aid).await?;
    let left = use_now.chats.iter().find(|part| part.chat_id == chat);
    ensure!(
        left.is_none(),
        "the chat still takes {} bytes in {} files",
        left.map_or(0, |part| part.size),
        left.map_or(0, |part| part.count)
    );
    Ok(())
}

/// Only read: no test changes a password on a real account.
pub async fn told_password(w: &mut World, _: Args) -> Result<()> {
    w.a.account_password()
        .ok_or_else(|| anyhow!("the network has no accountPassword"))?
        .password_state(&w.aid)
        .await?;
    Ok(())
}
