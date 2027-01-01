//! People, Delete chat, answering message requests and making groups
//! (`scenarios/people.feature`, `delete-chat.feature`, and lines of
//! `requests.feature` and `groups.feature`), through the trait.
//!
//! B is the stranger here (`B is a stranger to A`): A finds them by the
//! name A's account shows (`names.third`), and the stranger finds A by
//! `names.a`. Every change a scenario makes it also undoes.

use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, ensure, Context as _, Result};
use crm_chat_core::{ChatKind, Person, PersonAction, Relation, Role, SendOptions};
use crm_chat_network::{Network, People};

use super::Args;
use crate::sentence::ChatRef;
use crate::world::{peer, World, QUIET};
use crate::{check, eventually};

/// How long [`b_is`] waits before it looks again.
const BETWEEN_LOOKS: Duration = Duration::from_secs(3);

fn people(network: &dyn Network) -> Result<&dyn People> {
    network
        .people()
        .ok_or_else(|| anyhow!("the network has no people"))
}

/// B's name as A's account shows it: what A looks for.
fn b_name(w: &World) -> Result<String> {
    let name = w.b_name().to_owned();
    ensure!(
        !name.is_empty(),
        "the test configuration gives no name of B (names.b, or names.third for the stranger)"
    );
    Ok(name)
}

/// B as A's account has them from their chat.
pub async fn known_b(w: &World) -> Result<Person> {
    let direct = w.a_chat(&ChatRef::Direct).await?;
    people(w.a.as_ref())?
        .person_of_chat(&w.aid, &direct)
        .await?
        .ok_or_else(|| anyhow!("A's network does not say who the chat with B is with"))
}

/// B as A's account knows them: from their chat, or, a stranger, found,
/// asking, or looked for now.
async fn b_person(w: &mut World) -> Result<Person> {
    if let Some(known) = &w.b_person {
        return Ok(known.clone());
    }
    if !w.stranger {
        let known = known_b(w).await?;
        w.b_person = Some(known.clone());
        return Ok(known);
    }
    let name = b_name(w)?;
    let net = people(w.a.as_ref())?;
    let asking = net.people_asking(&w.aid).await?;
    let found = match asking.into_iter().find(|p| p.name == name) {
        Some(person) => person,
        None => net
            .find_people(&w.aid, &name)
            .await?
            .into_iter()
            .find(|p| p.name == name)
            .ok_or_else(|| anyhow!("the network finds nobody named {name:?}"))?,
    };
    w.b_person = Some(found.clone());
    Ok(found)
}

/// B as A's account shows them now.
async fn b_now(w: &mut World) -> Result<Person> {
    let user = b_person(w).await?.user;
    let now = people(w.a.as_ref())?.person(&w.aid, &user).await?;
    w.b_person = Some(now.clone());
    Ok(now)
}

pub async fn looks_for_b(w: &mut World, _: Args) -> Result<()> {
    let name = b_name(w)?;
    let found = people(w.a.as_ref())?.find_people(&w.aid, &name).await?;
    w.b_person = found.iter().find(|p| p.name == name).cloned();
    w.people_found = Some(found);
    Ok(())
}

/// Looks for B by their phone number, as someone who has it would.
pub async fn looks_for_number(w: &mut World, _: Args) -> Result<()> {
    let phone = super::contacts::b_phone(w).await?;
    let found = people(w.a.as_ref())?.find_people(&w.aid, &phone).await?;
    w.people_found = Some(found);
    Ok(())
}

pub async fn b_found(w: &mut World, _: Args) -> Result<()> {
    let known = match w.stranger {
        true => None,
        false => Some(known_b(w).await?.user),
    };
    let found = w
        .people_found
        .as_ref()
        .ok_or_else(|| anyhow!("A looked for nobody"))?;
    if let Some(user) = known {
        ensure!(
            found.iter().any(|p| p.user == user),
            "B is not among the {} people found",
            found.len()
        );
        return Ok(());
    }
    let name = b_name(w)?;
    ensure!(
        found.iter().any(|p| p.name == name),
        "{name:?} is not among the {} people found: {:?}",
        found.len(),
        found.iter().map(|p| &p.name).collect::<Vec<_>>()
    );
    Ok(())
}

