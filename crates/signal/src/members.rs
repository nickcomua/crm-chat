//! Coming into a group and going out of it.
//!
//! Who comes into a group shows Signal's server a credential for their
//! profile key, which it gives to those who know the key. Whoever's key this
//! account does not have is invited, and comes in when they accept.

use base64::Engine;
use crm_chat_network::{Error, Result};
use http::Method;
use presage::libsignal_service::configuration::{Endpoint, ServiceConfiguration, SignalServers};
use presage::libsignal_service::groups_v2::{Group, GroupOperations, Role};
use presage::libsignal_service::prelude::{ProfileKey, Uuid};
use presage::libsignal_service::proto::group_change::actions::{
    PromoteMemberPendingPniAciProfileKeyAction, PromoteMemberPendingProfileKeyAction,
};
use presage::libsignal_service::proto::group_change::Actions;
use presage::libsignal_service::protocol::{Aci, ServiceId};
use presage::libsignal_service::push_service::HttpAuthOverride;
use presage::libsignal_service::zkgroup;
use presage::libsignal_service::zkgroup::profiles::{
    ExpiringProfileKeyCredential, ExpiringProfileKeyCredentialResponse,
};
use presage::model::groups::Group as Kept;
use presage::store::{ContentsStore, StateStore, Thread};

use crate::client::Worker;
use crate::convert::{hex, BASE64};
use crate::groups::not_read;

fn failed(error: impl std::fmt::Display) -> Error {
    Error::new(format!("Signal did not answer for a member: {error}"))
}

/// By which of its two ids a group invited this account.
fn invitation(group: &Group, me: Uuid, pni: Uuid) -> Option<ServiceId> {
    let ids = group.members_pending_profile_key.iter();
    ids.map(|member| member.address)
        .find(|id| [me, pni].contains(&id.raw_uuid()))
}

/// The same of a group as presage keeps it.
fn invited(group: &Kept, me: Uuid, pni: Uuid) -> bool {
    let mut members = group.pending_members.iter();
    members.any(|member| [me, pni].contains(&member.uuid))
}

/// Whether nobody but `me` could look after the group, and somebody stays.
fn last_admin(group: &Group, me: Aci) -> bool {
    let admins = |mine: bool| {
        let mut members = group.members.iter();
        members.any(|one| (one.aci == me) == mine && one.role == Role::Administrator)
    };
    admins(true) && !admins(false) && group.members.len() > 1
}

impl Worker {
    async fn pni(&self) -> Result<Uuid> {
        let data = self.store.load_registration_data().await;
        let data = data.ok().flatten().ok_or_else(not_read)?;
        Ok(data.service_ids.pni)
    }

    pub(crate) async fn own_key(&self) -> Result<ProfileKey> {
        let data = self.store.load_registration_data().await;
        Ok(data.ok().flatten().ok_or_else(not_read)?.profile_key())
    }

    /// This account's own credential. Where Signal has none for the key that is
    /// here, the phone may just have made a new one.
    pub(crate) async fn own_credential(&self) -> Result<ExpiringProfileKeyCredential> {
        let me = Aci::from(self.me);
        let key = self.own_key().await?;
        let error = match self.credential(me, key).await {
            Ok(credential) => return Ok(credential),
            Err(error) => error,
        };
        let new = self.newest_key().await?;
        if new.get_bytes() == key.get_bytes() {
            return Err(error);
        }
        self.credential(me, new).await
    }

    /// The account's profile key, after a look at what the phone shares.
    pub(crate) async fn newest_key(&self) -> Result<ProfileKey> {
        if let Err(error) = self.look().await {
            tracing::info!("whether the profile key is new is not known: {error}");
        }
        self.own_key().await
    }

