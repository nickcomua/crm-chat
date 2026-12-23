//! What someone may do in a group.

use crm_chat_network::{Error, Result};
use presage::libsignal_service::groups_v2::{AccessRequired, Role};
use presage::libsignal_service::prelude::Uuid;
use presage::libsignal_service::protocol::Aci;
use presage::store::{ContentsStore, Thread};

use crate::client::Worker;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rights {
    pub admin: bool,
    /// Only admins change the group's name, photo, timer and pins.
    pub admins_change: bool,
}

impl Worker {
    /// This account's; `None` for a private chat.
    pub(crate) async fn rights(&self, thread: &Thread) -> Result<Option<Rights>> {
        self.rights_of(thread, self.me).await
    }

    /// From what this device keeps of the group.
    pub(crate) async fn rights_of(&self, thread: &Thread, who: Uuid) -> Result<Option<Rights>> {
        let Thread::Group(key) = thread else {
            return Ok(None);
        };
        let group = self.store.group(*key).await;
        let group = group
            .map_err(|error| Error::new(error.to_string()))?
            .ok_or_else(|| Error::new("You are not in this group any more"))?;
        let who = Aci::from(who);
        let role = group.members.iter().find(|member| member.aci == who);
        Ok(Some(Rights {
            admin: role.is_some_and(|member| member.role == Role::Administrator),
            admins_change: group
                .access_control
                .is_some_and(|access| access.attributes == AccessRequired::Administrator),
        }))
    }
}