/// A's chat with B made from the people found, then the message sent in
/// it; B's side of that chat becomes B's chat with A.
pub async fn writes_from_found(w: &mut World, a: Args) -> Result<()> {
    let person = w
        .b_person
        .clone()
        .ok_or_else(|| anyhow!("B is not among the people A found"))?;
    let chat = people(w.a.as_ref())?
        .person_chat(&w.aid, &person.user)
        .await?;
    let text = w.tag(a.text(0));
    w.a.send_message(&w.aid, &chat.id, &text, None, &SendOptions::default())
        .await?;
    w.sent_in.insert(a.text(0).to_owned(), ChatRef::Direct);
    // B's side: the chat (or request) with the message in it.
    let other = w.b_other.clone();
    let id = eventually!(crate::world::ARRIVAL, {
        let mut rows = other.network.chat_previews(&other.id).await?;
        if let Some(requests) = other.network.requests() {
            rows.extend(requests.message_requests(&other.id).await?);
        }
        let mut found = None;
        for row in rows.iter().filter(|r| r.kind == ChatKind::Dialog).take(20) {
            let messages = other.network.messages(&other.id, &row.id, None).await?;
            if messages.iter().any(|m| m.text == text) {
                found = Some(row.id.clone());
                break;
            }
        }
        found.ok_or_else(|| anyhow!("B has no chat with {text:?} yet"))
    })?;
    let mut with_direct = other;
    with_direct.direct = Some(id);
    w.b = Arc::new(peer("B (stranger)", &with_direct, ""));
    w.b_other = with_direct;
    w.start_b_pump();
    Ok(())
}

pub async fn relates(w: &mut World, _: Args, action: PersonAction) -> Result<()> {
    let person = b_now(w).await?;
    ensure!(
        person.actions.contains(&action),
        "A cannot {action:?} B now: B is {:?}, the actions are {:?}",
        person.relation,
        person.actions
    );
    if action == PersonAction::Block && person.relation == Relation::Friend {
        w.was_friend = true;
    }
    let after = people(w.a.as_ref())?
        .relate(&w.aid, &person.user, action, "")
        .await?;
    w.b_person = Some(after);
    if action == PersonAction::Unblock {
        befriend_again(w).await?;
    }
    Ok(())
}

/// Gives back the friendship a block ended (Discord's block does): A asks
/// and B accepts. Without it Discord takes no message between the two, so
/// every later scenario would fail.
pub(crate) async fn befriend_again(w: &mut World) -> Result<()> {
    if !std::mem::take(&mut w.was_friend) {
        return Ok(());
    }
    let mut b = b_now(w).await?;
    if b.actions.contains(&PersonAction::Unblock) {
        b = people(w.a.as_ref())?
            .relate(&w.aid, &b.user, PersonAction::Unblock, "")
            .await?;
    }
    if b.relation == Relation::Friend {
        return Ok(());
    }
    let asked = people(w.a.as_ref())?
        .relate(&w.aid, &b.user, PersonAction::Add, "")
        .await
        .context("A and B are friends no more: asking B again")?;
    w.b_person = Some(asked);
    let other = w.b_other.clone();
    let theirs = people(other.network.as_ref())?;
    let direct = other
        .direct
        .as_deref()
        .ok_or_else(|| anyhow!("B's chat with A is not known"))?;
    eventually!(crate::world::ARRIVAL, {
        let a = theirs
            .person_of_chat(&other.id, direct)
            .await?
            .ok_or_else(|| anyhow!("B's network does not say who the chat with A is with"))?;
        ensure!(
            a.actions.contains(&PersonAction::Accept),
            "A is {:?} to B",
            a.relation
        );
        theirs
            .relate(&other.id, &a.user, PersonAction::Accept, "")
            .await?;
        Ok(())
    })?;
    eventually!(crate::world::ARRIVAL, {
        let now = b_now(w).await?;
        ensure!(
            now.relation == Relation::Friend,
            "B is {:?} to A, not a friend again",
            now.relation
        );
        Ok(())
    })
}

