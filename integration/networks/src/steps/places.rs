//! Locations, live locations and contacts, both ways. Points are made up;
//! a point is known again by where it is, since the scenario began.

use anyhow::{anyhow, bail, ensure, Result};
use crm_chat_core::{Contact, Degrees, LivePoint, Location, Message, NewLocation, SendOptions};
use crm_chat_network::{Contacts, LiveLocations, Locations, Network};

use super::Args;
use crate::eventually;
use crate::sentence::{ChatRef, Side};
use crate::world::World;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    Point,
    Named,
    Live,
}

/// How far a network may round a point off, in degrees (about 10 m).
const CLOSE: f64 = 1e-4;

/// "10.2500, 20.5000".
fn point(text: &str) -> Result<(f64, f64)> {
    let (latitude, longitude) = text
        .split_once(',')
        .ok_or_else(|| anyhow!("not a point: {text:?}"))?;
    Ok((latitude.trim().parse()?, longitude.trim().parse()?))
}

fn live_point(text: &str) -> Result<LivePoint> {
    let (latitude, longitude) = point(text)?;
    Ok(LivePoint {
        latitude: Degrees(latitude),
        longitude: Degrees(longitude),
        ..LivePoint::default()
    })
}

fn is_at(location: &Location, (latitude, longitude): (f64, f64)) -> bool {
    (location.latitude.0 - latitude).abs() < CLOSE
        && (location.longitude.0 - longitude).abs() < CLOSE
}

fn locations(network: &dyn Network) -> Result<&dyn Locations> {
    network
        .locations()
        .ok_or_else(|| anyhow!("the network has no locations"))
}

fn live(network: &dyn Network) -> Result<&dyn LiveLocations> {
    network
        .live_locations()
        .ok_or_else(|| anyhow!("the network has no live locations"))
}

fn contacts(network: &dyn Network) -> Result<&dyn Contacts> {
    network
        .contacts()
        .ok_or_else(|| anyhow!("the network has no contacts"))
}

/// The location a step names, with its place's name when `named`; and
/// which of its texts comes next.
fn new_location(w: &World, a: &Args, named: bool) -> Result<(NewLocation, usize)> {
    let at = usize::from(named);
    let (latitude, longitude) = point(a.text(at))?;
    let location = NewLocation {
        latitude: Degrees(latitude),
        longitude: Degrees(longitude),
        title: if named {
            w.tag(a.text(0))
        } else {
            String::new()
        },
        ..NewLocation::default()
    };
    Ok((location, at + 1))
}

pub async fn a_sends(w: &mut World, a: Args, named: bool) -> Result<()> {
    let (location, next) = new_location(w, &a, named)?;
    let chat = w.a_chat(&a.chat(next)?).await?;
    locations(w.a.as_ref())?
        .send_location(&w.aid, &chat, &location, &SendOptions::default())
        .await?;
    Ok(())
}

pub async fn b_sends(w: &mut World, a: Args, named: bool) -> Result<()> {
    let (location, _) = new_location(w, &a, named)?;
    let chat = w.b_chat(&ChatRef::Direct).await?;
    let b = &w.b_other;
    locations(b.network.as_ref())?
        .send_location(&b.id, &chat, &location, &SendOptions::default())
        .await?;
    Ok(())
}

fn seconds(minutes: i64) -> Result<i32> {
    Ok(i32::try_from(minutes * 60)?)
}

pub async fn a_shares(w: &mut World, a: Args) -> Result<()> {
    let chat = w.a_chat(&a.chat(1)?).await?;
    live(w.a.as_ref())?
        .start_live_location(&w.aid, &chat, &live_point(a.text(0))?, seconds(a.n(2)?)?)
        .await?;
    Ok(())
}

pub async fn b_shares(w: &mut World, a: Args) -> Result<()> {
    let chat = w.b_chat(&ChatRef::Direct).await?;
    let b = &w.b_other;
    live(b.network.as_ref())?
        .start_live_location(&b.id, &chat, &live_point(a.text(0))?, seconds(a.n(1)?)?)
        .await?;
    Ok(())
}

/// Moves (`Some`) or stops (`None`) every live location the account
/// shares, as the shells do.
async fn change(network: &dyn Network, id: &str, to: Option<LivePoint>) -> Result<()> {
    let live = live(network)?;
    // Just started, it may still be on its way.
    let shares = eventually!(crate::world::ARRIVAL, {
        let shares = live.live_shares(id).await?;
        ensure!(!shares.is_empty(), "no live location is shared");
        Ok(shares)
    })?;
    for share in shares {
        match &to {
            Some(point) => {
                live.move_live_location(id, &share.chat_id, &share.message_id, point)
                    .await?;
            }
            None => {
                live.stop_live_location(id, &share.chat_id, &share.message_id)
                    .await?;
            }
        }
    }
    Ok(())
}

