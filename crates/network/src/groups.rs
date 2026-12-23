//! Groups and channels: what this account may write in one, and running
//! one as its admin.
//!
//! People are named by the network's user id as a string, as
//! [`GroupAdmin::own_user_id`](crate::GroupAdmin::own_user_id) answers it.

use async_trait::async_trait;
use crm_chat_core::{AdminLog, GroupRules, MemberRight, Role, WriteRule};

use crate::{Error, MaybeSendSync, Result};

/// Telling what may be written in a chat (`writeRules`): only admins write,
/// this account was silenced, no photos, slow mode. A chat's row says when
/// nothing can be written at all (`ChatPreview::closed`); this says the
/// rest. `LiveEvent::Rules` asks the page to look again.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait WriteRules: MaybeSendSync {
    async fn write_rule(&self, id: &str, chat_id: &str) -> Result<WriteRule>;
}

/// Running a group or channel (`moderation`): who is what in it, and what
/// its plain members may do.
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait Moderation: MaybeSendSync {
    /// Whether there is more to it than admins and who is in it: members
    /// limited or banned, admins with some rights only, rules, slow mode and
    /// a log (`groupRules`). Without it [`set_role`](Self::set_role) takes
    /// an admin, a plain member and `Role::Left`, and refuses the rest.
    fn rules(&self) -> bool {
        true
    }

    /// Makes `user` an admin, a plain member again, limited or banned;
    /// `Role::Left` removes someone who may come back.
    async fn set_role(&self, id: &str, chat_id: &str, user: &str, role: Role) -> Result<()>;

    /// What plain members may not do now, and slow mode, for those who
    /// change them.
    async fn group_rules(&self, id: &str, chat_id: &str) -> Result<GroupRules>;

    /// What plain members may not do: all of it, not a change to it.
    async fn set_refused(&self, id: &str, chat_id: &str, refused: &[MemberRight]) -> Result<()>;

    /// Seconds between two messages of a plain member; 0 turns it off. The
    /// network may take only some numbers.
    async fn set_slow_mode(&self, id: &str, chat_id: &str, seconds: i32) -> Result<()>;

    /// The words beside a member's name; "" removes them. By default
    /// unsupported.
    async fn set_tag(&self, id: &str, chat_id: &str, user: &str, tag: &str) -> Result<()> {
        let _ = (id, chat_id, user, tag);
        Err(Error::unsupported("setTag"))
    }

    /// What the chat's admins did lately. By default unsupported.
    async fn admin_log(&self, id: &str, chat_id: &str, next: Option<&str>) -> Result<AdminLog> {
        let _ = (id, chat_id, next);
        Err(Error::unsupported("adminLog"))
    }
}

/// This account's own name in one group, where it can have another there
/// than everywhere else (`ownNames`).
#[cfg_attr(not(target_os = "emscripten"), async_trait)]
#[cfg_attr(target_os = "emscripten", async_trait(?Send))]
pub trait OwnNames: MaybeSendSync {
    /// Empty: it goes by its usual name there.
    async fn own_name_in(&self, id: &str, chat_id: &str) -> Result<String>;

    /// Changes it for all to see; "" takes it off.
    async fn set_own_name_in(&self, id: &str, chat_id: &str, name: &str) -> Result<()>;
}