/// A as B's account knows them.
async fn a_as_b_sees(w: &World) -> Result<Person> {
    let net = people(w.b_other.network.as_ref())?;
    let name = w
        .run
        .config
        .names
        .get("a")
        .cloned()
        .ok_or_else(|| anyhow!("the test configuration gives no name of A (names.a)"))?;
    if let Some(person) = net
        .people_asking(&w.b_other.id)
        .await?
        .into_iter()
        .find(|p| p.name == name)
    {
        return Ok(person);
    }
    net.find_people(&w.b_other.id, &name)
        .await?
        .into_iter()
        .find(|p| p.name == name)
        .ok_or_else(|| anyhow!("B's network finds nobody named {name:?}"))
}

pub async fn b_relates(w: &mut World, _: Args, action: PersonAction) -> Result<()> {
    let a_person = a_as_b_sees(w).await?;
    ensure!(
        a_person.actions.contains(&action),
        "B cannot {action:?} A now: A is {:?} to B",
        a_person.relation
    );
    people(w.b_other.network.as_ref())?
        .relate(&w.b_other.id, &a_person.user, action, "")
        .await?;
    // A's view of B changes with it.
    w.b_person = None;
    Ok(())
}

/// B is (or is not) in this relation to A, as A's account shows B.
/// Every look may be a request to the network, so they are few: every
/// [`BETWEEN_LOOKS`] until it is so, and for a negative one once more after
/// [`QUIET`].
pub async fn b_is(w: &mut World, a: Args, relation: Relation, present: bool) -> Result<()> {
    let deadline = Instant::now() + a.bound();
    loop {
        let now = b_now(w).await.map(|b| b.relation);
        match now {
            Ok(now) if (now == relation) == present => break,
            Ok(now) if Instant::now() >= deadline => bail!("B is {now:?} to A"),
            Err(error) if Instant::now() >= deadline => return Err(error),
            _ => tokio::time::sleep(BETWEEN_LOOKS).await,
        }
    }
    if !present {
        tokio::time::sleep(QUIET).await;
        let now = b_now(w).await?.relation;
        ensure!(now != relation, "it held, then B is {now:?} to A");
    }
    Ok(())
}

pub async fn b_asking(w: &mut World, a: Args, present: bool) -> Result<()> {
    let name = b_name(w)?;
    check!(!present, a.bound(), {
        let asking = people(w.a.as_ref())?.people_asking(&w.aid).await?;
        let there = asking
            .iter()
            .any(|p| p.name == name && p.relation == Relation::Asks);
        ensure!(
            there == present,
            "B is {}among the people asking A",
            if there { "" } else { "not " }
        );
        if present {
            w.b_person = asking.into_iter().find(|p| p.name == name);
        }
        Ok(())
    })
}

// Message requests.

pub async fn answers_request(w: &mut World, _: Args, accept: bool) -> Result<()> {
    let requests =
        w.a.requests()
            .ok_or_else(|| anyhow!("the network has no message requests"))?;
    let chat = w.a_chat(&ChatRef::Direct).await?;
    requests.answer_request(&w.aid, &chat, accept).await?;
    Ok(())
}

// Delete chat.

