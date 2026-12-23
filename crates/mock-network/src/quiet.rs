//! Mutes that end by themselves, and which messages a chat tells of.
//!
//! A mute's end is by the mock's clock, so a scenario may set the clock on
//! to see it. The levels hold for the notices and the pushes alike.

use crm_chat_core::NoticeLevel;
use crm_chat_network::Result;

use crate::format;
use crate::network::MockNetwork;
use crate::world::{ChatData, State, Who, A};

impl State {
    /// Whether the chat's unread messages are to be told of, by its level.
    pub(crate) fn tells(&self, chat: &ChatData, who: Who<'_>) -> bool {
        let level = chat
            .users
            .get(who.user)
            .map_or(NoticeLevel::All, |member| member.notices);
        match level {
            NoticeLevel::All => true,
            NoticeLevel::Mentions => self
                .unread_messages(chat, who, None)
                .any(|m| format::mentions_a(&m.entities)),
            NoticeLevel::Nothing => false,
        }
    }
}

impl MockNetwork {
    pub(crate) fn mute_until(&self, id: &str, chat: &str, muted: bool, until: i32) -> Result<()> {
        let (key, _) = self.chat(id, chat)?;
        self.write(|state| {
            state.set_member(A, &key, |m, _| {
                m.muted = muted;
                m.muted_until = until;
            })
        })
    }

    pub(crate) fn level_of(&self, id: &str, chat: &str) -> Result<NoticeLevel> {
        let (key, _) = self.chat(id, chat)?;
        self.read(|state| {
            let member = state.chat(&key)?.users.get(A);
            Ok(member.map_or(NoticeLevel::All, |member| member.notices))
        })
    }

    pub(crate) fn set_level(&self, id: &str, chat: &str, level: NoticeLevel) -> Result<()> {
        let (key, _) = self.chat(id, chat)?;
        self.write(|state| state.set_member(A, &key, |m, _| m.notices = level))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crm_chat_network::peer::{Conversation, Peer};
    use crm_chat_network::Network;

    async fn online(name: &str) -> (MockNetwork, std::path::PathBuf) {
        let root =
            std::env::temp_dir().join(format!("crm-chat-mock-quiet-{name}-{}", std::process::id()));
        let network = MockNetwork::new(root.clone());
        network.restore().await.expect("restored");
        (network, root)
    }

    async fn muted(network: &MockNetwork, chat: &str) -> bool {
        let rows = network.chat_previews(A).await.expect("rows");
        let row = rows.into_iter().find(|row| row.id == chat);
        row.expect("a row").muted
    }

    #[tokio::test]
    async fn a_mute_for_an_hour_ends() {
        let (network, root) = online("hour").await;
        let mute = network.mute().expect("mute");
        assert!(mute.for_a_time());
        mute.mute_for(A, "a:g", 3600).await.expect("muted");
        assert!(muted(&network, "a:g").await);
        network
            .write(|state| {
                state.world.clock_offset += 3601;
                Ok(())
            })
            .expect("later");
        assert!(!muted(&network, "a:g").await);
        // For good, after one that ended.
        mute.set_muted(A, "a:g", true).await.expect("muted");
        assert!(muted(&network, "a:g").await);
        std::fs::remove_dir_all(root).ok();
    }

    #[tokio::test]
    async fn a_chat_set_to_mentions_tells_of_nothing_else() {
        let (network, root) = online("mentions").await;
        let mute = network.mute().expect("mute");
        assert_eq!(mute.notice_level(A, "a:g").await, Ok(NoticeLevel::All));
        mute.set_notice_level(A, "a:g", NoticeLevel::Mentions)
            .await
            .expect("set");
        assert_eq!(mute.notice_level(A, "a:g").await, Ok(NoticeLevel::Mentions));
        let told = |network: &MockNetwork| {
            network
                .read(|state| state.group_now(A, "g"))
                .is_some_and(|group| !group.notices.is_empty())
        };
        let b = network.peer_b();
        let group = Conversation::Group("Test group".into());
        b.send(&group, "lunch?").await.expect("sent");
        assert!(!told(&network));
        b.send(&group, "@a lunch?").await.expect("sent");
        assert!(told(&network));
        mute.set_notice_level(A, "a:g", NoticeLevel::Nothing)
            .await
            .expect("set");
        assert!(!told(&network));
        std::fs::remove_dir_all(root).ok();
    }
}
