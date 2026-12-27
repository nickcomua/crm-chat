//! Changing a group.
//!
//! The group is on Signal's server, locked with its key. A change is made
//! there, to the version this device has just read; the members are told by
//! an empty message with the new version, and fetch the group themselves.
//! presage has no call for a change and keeps its own manager of groups to
//! itself, so this has one of its own, with the same login.

use crm_chat_network::{Error, Result};
use presage::libsignal_service::configuration::{
    ServiceConfiguration, ServiceCredentials, SignalServers,
};
use presage::libsignal_service::groups_v2::{
    decrypt_group, Group, GroupOperations, GroupsManager, InMemoryCredentialsCache,
};
use presage::libsignal_service::prelude::{GroupMasterKey, GroupSecretParams, ServiceError};
use presage::libsignal_service::proto::group_change::Actions;
use presage::libsignal_service::proto::{self, DataMessage, GroupChange};
use presage::libsignal_service::push_service::PushService;
use presage::libsignal_service::utils::TryIntoE164;
use presage::libsignal_service::websocket::{SignalWebSocket, Unidentified};
use presage::libsignal_service::USER_AGENT as AGENT;
use presage::store::{ContentsStore, StateStore, Thread};
use tokio::sync::{MappedMutexGuard, MutexGuard};

use crate::client::Worker;
use crate::convert::chat_id;
use crate::lines;
use crate::rules::Own;
use crate::sending;

pub(crate) type Groups = GroupsManager<InMemoryCredentialsCache>;

/// How often a change is made anew when somebody else's came first.
const TRIES: usize = 3;

pub(crate) fn refused(error: ServiceError) -> Error {
    match error {
        // What the group server says to those who are not in the group, and
        // to a member who may not do this.
        ServiceError::Unauthorized => Error::new("You may not change this group"),
        ServiceError::RateLimitExceeded { .. } => {
            Error::new("Too many changes for now. Wait a while")
        }
        error => Error::new(format!("Signal did not change the group: {error}")),
    }
}

fn came_second(error: &ServiceError) -> bool {
    matches!(error, ServiceError::UnhandledResponseCode { status, .. } if status.as_u16() == 409)
}

pub(crate) fn operations(key: &[u8; 32]) -> GroupOperations {
    GroupOperations::new(GroupSecretParams::derive_from_master_key(
        GroupMasterKey::new(*key),
    ))
}

/// A connection of nobody's, for what Signal answers anyone.
pub(crate) async fn open_socket() -> Result<SignalWebSocket<Unidentified>> {
    PushService::new(SignalServers::Production, None, AGENT)
        .ws("/v1/websocket/", "/v1/keepalive", &[], None)
        .await
        .map_err(refused_lookup)
}

pub(crate) fn refused_lookup(error: ServiceError) -> Error {
    match error {
        ServiceError::RateLimitExceeded { .. } => {
            Error::new("Signal answers no more searches for now. Wait a while")
        }
        error => Error::new(format!("Signal did not answer: {error}")),
    }
}

pub(crate) fn not_read() -> Error {
    Error::new("The saved account cannot be read")
}

impl Worker {
    /// This device's number among the account's; 1 is the phone.
    pub(crate) async fn device(&self) -> u32 {
        let data = self.store.load_registration_data().await;
        let data = data.ok().flatten();
        data.and_then(|data| data.device_id).unwrap_or(1)
    }

    /// What the account itself is known by.
    pub(crate) async fn own_ids(&self) -> Result<Own> {
        let data = self.store.load_registration_data().await;
        let data = data.ok().flatten().ok_or_else(not_read)?;
        Ok(Own {
            aci: data.service_ids.aci,
            pni: data.service_ids.pni,
            number: data.phone_number.to_string(),
        })
    }

    /// What this device logs in to Signal with.
    pub(crate) async fn credentials(&self) -> Result<ServiceCredentials> {
        let data = self.store.load_registration_data().await;
        let data = data.ok().flatten().ok_or_else(not_read)?;
        // presage shows the password only where it saves it.
        let saved = serde_json::to_value(&data).map_err(|_| not_read())?;
        let password = saved.get("password").and_then(|value| value.as_str());
        Ok(ServiceCredentials {
            aci: Some(data.service_ids.aci),
            pni: Some(data.service_ids.pni),
            phonenumber: (&data.phone_number)
                .try_into_e164()
                .map_err(|_| not_read())?,
            password: Some(password.ok_or_else(not_read)?.to_owned()),
            device_id: data.device_id.and_then(|id| id.try_into().ok()),
        })
    }

    /// Signal's service with this account's login, which presage does not
    /// hand out.
    pub(crate) async fn service(&self) -> Result<PushService> {
        let credentials = self.credentials().await?;
        let servers = SignalServers::Production;
        Ok(PushService::new(servers, Some(credentials), AGENT))
    }

    async fn open_groups(&self) -> Result<Groups> {
        let data = self.store.load_registration_data().await;
        let data = data.ok().flatten().ok_or_else(not_read)?;
        let servers = SignalServers::Production;
        let config = ServiceConfiguration::from(servers);
        let socket = open_socket().await?;
        Ok(GroupsManager::new(
            data.service_ids.clone(),
            self.service().await?,
            socket,
            InMemoryCredentialsCache::default(),
            config.zkgroup_server_public_params,
        ))
    }

