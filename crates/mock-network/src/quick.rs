//! Quick replies: words the account keeps for its answers. None is there
//! from the start. The world's operation:
//!
//! | operation | body | answer |
//! |---|---|---|
//! | `quick_replies` | `{account?}` | `{replies: [{id, shortcut, text}]}` |

use async_trait::async_trait;
use crm_chat_core::QuickReply;
use crm_chat_network::{Error, QuickReplies, Result};
use serde_json::{json, Value};

use crate::control::arg;
use crate::world::A;
use crate::MockNetwork;

#[async_trait]
impl QuickReplies for MockNetwork {
    async fn quick_replies(&self, id: &str) -> Result<Vec<QuickReply>> {
        self.read(|state| {
            let mut replies = state.session(id)?.quick_replies.clone();
            replies.sort_by(|a, b| a.shortcut.cmp(&b.shortcut));
            Ok(replies)
        })
    }

    async fn save_quick_reply(&self, id: &str, reply: &QuickReply) -> Result<()> {
        let shortcut = reply.shortcut.trim().trim_start_matches('/').to_owned();
        if shortcut.is_empty() || reply.text.trim().is_empty() {
            return Err(Error::new("A quick reply needs a shortcut and a text"));
        }
        self.write(|state| {
            state.world.seq += 1;
            let new_id = state.world.seq.to_string();
            let replies = &mut state.session_mut(id)?.quick_replies;
            let taken = |one: &QuickReply| one.id != reply.id && one.shortcut == shortcut;
            if replies.iter().any(taken) {
                return Err(Error::new("Another quick reply has this shortcut"));
            }
            let mut kept = QuickReply {
                shortcut,
                ..reply.clone()
            };
            if kept.id.is_empty() {
                kept.id = new_id;
                replies.push(kept);
                return Ok(());
            }
            let old = replies.iter_mut().find(|one| one.id == kept.id);
            *old.ok_or_else(|| Error::new("This quick reply is gone"))? = kept;
            Ok(())
        })
    }

    async fn delete_quick_reply(&self, id: &str, reply: &str) -> Result<()> {
        self.write(|state| {
            let replies = &mut state.session_mut(id)?.quick_replies;
            replies.retain(|one| one.id != reply);
            Ok(())
        })
    }
}

pub(crate) fn world_op(network: &MockNetwork, op: &str, body: &Value) -> Option<Result<Value>> {
    if op != "quick_replies" {
        return None;
    }
    Some((|| {
        let account: Option<String> = arg(body, "account")?;
        network.read(|state| {
            let session = state.session(account.as_deref().unwrap_or(A))?;
            Ok(json!({ "replies": session.quick_replies }))
        })
    })())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Pose;
    use crm_chat_network::Network;

    #[tokio::test]
    async fn a_reply_is_kept_changed_and_deleted() {
        let root = std::env::temp_dir().join(format!("crm-chat-mock-quick-{}", std::process::id()));
        let network = MockNetwork::posing_as(root.clone(), Pose::WhatsApp);
        network.restore().await.expect("restored");
        let replies = network.keeps_replies().expect("quick replies");
        let mut reply = QuickReply {
            shortcut: "/hours".into(),
            text: "9 to 5".into(),
            ..QuickReply::default()
        };
        replies.save_quick_reply(A, &reply).await.expect("made");
        assert!(replies.save_quick_reply(A, &reply).await.is_err());
        let known = replies.quick_replies(A).await.expect("known");
        assert_eq!((known.len(), known[0].shortcut.as_str()), (1, "hours"));

        reply = known[0].clone();
        reply.text = "10 to 6".into();
        replies.save_quick_reply(A, &reply).await.expect("changed");
        let known = replies.quick_replies(A).await.expect("known");
        assert_eq!(known, [reply.clone()]);

        let gone = replies.delete_quick_reply(A, &reply.id).await;
        gone.expect("deleted");
        assert!(replies.quick_replies(A).await.expect("known").is_empty());
        std::fs::remove_dir_all(root).ok();
    }
}