pub async fn deletes_chat(w: &mut World, a: Args, revoke: bool) -> Result<()> {
    let chat = a.chat(0)?;
    let id = w.a_chat(&chat).await?;
    let delete =
        w.a.delete_chats()
            .ok_or_else(|| anyhow!("the network has no deleteChat"))?;
    if revoke {
        let row = w.row_of(&id).await?;
        ensure!(row.can_delete_for_all, "{chat} cannot be deleted for B too");
    }
    delete.delete_chat(&w.aid, &id, revoke).await?;
    w.chat_deleted = true;
    Ok(())
}

pub async fn can_delete_for_both(w: &mut World, a: Args) -> Result<()> {
    let chat = a.chat(0)?;
    eventually!(a.bound(), {
        let row = w.row(&chat).await?;
        ensure!(
            row.can_delete_for_all,
            "the network deletes {chat} for this account only"
        );
        Ok(())
    })
}

// Groups A makes.

/// A makes a group of A and B, titled for the run, which the run takes
/// down at its end unless the scenario left it.
pub async fn makes_group(w: &mut World, a: Args) -> Result<()> {
    let alias = a.text(0).to_owned();
    if !w.online {
        w.come_online(false).await?;
    }
    let admin =
        w.a.group_admin()
            .ok_or_else(|| anyhow!("the network has no groupAdmin"))?;
    let b_admin = w
        .b_other
        .network
        .group_admin()
        .ok_or_else(|| anyhow!("B's network has no groupAdmin"))?;
    let b_user = b_admin
        .own_user_id(&w.b_other.id)
        .await
        .context("B's user id")?;
    let nonce = w.tag("");
    let title = crate::groups::title_for(&alias, nonce.trim_start_matches(" ·"));
    let chat = admin
        .create_group(&w.aid, &title, std::slice::from_ref(&b_user))
        .await
        .with_context(|| format!("making the group {title:?}"))?;
    ensure!(
        chat.kind == ChatKind::Group,
        "making {title:?} answered a {:?}",
        chat.kind
    );
    w.run.groups.note(
        &alias,
        crate::groups::Made {
            title,
            a_chat: chat.id,
            of_b: false,
        },
    );
    w.made_groups.push(alias);
    Ok(())
}

/// B leaves a group the run made; A stays in it.
pub async fn b_leaves_group(w: &mut World, a: Args) -> Result<()> {
    let alias = a.text(0).to_owned();
    ensure!(
        w.run.groups.title(&alias).is_some(),
        "B leaves only a group the run made, not {alias:?}"
    );
    // B hears of the group a moment after A made it.
    let chat = ChatRef::Group(alias);
    let id = eventually!(crate::world::ARRIVAL, { w.b_chat(&chat).await })?;
    let admin = w
        .b_other
        .network
        .group_admin()
        .ok_or_else(|| anyhow!("the network has no groupAdmin"))?;
    admin
        .leave_group(&w.b_other.id, &id)
        .await
        .context("B leaving the group")
}

/// A leaves a group; one the scenario made B leaves too, and the run
/// forgets it.
pub async fn leaves_group(w: &mut World, a: Args) -> Result<()> {
    let alias = a.text(0).to_owned();
    let chat = ChatRef::Group(alias.clone());
    if w.run.network == "signal" && w.made_groups.contains(&alias) {
        // On Signal a group's only admin names another one before leaving.
        let rights = Vec::new();
        super::rooms::set_role(w, &chat, Role::Admin { rights }).await?;
    }
    let id = w.a_chat(&chat).await?;
    let admin =
        w.a.group_admin()
            .ok_or_else(|| anyhow!("the network has no groupAdmin"))?;
    admin.leave_group(&w.aid, &id).await?;
    if w.made_groups.contains(&alias) {
        if let Ok(b_id) = w.b_chat(&chat).await {
            if let Some(b_admin) = w.b_other.network.group_admin() {
                if let Err(error) = b_admin.leave_group(&w.b_other.id, &b_id).await {
                    bail!("B did not leave the made group: {error}");
                }
            }
        }
        w.run.groups.left(&alias);
    }
    Ok(())
}
