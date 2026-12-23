//! What this account changes of a group (`api::groups` names the calls).
//! People are named by their Instagram user ids. Every call here is one tap
//! of the person's.

use crate::api::{self, groups};
use crate::{Client, Error};

impl Client {
    /// Names a group.
    pub(crate) async fn rename(&self, chat_id: &str, title: &str) -> Result<(), Error> {
        let asked = api::RenameThreadVariables {
            thread_fbid: chat_id,
            new_title: title,
        };
        let _: serde_json::Value = self.graphql(api::RENAME_THREAD, &asked).await?;
        Ok(())
    }

    pub(crate) async fn add_to_group(&self, chat_id: &str, user: &str) -> Result<(), Error> {
        let asked = groups::AddPeopleVariables {
            thread_fbid: chat_id,
            user_igids: &[user],
            pinned_threads: true,
            max_unread: 5,
            thread_list_actions: true,
        };
        let _: serde_json::Value = self.graphql(groups::ADD_PEOPLE, &asked).await?;
        Ok(())
    }

    pub(crate) async fn put_out(&self, chat_id: &str, user: &str) -> Result<(), Error> {
        let asked = groups::RemovePersonVariables {
            thread_fbid: chat_id,
            user_igid: user,
        };
        let _: serde_json::Value = self.graphql(groups::REMOVE_PERSON, &asked).await?;
        Ok(())
    }

    /// Makes someone of a group its admin, or takes that away.
    pub(crate) async fn set_admin(
        &self,
        chat_id: &str,
        user: &str,
        admin: bool,
    ) -> Result<(), Error> {
        let operation = if admin {
            groups::ADD_ADMIN
        } else {
            groups::REMOVE_ADMIN
        };
        let asked = groups::AdminsVariables {
            thread_fbid: chat_id,
            user_igids: &[user],
        };
        let _: serde_json::Value = self.graphql(operation, &asked).await?;
        Ok(())
    }
}
