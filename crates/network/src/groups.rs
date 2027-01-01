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

    /// Whether admins say what plain members may do (`groupRules`):
    /// [`group_rules`](Self::group_rules) and
    /// [`set_refused`](Self::set_refused). By default they do.
    fn rules(&self) -> bool {
        true
    }

    /// Whether these rules and slow mode are of each topic of a forum, and
    /// not of the forum (`topicRules`): they are asked and set with the
    /// topic's chat id. By default they are the group's.
    fn rules_of_topics(&self) -> bool {
        false
    }

    /// Whether this holds for the groups the app itself makes
    /// (`groupModeration`), and not only for those met elsewhere. By default
    /// it does.
    fn moderates_groups(&self) -> bool {
        true
    }

    /// Whether there is a slow mode (`slowMode`). By default there is.
    fn slows(&self) -> bool {
        true
    }

    /// Whether plain members can be refused one kind of message and left
    /// the others (`kindRights`); otherwise they write or they do not. By
    /// default they can.
    fn refuses_kinds(&self) -> bool {
        true
    }

    /// Whether one member can be limited, or kept out for good
    /// (`limitMembers`): `Role::Restricted` and `Role::Banned`. By default
    /// they can.
    fn limits_members(&self) -> bool {
        true
    }

    /// Whether what an admin may do is chosen for each of them
    /// (`adminRights`). By default it is.
    fn chooses_rights(&self) -> bool {
        true
    }

    /// Whether [`set_tag`](Self::set_tag) works (`memberTags`). By default
    /// it does.
    fn tags_members(&self) -> bool {
        true
    }

    /// Whether [`admin_log`](Self::admin_log) works (`adminLog`). By
    /// default it does.
    fn logs_admins(&self) -> bool {
        true
    }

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
