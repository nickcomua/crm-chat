//! Profiles that changed while the app runs. Signal tells nobody that a name,
//! an "about" or a picture is another one now: each app asks again. The
//! service library asks once a day, so its copy is made old here first when
//! someone is looked at, or writes.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::time::Duration;

use chrono::{DateTime, Utc};
use crm_chat_network::{Error, Result};
use presage::libsignal_service::content::{Content, ContentBody};
use presage::libsignal_service::prelude::Uuid;
use presage::libsignal_service::proto::sync_message::Content as Sync;
use presage::libsignal_service::protocol::{Aci, ServiceId};
use presage::store::{ContentsStore, Thread};
use tokio::time::Instant;

use crate::client::{say, Worker};
use crate::store::Error as StoreError;

/// Someone looked at is asked for again when the copy is older. The parts of
/// one look (the person, the pictures) share an answer.
pub const LOOKED: Duration = Duration::from_secs(10);
/// So is someone who writes in their own chat,
const WROTE: Duration = Duration::from_secs(60);
/// or in a group.
const WROTE_IN_GROUP: Duration = Duration::from_secs(3600);
/// How long one question may take.
const WAIT: Duration = Duration::from_secs(15);
/// How often those who wrote are gone through.
const TURN: Duration = Duration::from_secs(5);

#[derive(Default)]
pub struct Fresh {
    /// When each was asked for last, answered or not. One question at a time.
    asked: tokio::sync::Mutex<BTreeMap<Uuid, Instant>>,
    /// Who wrote since, and how old their copy may be.
    heard: RefCell<BTreeMap<Uuid, Duration>>,
}

/// Whether a copy of that time is older than `age`.
fn old(fetched: Option<DateTime<Utc>>, now: DateTime<Utc>, age: Duration) -> bool {
    // One from the future says nothing: the clock was changed.
    fetched
        .and_then(|fetched| (now - fetched).to_std().ok())
        .is_none_or(|since| since >= age)
}

fn failed(error: StoreError) -> Error {
    Error::new(error.to_string())
}

impl Worker {
    /// Whose profile may be another one now that this came.
    pub(crate) fn heard(&self, content: &Content) {
        let (who, age) = match &content.body {
            ContentBody::DataMessage(_) => {
                let group = matches!(Thread::try_from(content), Ok(Thread::Group(_)));
                let age = if group { WROTE_IN_GROUP } else { WROTE };
                (content.metadata.sender.raw_uuid(), age)
            }
            // Another device changed something, maybe this account's own.
            ContentBody::SynchronizeMessage(sync)
                if matches!(sync.content, Some(Sync::FetchLatest(_))) =>
            {
                (self.me, LOOKED)
            }
            _ => return,
        };
        let mut heard = self.fresh.heard.borrow_mut();
        let kept = heard.entry(who).or_insert(age);
        *kept = age.min(*kept);
    }

    /// Asks for those who wrote once their copy is old enough, for as long as
    /// the account is connected.
    pub(crate) async fn keep_fresh(&self) -> std::convert::Infallible {
        loop {
            let heard = self.fresh.heard.borrow().clone();
            for (who, age) in heard {
                let done = match self.is_old(who, age).await {
                    Ok(false) => continue,
                    Ok(true) => self.renew(who, age).await,
                    Err(error) => Err(error),
                };
                // Not asked again until they write again.
                self.fresh.heard.borrow_mut().remove(&who);
                if let Err(error) = done {
                    tracing::info!("a profile was not read again: {error}");
                }
            }
            tokio::time::sleep(TURN).await;
        }
    }

    async fn is_old(&self, who: Uuid, age: Duration) -> Result<bool> {
        let Some(key) = self.key_of(who).await? else {
            return Ok(true);
        };
        let fetched = self.store.profile_fetched_at(who, key).await;
        Ok(old(fetched.map_err(failed)?, Utc::now(), age))
    }

    async fn key_of(
        &self,
        who: Uuid,
    ) -> Result<Option<presage::libsignal_service::prelude::ProfileKey>> {
        if who == self.me {
            return self.own_key().await.map(Some);
        }
        let id = ServiceId::from(Aci::from(who));
        self.store.profile_key(&id).await.map_err(failed)
    }