    /// The manager of groups, made when it is first wanted.
    pub(crate) async fn kept_groups(&self) -> Result<MappedMutexGuard<'_, Groups>> {
        let mut kept = self.groups.lock().await;
        if kept.is_none() {
            *kept = Some(self.open_groups().await?);
        }
        MutexGuard::try_map(kept, Option::as_mut).map_err(|_| not_read())
    }

    /// A group as Signal's server has it now.
    pub(crate) async fn read_group(&self, key: [u8; 32]) -> Result<Group> {
        let mut groups = self.kept_groups().await?;
        let group = Box::pin(groups.fetch_encrypted_group(&mut rand::rng(), &key)).await;
        drop(groups);
        self.opened(key, group).await
    }

    /// The group Signal's server gave. It gives none to who is not in the
    /// group: one that is here is marked as left then, for the message that
    /// told of it may be long past.
    async fn opened(
        &self,
        key: [u8; 32],
        group: std::result::Result<proto::Group, ServiceError>,
    ) -> Result<Group> {
        if matches!(group, Err(ServiceError::Unauthorized)) && self.still_linked().await {
            let failed = |error: crate::store::Error| Error::new(error.to_string());
            if self.store.group(key).await.map_err(failed)?.is_some() {
                self.store.mark_group_left(key).await.map_err(failed)?;
                self.people().await?;
            }
            return Err(Error::new("You are not in this group any more"));
        }
        decrypt_group(&key, group.map_err(refused)?)
            .map_err(|error| Error::new(format!("The group cannot be read: {error}")))
    }

    /// A device that was unlinked is refused everything, in every group.
    async fn still_linked(&self) -> bool {
        match self.manager().await {
            Ok(manager) => Box::pin(manager.whoami()).await.is_ok(),
            Err(_) => false,
        }
    }

    /// Changes a group on Signal's server as `make` says from how it is
    /// now. Answers how it was before, and the change.
    pub(crate) async fn make_change(
        &self,
        key: [u8; 32],
        make: &impl Fn(&Group, &GroupOperations) -> Result<Actions>,
    ) -> Result<(Group, GroupChange)> {
        // The members are told by a message.
        sending::allowed()?;
        let mut groups = self.kept_groups().await?;
        let operations = operations(&key);
        let mut tries = 0;
        loop {
            tries += 1;
            let group = Box::pin(groups.fetch_encrypted_group(&mut rand::rng(), &key)).await;
            let group = self.opened(key, group).await?;
            let mut actions = make(&group, &operations)?;
            actions.version = group.version + 1;
            let made = Box::pin(groups.modify_group(&mut rand::rng(), &key, actions)).await;
            match made {
                Ok(change) => return Ok((group, change)),
                Err(error) if came_second(&error) && tries < TRIES => {}
                Err(error) => return Err(refused(error)),
            }
        }
    }

    /// Changes a group as `make` says from how it is now, tells the members,
    /// and puts what happened in the chat.
    pub(crate) async fn change_group(
        &self,
        key: [u8; 32],
        make: impl Fn(&Group, &GroupOperations) -> Result<Actions>,
    ) -> Result<GroupChange> {
        let (_, change) = self.make_change(key, &make).await?;
        // How it is now; the message takes its version from the store.
        let group = self.read_group(key).await.map_err(|_| {
            Error::new("The group was changed, but could not be read again. Try again")
        })?;
        let saved = self.store.save_group(key, group).await;
        saved.map_err(|error| Error::new(error.to_string()))?;
        self.tell_change(&Thread::Group(key), change.clone())
            .await?;
        self.people().await?;
        Ok(change)
    }

    /// `None` takes the picture away.
    pub(crate) async fn change_group_picture(
        &self,
        chat: &str,
        picture: Option<Vec<u8>>,
    ) -> Result<()> {
        let Thread::Group(key) = self.thread(chat)? else {
            return Err(Error::new("Only a group's picture can be changed"));
        };
        let path = match picture {
            None => String::new(),
            Some(picture) => {
                let mut groups = self.kept_groups().await?;
                let mut rng = rand::rng();
                let sent = groups.upload_avatar(&mut rng, &key, &picture);
                Box::pin(sent).await.map_err(refused)?
            }
        };
        self.change_group(key, |_, operations| {
            Ok(Actions {
                modify_avatar: Some(operations.build_modify_avatar_action(path.clone())),
                ..Default::default()
            })
        })
        .await
        .map(drop)
    }

    /// Sends a group's members, as the store has them, its version and
    /// nothing else; answers when.
    pub(crate) async fn announce(&self, thread: &Thread) -> u64 {
        let time = self.now();
        let word = DataMessage {
            timestamp: Some(time),
            ..Default::default()
        };
        // The change stands even where nobody could be told: they see it
        // with the next message.
        if let Err(error) = self.post_at(thread, word, time).await {
            tracing::warn!("a change to a group was not announced: {error}");
        }
        time
    }

    /// Tells a group's members, as the store has them, that it changed, and
    /// puts it in the chat.
    pub(crate) async fn tell_change(&self, thread: &Thread, change: GroupChange) -> Result<()> {
        let Thread::Group(key) = thread else {
            return Ok(());
        };
        let time = self.announce(thread).await;
        let name = |who| self.name(who);
        if let Some((who, events)) = lines::of(key, change, &name) {
            lines::tell_all(&self.hub, &chat_id(thread), time, who, events)?;
        }
        Ok(())
    }
}
