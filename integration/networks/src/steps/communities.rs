//! Groups kept together (`scenarios/communities.feature`).

use anyhow::{anyhow, ensure, Context as _, Result};
use crm_chat_core::{Community, CommunityPlace, Joined};
use crm_chat_network::{Communities, Network};

use super::Args;
use crate::eventually;
use crate::groups::{title_for, Made};
use crate::sentence::ChatRef;
use crate::world::World;

fn communities(network: &dyn Network) -> Result<&dyn Communities> {
    network
        .communities()
        .ok_or_else(|| anyhow!("the network has no communities"))
}

async fn chat(w: &World, group: &str) -> Result<String> {
    w.a_chat(&ChatRef::Group(group.to_owned())).await
}

async fn place(w: &World, group: &str) -> Result<CommunityPlace> {
    let chat = chat(w, group).await?;
    Ok(communities(w.a.as_ref())?
        .community_of(&w.aid, &chat)
        .await?)
}

async fn community(w: &World, group: &str) -> Result<Community> {
    let place = place(w, group).await?;
    place
        .community
        .ok_or_else(|| anyhow!("{group:?} is in no community"))
}

/// The title of a group the scenario makes, for the run to take down.
fn made_title(w: &World, alias: &str) -> String {
    title_for(alias, w.tag("").trim_start_matches(" ·"))
}

pub async fn makes(w: &mut World, a: Args) -> Result<()> {
    let chat = chat(w, a.text(1)).await?;
    communities(w.a.as_ref())?
        .make_community(&w.aid, &chat, &w.tag(a.text(0)), "Made by a test")
        .await?;
    Ok(())
}

pub async fn is_in(w: &mut World, a: Args) -> Result<()> {
    eventually!(a.bound(), {
        let found = community(w, a.text(0)).await?;
        ensure!(
            found.title == w.tag(a.text(1)),
            "its community is {:?}",
            found.title
        );
        ensure!(
            found.groups.iter().any(|group| group.announcements),
            "it has no group for announcements"
        );
        Ok(())
    })
}

pub async fn is_alone(w: &mut World, a: Args) -> Result<()> {
    eventually!(a.bound(), {
        let place = place(w, a.text(0)).await?;
        ensure!(
            place.community.is_none(),
            "it is in {:?}",
            place.community.map(|one| one.title)
        );
        Ok(())
    })
}

pub async fn makes_group(w: &mut World, a: Args) -> Result<()> {
    let beside = chat(w, a.text(1)).await?;
    let title = made_title(w, a.text(0));
    let made = communities(w.a.as_ref())?
        .make_community_group(&w.aid, &beside, &title)
        .await?;
    w.run.groups.note(
        a.text(0),
        Made {
            title,
            a_chat: made.id,
            of_b: false,
        },
    );
    Ok(())
}

pub async fn has_group(w: &mut World, a: Args) -> Result<()> {
    let wanted = w.alias(a.text(1));
    eventually!(a.bound(), {
        let found = community(w, a.text(0)).await?;
        let group = found.groups.iter().find(|group| group.title == wanted);
        let group = group.ok_or_else(|| anyhow!("it has {:?}", found.groups))?;
        ensure!(group.joined, "A is not in it");
        Ok(())
    })
}

pub async fn takes_out(w: &mut World, a: Args) -> Result<()> {
    let chat = chat(w, a.text(0)).await?;
    communities(w.a.as_ref())?
        .take_out_of_community(&w.aid, &chat)
        .await?;
    Ok(())
}

pub async fn puts_in(w: &mut World, a: Args) -> Result<()> {
    let title = w.tag(a.text(1));
    let place = place(w, a.text(0)).await?;
    let own = place.own.into_iter().find(|one| one.title == title);
    let own = own.ok_or_else(|| anyhow!("A cannot put it into {title:?}"))?;
    let chat = chat(w, a.text(0)).await?;
    communities(w.a.as_ref())?
        .put_in_community(&w.aid, &chat, &own.id)
        .await?;
    Ok(())
}

pub async fn ends(w: &mut World, a: Args) -> Result<()> {
    let chat = chat(w, a.text(0)).await?;
    communities(w.a.as_ref())?
        .end_community(&w.aid, &chat)
        .await?;
    Ok(())
}

pub async fn b_has(w: &mut World, a: Args) -> Result<()> {
    let run = w.run.clone();
    run.groups.ensure_of_b(&run, a.text(1)).await?;
    let hall = w.b_chat(&ChatRef::Group(a.text(1).to_owned())).await?;
    let b = communities(w.b_other.network.as_ref())?;
    let id = &w.b_other.id;
    b.make_community(id, &hall, &w.tag(a.text(0)), "Made by a test")
        .await
        .context("B making the community")?;
    let title = made_title(w, a.text(2));
    b.make_community_group(id, &hall, &title)
        .await
        .context("B making a group in it")?;
    w.run.groups.note(
        a.text(2),
        Made {
            title,
            a_chat: String::new(),
            of_b: true,
        },
    );
    Ok(())
}

pub async fn joins(w: &mut World, a: Args) -> Result<()> {
    let wanted = w.alias(a.text(0));
    let found = community(w, a.text(1)).await?;
    let group = found.groups.iter().find(|group| group.title == wanted);
    let group = group.ok_or_else(|| anyhow!("it has {:?}", found.groups))?;
    ensure!(!group.joined, "A is in it already");
    let beside = chat(w, a.text(1)).await?;
    let joined = communities(w.a.as_ref())?
        .join_community_group(&w.aid, &beside, &group.id)
        .await?;
    ensure!(
        matches!(joined, Joined::Joined { .. }),
        "A has to be let in first"
    );
    Ok(())
}

pub async fn b_ends(w: &mut World, a: Args) -> Result<()> {
    let hall = w.b_chat(&ChatRef::Group(a.text(0).to_owned())).await?;
    communities(w.b_other.network.as_ref())?
        .end_community(&w.b_other.id, &hall)
        .await?;
    Ok(())
}