    /// Asked for over HTTP: a second socket of this device would close the
    /// one its messages come over.
    pub(crate) async fn credential(
        &self,
        who: Aci,
        key: ProfileKey,
    ) -> Result<ExpiringProfileKeyCredential> {
        #[derive(serde::Deserialize)]
        struct Profile {
            credential: Option<String>,
            name: Option<String>,
        }
        let config = ServiceConfiguration::from(SignalServers::Production);
        let server = &config.zkgroup_server_public_params;
        let context =
            server.create_profile_key_credential_request_context(rand::random(), who, key);
        let request = hex(&zkgroup::serialize(&context.get_request()));
        let version = zkgroup::serialize(&key.get_profile_key_version(who));
        let version = String::from_utf8(version).map_err(failed)?;
        let own = Uuid::from(who) == self.me;
        let who = who.service_id_string();
        let path =
            format!("/v1/profile/{who}/{version}/{request}?credentialType=expiringProfileKey");
        let service = self.service().await?;
        let asked = service.request(
            Method::GET,
            Endpoint::service(path),
            HttpAuthOverride::NoOverride,
        );
        let answer = asked.map_err(failed)?.send().await.map_err(failed)?;
        let answer = answer.error_for_status().map_err(failed)?;
        let bytes = answer.bytes().await.map_err(failed)?;
        let profile: Profile = serde_json::from_slice(&bytes).map_err(failed)?;
        if profile.credential.is_none() {
            // An empty profile: Signal has it under another key.
            let empty = profile.name.is_none_or(|name| name.is_empty());
            tracing::warn!("no credential came with a profile: own {own}, empty {empty}");
        }
        let credential = profile
            .credential
            .and_then(|text| BASE64.decode(text).ok())
            .ok_or_else(|| failed("no credential"))?;
        let credential: ExpiringProfileKeyCredentialResponse =
            zkgroup::deserialize(&credential).map_err(failed)?;
        let now = u64::try_from(chrono::Utc::now().timestamp()).unwrap_or(0);
        let now = zkgroup::Timestamp::from_epoch_seconds(now);
        server
            .receive_expiring_profile_key_credential(&context, &credential, now)
            .map_err(failed)
    }

    /// Whether this account is invited to the group and has not answered.
    pub(crate) async fn invited(&self, key: [u8; 32]) -> Result<bool> {
        let group = self.store.group(key).await;
        let group = group.map_err(|error| Error::new(error.to_string()))?;
        let pni = self.pni().await?;
        Ok(group.is_some_and(|group| invited(&group, self.me, pni)))
    }

    /// Accepts an invitation to a group.
    pub(crate) async fn join(&self, key: [u8; 32]) -> Result<()> {
        let pni = self.pni().await?;
        let credential = self.own_credential().await?;
        let config = ServiceConfiguration::from(SignalServers::Production);
        let server = config.zkgroup_server_public_params;
        self.change_group(key, |group, operations| {
            let invited = invitation(group, self.me, pni)
                .ok_or_else(|| Error::new("The invitation was taken back"))?;
            let presentation = operations.create_member_presentation(&server, &credential);
            let mut actions = Actions::default();
            // An invitation by number is to the number's own id.
            if matches!(invited, ServiceId::Pni(_)) {
                actions.promote_members_pending_pni_aci_profile_key =
                    vec![PromoteMemberPendingPniAciProfileKeyAction {
                        presentation,
                        ..Default::default()
                    }];
            } else {
                actions.promote_members_pending_profile_key =
                    vec![PromoteMemberPendingProfileKeyAction {
                        presentation,
                        ..Default::default()
                    }];
            }
            Ok(actions)
        })
        .await
        .map(drop)
    }