pub async fn a_moves(w: &mut World, a: Args) -> Result<()> {
    change(w.a.as_ref(), &w.aid, Some(live_point(a.text(0))?)).await
}

pub async fn a_stops(w: &mut World, _: Args) -> Result<()> {
    change(w.a.as_ref(), &w.aid, None).await
}

pub async fn b_moves(w: &mut World, a: Args) -> Result<()> {
    let b = &w.b_other;
    change(b.network.as_ref(), &b.id, Some(live_point(a.text(0))?)).await
}

pub async fn b_stops(w: &mut World, _: Args) -> Result<()> {
    let b = &w.b_other;
    change(b.network.as_ref(), &b.id, None).await
}

fn new_contact(w: &World, a: &Args) -> Contact {
    Contact {
        name: w.tag(a.text(0)),
        phones: vec![a.text(1).to_owned()],
        user: String::new(),
    }
}

pub async fn a_sends_contact(w: &mut World, a: Args) -> Result<()> {
    let chat = w.a_chat(&a.chat(2)?).await?;
    contacts(w.a.as_ref())?
        .send_contact(&w.aid, &chat, &new_contact(w, &a), &SendOptions::default())
        .await?;
    Ok(())
}

pub async fn b_sends_contact(w: &mut World, a: Args) -> Result<()> {
    let chat = w.b_chat(&ChatRef::Direct).await?;
    let b = &w.b_other;
    contacts(b.network.as_ref())?
        .send_contact(&b.id, &chat, &new_contact(w, &a), &SendOptions::default())
        .await?;
    Ok(())
}

/// What `side` received in the chat of A and B since the scenario began,
/// newest first.
async fn received(w: &World, side: Side) -> Result<Vec<Message>> {
    let mut messages = match side {
        Side::A => w.history(&w.a_chat(&ChatRef::Direct).await?).await?,
        Side::B => w.b_messages(&ChatRef::Direct).await?,
    };
    messages.retain(|m| !m.outgoing && m.date >= w.started);
    messages.reverse();
    Ok(messages)
}

pub async fn sees(w: &mut World, a: Args, side: Side, sort: Sort) -> Result<()> {
    let named = sort == Sort::Named;
    let at = point(a.text(usize::from(named)))?;
    eventually!(a.bound(), {
        let places: Vec<Location> = received(w, side)
            .await?
            .into_iter()
            .filter_map(|m| m.location)
            .filter(|place| place.live.is_some() == (sort == Sort::Live))
            .collect();
        let found = places.iter().find(|place| is_at(place, at));
        let Some(found) = found else {
            bail!("{side:?} has these places: {places:?}");
        };
        if named {
            ensure!(
                w.is(&found.title, a.text(0)),
                "it is called {:?}",
                found.title
            );
        }
        Ok(())
    })
}

pub async fn sees_ended(w: &mut World, a: Args, side: Side) -> Result<()> {
    eventually!(a.bound(), {
        let live = received(w, side)
            .await?
            .into_iter()
            .find_map(|m| m.location.and_then(|place| place.live))
            .ok_or_else(|| anyhow!("{side:?} received no live location"))?;
        let over = live.stopped || (live.until > 0 && live.until <= crate::world::unix_now());
        ensure!(over, "it goes on: {live:?}");
        Ok(())
    })
}

pub async fn sees_contact(w: &mut World, a: Args, side: Side) -> Result<()> {
    let digits = |phone: &str| -> String { phone.chars().filter(char::is_ascii_digit).collect() };
    eventually!(a.bound(), {
        let all: Vec<Contact> = received(w, side)
            .await?
            .into_iter()
            .flat_map(|m| m.contacts)
            .collect();
        let found = all.iter().any(|contact| {
            w.is(&contact.name, a.text(0))
                && contact
                    .phones
                    .iter()
                    .any(|phone| digits(phone) == digits(a.text(1)))
        });
        ensure!(found, "{side:?} has {} other contacts", all.len());
        Ok(())
    })
}

pub async fn shares_nothing(w: &mut World, a: Args) -> Result<()> {
    eventually!(a.bound(), {
        let shares = live(w.a.as_ref())?.live_shares(&w.aid).await?;
        ensure!(shares.is_empty(), "A still shares {}", shares.len());
        Ok(())
    })
}
