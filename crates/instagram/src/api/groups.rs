//! A group's people and admins, as the web client's "Chat details" change
//! them. Names, `doc_id`s and variables as mautrix-meta's `instameow` has
//! them (2026-12); *unverified* here until a live run says otherwise.

use serde::Serialize;

use crate::meta::graphql::Operation;

pub const ADD_PEOPLE: Operation = Operation {
    name: "IGDAddParticipantSubmitBarMutation",
    doc_id: "27335198219492328",
};
pub const REMOVE_PERSON: Operation = Operation {
    name: "IGDRemoveFromGroupDialogItemOffMsysMutation",
    doc_id: "27974649738797533",
};
pub const ADD_ADMIN: Operation = Operation {
    name: "IGDAddAdminDialogItemOffMsysMutation",
    doc_id: "35563011113312213",
};
pub const REMOVE_ADMIN: Operation = Operation {
    name: "IGDRemoveAdminDialogItemOffMsysMutation",
    doc_id: "26688907887428172",
};

/// People are named by their Instagram user ids here.
#[derive(Serialize)]
pub struct AddPeopleVariables<'a> {
    pub thread_fbid: &'a str,
    pub user_igids: &'a [&'a str],
    #[serde(rename = "__relay_internal__pv__IGDPinnedThreadsRenderEnabledGKrelayprovider")]
    pub pinned_threads: bool,
    #[serde(rename = "__relay_internal__pv__IGDMaxUnreadMessagesCountrelayprovider")]
    pub max_unread: u32,
    #[serde(rename = "__relay_internal__pv__IGDThreadListActionsEnabledGKrelayprovider")]
    pub thread_list_actions: bool,
}

#[derive(Serialize)]
pub struct RemovePersonVariables<'a> {
    pub thread_fbid: &'a str,
    pub user_igid: &'a str,
}

#[derive(Serialize)]
pub struct AdminsVariables<'a> {
    pub thread_fbid: &'a str,
    pub user_igids: &'a [&'a str],
}