    /// Goes out of a group, or turns down its invitation. Out already: fine.
    pub(crate) async fn leave(&self, key: [u8; 32]) -> Result<()> {
        let me = Aci::from(self.me);
        let pni = self.pni().await?;
        let kept = self.store.group(key).await;
        let kept = kept.map_err(|error| Error::new(error.to_string()))?;
        let within =
            kept.is_some_and(|group| group.is_member(&me) || invited(&group, self.me, pni));
        if !within {
            return Ok(());
        }
        let wrong = |error| Error::new(format!("The group cannot be read: {error}"));
        let make = |group: &Group, operations: &GroupOperations| {
            let mut actions = Actions::default();
            if let Some(invited) = invitation(group, self.me, pni) {
                let action = operations.build_remove_pending_member_action(invited);
                actions.delete_members_pending_profile_key = vec![action.map_err(wrong)?];
            } else if last_admin(group, me) {
                return Err(Error::new(
                    "You are the group's only admin. Make someone else an admin first",
                ));
            } else {
                let action = operations.build_remove_member_action(me);
                actions.delete_members = vec![action.map_err(wrong)?];
            }
            Ok(actions)
        };
        let (mut group, change) = match self.make_change(key, &make).await {
            Ok(made) => made,
            // Somebody had taken this account out: that was only not known.
            Err(_) if self.store.is_group_left(key).await.unwrap_or(false) => return Ok(()),
            Err(error) => return Err(error),
        };
        // The rest are told with the group as it is without this account,
        // which may not look at it any more.
        group.version += 1;
        group.members.retain(|member| member.aci != me);
        let gone = [self.me, pni];
        group
            .members_pending_profile_key
            .retain(|member| !gone.contains(&member.address.raw_uuid()));
        let failed = |error: crate::store::Error| Error::new(error.to_string());
        self.store.save_group(key, group).await.map_err(failed)?;
        let told = self.tell_change(&Thread::Group(key), change).await;
        self.store.mark_group_left(key).await.map_err(failed)?;
        told?;
        self.people().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use presage::libsignal_service::groups_v2::{Member, PendingMember};

    const ME: Uuid = Uuid::from_u128(1);
    const PNI: Uuid = Uuid::from_u128(9);

    fn member(who: u128, role: Role) -> Member {
        Member {
            aci: Aci::from(Uuid::from_u128(who)),
            role,
            profile_key: ProfileKey::create([1; 32]),
            joined_at_version: 0,
            label: None,
            label_emoji: None,
        }
    }

    fn group(members: Vec<Member>, invited: Vec<ServiceId>) -> Group {
        let pending = |address| PendingMember {
            address,
            role: Role::Default,
            added_by_aci: Aci::from(Uuid::from_u128(2)),
            timestamp: 0,
        };
        Group {
            title: "Team".into(),
            avatar: String::new(),
            disappearing_messages_timer: None,
            access_control: None,
            version: 1,
            members,
            members_pending_profile_key: invited.into_iter().map(pending).collect(),
            members_pending_admin_approval: Vec::new(),
            invite_link_password: Vec::new(),
            description_text: None,
            announcements_only: false,
            members_banned: Vec::new(),
            terminated: false,
        }
    }

    #[test]
    fn an_invitation_is_known_by_either_id() {
        use presage::libsignal_service::protocol::Pni;
        let other = ServiceId::from(Aci::from(Uuid::from_u128(3)));
        let by_number = ServiceId::from(Pni::from(PNI));
        let mine = ServiceId::from(Aci::from(ME));
        let of = |invited| invitation(&group(Vec::new(), invited), ME, PNI);
        assert_eq!(of(vec![other]), None);
        assert_eq!(of(vec![other, by_number]), Some(by_number));
        assert_eq!(of(vec![mine]), Some(mine));
    }

    #[test]
    fn the_only_admin_does_not_leave_the_others_alone() {
        use Role::{Administrator, Default};
        let me = Aci::from(ME);
        let last = |members| last_admin(&group(members, Vec::new()), me);
        assert!(last(vec![member(1, Administrator), member(2, Default)]));
        assert!(!last(vec![
            member(1, Administrator),
            member(2, Administrator)
        ]));
        assert!(!last(vec![member(1, Default), member(2, Administrator)]));
        assert!(!last(vec![member(1, Administrator)]));
    }
}
