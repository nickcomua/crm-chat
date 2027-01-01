//! Which of A's contacts are on the network (`matchContacts`,
//! `scenarios/match-contacts.feature`). B's number is the test
//! configuration's `phones.b`, else the one B's own account shows; the other
//! numbers are made up.

use anyhow::{anyhow, ensure, Context as _, Result};
use crm_chat_core::{Contact, ContactMatch};

use super::Args;
use crate::world::World;

fn digits(phone: &str) -> String {
    phone.chars().filter(char::is_ascii_digit).collect()
}

/// B's phone number. Never in an error: it is a real one.
pub async fn b_phone(w: &World) -> Result<String> {
    if let Some(phone) = w.run.config.phones.get("b") {
        return Ok(phone.clone());
    }
    let user = super::people::known_b(w).await?.user;
    let other = &w.b_other;
    let people = other
        .network
        .people()
        .ok_or_else(|| anyhow!("phones.b (B's number) is not configured"))?;
    let own = people
        .person(&other.id, &user)
        .await
        .context("B's own account does not show who it is")?;
    own.phones
        .into_iter()
        .next()
        .ok_or_else(|| anyhow!("B's account shows no number, and phones.b is not configured"))
}

pub async fn a_has_contacts(w: &mut World, a: Args) -> Result<()> {
    let b_phone = b_phone(w).await?;
    w.contacts = vec![
        Contact {
            name: a.text(0).to_owned(),
            phones: vec![b_phone],
            user: String::new(),
        },
        Contact {
            name: a.text(1).to_owned(),
            phones: vec![a.text(2).to_owned()],
            user: String::new(),
        },
    ];
    w.contact_matches = None;
    Ok(())
}

/// The person switched it on: the network is asked once, as the app asks.
pub async fn a_lets_network_look(w: &mut World, _: Args) -> Result<()> {
    let matcher =
        w.a.match_contact()
            .ok_or_else(|| anyhow!("the network does not match contacts"))?;
    let found = matcher.match_contacts(&w.aid, &w.contacts).await?;
    w.contact_matches = Some(found);
    Ok(())
}

/// What the network found of the contact named `name`.
fn finds<'a>(w: &'a World, name: &str) -> Result<Vec<&'a ContactMatch>> {
    let contact = w
        .contacts
        .iter()
        .find(|contact| contact.name == name)
        .ok_or_else(|| anyhow!("A has no contact {name:?}"))?;
    let found = w
        .contact_matches
        .as_ref()
        .ok_or_else(|| anyhow!("the network was not asked about the contacts"))?;
    Ok(found
        .iter()
        .filter(|m| contact.phones.iter().any(|p| digits(p) == digits(&m.by)))
        .collect())
}

pub async fn found_as_b(w: &mut World, a: Args) -> Result<()> {
    let found = finds(w, a.text(0))?;
    let b = super::people::known_b(w).await?.user;
    ensure!(
        found.iter().any(|m| m.person.user == b),
        "{:?} is found as {} people, B not among them",
        a.text(0),
        found.len()
    );
    Ok(())
}

pub async fn not_found(w: &mut World, a: Args) -> Result<()> {
    let found = finds(w, a.text(0))?;
    ensure!(
        found.is_empty(),
        "{:?} is found as {:?}",
        a.text(0),
        found.iter().map(|m| &m.person.name).collect::<Vec<_>>()
    );
    Ok(())
}
