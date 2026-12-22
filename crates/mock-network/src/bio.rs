//! Bios on the mock: A's own (`ownBio`), as Telegram has one (one line of
//! at most [`RULE`]'s characters), what B and C write as theirs, and what a
//! group or channel says about itself.
//!
//! They are kept in the world (`stories.rs`, `Social::bios`: a user's under
//! `a`), over the ones [`DIRECTORY`](crate::people::DIRECTORY) starts with.
//! A peer (B, C) writes over the control port:
//!
//! | op | body | answers |
//! |---|---|---|
//! | `set_bio` | `{text}` (any length and lines, as other networks allow) | the bio before |
//! | `set_description` | `{chat, text}` | the description before |
//!
//! `/world/refuse` with `bio` has the network say no to A's next change.

use async_trait::async_trait;
use crm_chat_core::{BioRule, BioText, ChatKind};
use crm_chat_network::{Error, OwnBio, Result};
use serde_json::{json, Value};

use crate::control::place;
use crate::world::{State, A};
use crate::{MockNetwork, MockPeer};

/// What the mock takes as A's bio: Telegram's rule without Premium.
pub const RULE: BioRule = BioRule::line(70);

impl State {
    /// What `user` says about themself.
    pub(crate) fn bio_of(&self, user: &str) -> String {
        match self.world.social.bios.get(user) {
            Some(bio) => bio.clone(),
            None => crate::people::first_bio(user).to_owned(),
        }
    }

    fn set_bio(&mut self, user: &str, text: &str) {
        self.world
            .social
            .bios
            .insert(user.to_owned(), text.to_owned());
    }
}

#[async_trait]
impl OwnBio for MockNetwork {
    async fn own_bio(&self, id: &str) -> Result<BioText> {
        self.read(|state| {
            Self::signed_in(state, id)?;
            Ok(RULE.with(state.bio_of(A)))
        })
    }

    async fn set_own_bio(&self, id: &str, text: &str) -> Result<BioText> {
        self.write(|state| {
            Self::signed_in(state, id)?;
            state.refuse("bio")?;
            let text = RULE.take(text).map_err(Error::new)?;
            state.set_bio(A, &text);
            Ok(RULE.with(text))
        })
    }
}

impl MockNetwork {
    /// A changes what a group says about itself; a channel's is its
    /// owner's to change, and a private chat has none.
    pub(crate) fn describe(&self, id: &str, chat_id: &str, text: &str) -> Result<()> {
        let (key, _) = self.chat(id, chat_id)?;
        self.write(|state| {
            let chat = state.chat_mut(&key)?;
            match chat.kind {
                ChatKind::Dialog => Err(Error::new("A private chat has no description")),
                ChatKind::Channel if chat.owner != A => Err(Error::new(
                    "Only the channel's admins may change its description",
                )),
                _ => {
                    chat.description = text.trim().to_owned();
                    Ok(())
                }
            }
        })
    }
}

/// The peer side's operations (see the module's table); `None` for any
/// other.
pub(crate) fn peer_op(peer: &MockPeer, op: &str, body: &Value) -> Option<Result<Value>> {
    if !matches!(op, "set_bio" | "set_description") {
        return None;
    }
    let text = body.get("text").and_then(Value::as_str).unwrap_or_default();
    Some(if op == "set_bio" {
        peer.network.write(|state| {
            let before = state.bio_of(peer.user());
            state.set_bio(peer.user(), text);
            Ok(json!(before))
        })
    } else {
        place(body, "chat").and_then(|at| {
            peer.network.write(|state| {
                let (key, _) = peer.resolve(state, &at)?;
                let chat = state.chat_mut(&key)?;
                Ok(json!(std::mem::replace(
                    &mut chat.description,
                    text.to_owned()
                )))
            })
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crm_chat_network::{Network, People, Profiles};

    async fn online(name: &str) -> (MockNetwork, std::path::PathBuf) {
        let root =
            std::env::temp_dir().join(format!("crm-chat-mock-bio-{name}-{}", std::process::id()));
        let network = MockNetwork::new(root.clone());
        network.restore().await.expect("restored");
        (network, root)
    }

    #[tokio::test]
    async fn a_changes_their_bio_and_b_sees_it() {
        let (network, root) = online("own").await;
        let own = network.bio().expect("ownBio");
        assert_eq!(own.own_bio(A).await.expect("a bio"), RULE.with(""));
        let set = own.set_own_bio(A, " Tea\nand maps ").await.expect("set");
        assert_eq!(set.text, "Tea and maps");
        assert_eq!(own.own_bio(A).await.expect("a bio"), set);
        let b = network.peer_b();
        let seen = crate::people::peer_op(&b, "person", &json!({}))
            .expect("an op")
            .expect("a person");
        assert_eq!(seen["bio"], "Tea and maps");
        // Too long, and refused by the network: the old one stays.
        let long = own.set_own_bio(A, &"a".repeat(71)).await;
        assert!(long.is_err_and(|error| error.to_string().contains("70 fit")));
        network
            .write(|state| {
                state.rt.refused.push_back(("bio".into(), "Not now".into()));
                Ok::<_, Error>(())
            })
            .expect("set to refuse");
        let refused = own.set_own_bio(A, "Coffee").await;
        assert_eq!(refused.expect_err("refused").to_string(), "Not now");
        assert_eq!(own.own_bio(A).await.expect("a bio"), set);
        // And none again.
        assert_eq!(own.set_own_bio(A, "").await.expect("gone").text, "");
        let _ = std::fs::remove_dir_all(root);
    }

    #[tokio::test]
    async fn bs_bio_and_a_groups_description_change() {
        let (network, root) = online("theirs").await;
        let b = network.peer_b();
        let before = peer_op(&b, "set_bio", &json!({"text": "One\nTwo 🌱"}))
            .expect("an op")
            .expect("set");
        assert_eq!(before, "The other person");
        assert_eq!(
            network.person(A, "b").await.expect("a person").bio,
            "One\nTwo 🌱"
        );
        // The private chat's profile has the same one.
        let profile = network.chat_profile(A, "a:b").await.expect("a profile");
        assert_eq!(profile.bio, "One\nTwo 🌱");
        let made = crm_chat_network::GroupAdmin::create_group(
            &network,
            A,
            "Described",
            &["user:b".into()],
        )
        .await
        .expect("a group");
        network
            .set_description(A, &made.id, "What it is for")
            .await
            .expect("described");
        assert_eq!(
            network.chat_profile(A, &made.id).await.expect("one").bio,
            "What it is for"
        );
        assert!(network.set_description(A, "a:b", "no").await.is_err());
        assert!(network.set_description(A, "a:ch", "no").await.is_err());
        let _ = std::fs::remove_dir_all(root);
    }
}