    /// Reads someone's profile again if the copy here is older than `age`,
    /// and shows what changed. Nothing is asked where this account was not
    /// given their profile's key.
    pub(crate) async fn renew(&self, who: Uuid, age: Duration) -> Result<()> {
        let mut asked = self.fresh.asked.lock().await;
        let recent = asked.get(&who).is_some_and(|at| at.elapsed() < LOOKED);
        if recent || !self.is_old(who, age).await? {
            return Ok(());
        }
        let Some(key) = self.key_of(who).await? else {
            return Ok(());
        };
        asked.insert(who, Instant::now());
        let mut store = self.store.clone();
        let before = store.profile(who, key).await.map_err(failed)?;
        if let Some(before) = &before {
            // The library asks only for what is old.
            store
                .save_profile(who, key, before.clone(), DateTime::UNIX_EPOCH)
                .await
                .map_err(failed)?;
        }
        let mut manager = self.manager().await.map_err(|error| say(&error))?;
        let answer = Box::pin(manager.retrieve_profile_by_uuid(Aci::from(who), key));
        let now = tokio::time::timeout(WAIT, answer)
            .await
            .map_err(|_| Error::new("Signal did not answer"))?
            .map_err(|error| say(&error))?;
        let shown = |profile| serde_json::to_value(profile).ok();
        if before.as_ref().and_then(shown) == shown(&now) {
            return Ok(());
        }
        if who == self.me {
            self.own_picture(now.avatar.as_deref())?;
        }
        self.people().await
    }

    /// The same for someone just opened: what is known shows when Signal does
    /// not answer in time.
    pub(crate) async fn look_at(&self, who: Uuid, wait: Duration) {
        match tokio::time::timeout(wait, self.renew(who, LOOKED)).await {
            Ok(Ok(())) => {}
            Ok(Err(error)) => tracing::info!("a profile was not read again: {error}"),
            Err(_) => tracing::info!("a profile was not read again in time"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::SignalStore;
    use crm_chat_account_kit::Hub;
    use presage::libsignal_service::prelude::ProfileKey;
    use presage::libsignal_service::profile_name::ProfileName;
    use presage::libsignal_service::Profile;
    use presage::model::contacts::Contact;

    const ANN: Uuid = Uuid::from_u128(5);

    #[test]
    fn a_copy_is_old_after_its_time_and_when_there_is_none() {
        let now = Utc::now();
        let before = |seconds| Some(now - chrono::TimeDelta::seconds(seconds));
        assert!(!old(before(9), now, LOOKED));
        assert!(old(before(10), now, LOOKED));
        assert!(!old(before(59), now, WROTE));
        assert!(old(before(-600), now, WROTE), "the clock was changed");
        assert!(old(None, now, WROTE_IN_GROUP));
    }

    #[tokio::test]
    async fn a_new_name_and_no_picture_show_though_the_contact_has_the_old_name() {
        let dir = std::env::temp_dir().join(format!("crm-signal-fresh-{}", std::process::id()));
        let me = Uuid::from_u128(1);
        let hub = Hub::for_test("signal", &dir, &me.to_string()).expect("a hub");
        let mut store = SignalStore::in_memory();
        let key = ProfileKey::create([3; 32]);
        // As the library keeps someone who writes for the first time.
        let contact = Contact {
            uuid: ANN,
            phone_number: None,
            name: "Ann".into(),
            verified: Default::default(),
            profile_key: key.bytes.to_vec(),
            expire_timer: 0,
            expire_timer_version: 1,
            inbox_position: 0,
            avatar: None,
        };
        store.save_contact(&contact).await.expect("kept");
        store.upsert_profile_key(&ANN, key).await.expect("kept");
        let worker = Worker::new(&dir, store.clone(), hub, me);
        let profile = |name: &str, avatar: Option<&str>| Profile {
            name: Some(ProfileName {
                given_name: name.into(),
                family_name: None,
            }),
            avatar: avatar.map(Into::into),
            ..Profile::default()
        };
        let row = || {
            let row = worker.hub.find_chat(&ANN.to_string());
            row.expect("read").expect("a row")
        };
        worker.people().await.expect("shown");
        assert_eq!((&*row().title, row().photo), ("Ann", None));

        let first = profile("Ann", Some("profiles/x"));
        let kept = store.save_profile(ANN, key, first, Utc::now());
        kept.await.expect("kept");
        worker.people().await.expect("shown");
        assert!(row().photo.is_some());

        let second = profile("Ann Riverside", None);
        let kept = store.save_profile(ANN, key, second, Utc::now());
        kept.await.expect("kept");
        worker.people().await.expect("shown");
        assert_eq!((&*row().title, row().photo), ("Ann Riverside", None));

        // The name in this account's phone book stays before it.
        let known = serde_json::from_value(serde_json::json!({
            "systems": { ANN.to_string(): "Ann from work" },
        }));
        crate::phone::keep(&worker.hub, &known.expect("known")).expect("kept");
        worker.people().await.expect("shown");
        assert_eq!(row().title, "Ann from work");
        std::fs::remove_dir_all(&dir).expect("removed");
    }
}
