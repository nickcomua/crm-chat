//! Where the account is logged in (`devices`): Telegram's "Devices".
//!
//! TDLib facts (td_api.tl): `getActiveSessions` answers them with the
//! current one first; `terminateSession` ends one, `terminateAllOtherSessions`
//! all but this. The current session's own id is 0 where Telegram does not
//! tell it. A session younger than a day may end no other: Telegram refuses
//! with FRESH_RESET_AUTHORISATION_FORBIDDEN.
//!
//! Ending a session is tested on the mock only, never on a real account.

use crm_chat_core::{Device, DeviceList};
use tdlib_rs::{enums, functions, types};

use crate::refusals::refusal;
use crate::{public_error, Client};

/// The periods Telegram's own apps offer, in days.
const IDLE_CHOICES: [u32; 5] = [7, 30, 90, 180, 366];

/// Joins what is there: "Android" and "16" or either alone.
fn joined(parts: [&str; 2]) -> String {
    parts
        .into_iter()
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn device(session: types::Session) -> Device {
    Device {
        id: session.id.to_string(),
        app: joined([&session.application_name, &session.application_version]),
        system: joined([&session.platform, &session.system_version]),
        name: session.device_model,
        place: session.location,
        address: session.ip_address,
        since: i64::from(session.log_in_date),
        active: i64::from(session.last_active_date),
        current: session.is_current,
        doubtful: session.is_unconfirmed || session.is_password_pending,
        can_end: !session.is_current,
    }
}

fn list(sessions: types::Sessions) -> DeviceList {
    let mut devices: Vec<Device> = sessions.sessions.into_iter().map(device).collect();
    // Telegram's order but for this one, which it may not put first.
    devices.sort_by_key(|device| !device.current);
    DeviceList {
        ends_others: devices.iter().any(|device| device.can_end),
        devices,
        idle_days: u32::try_from(sessions.inactive_session_ttl_days).ok(),
        idle_choices: IDLE_CHOICES.to_vec(),
    }
}

impl Client {
    pub async fn devices(&self, id: &str) -> Result<DeviceList, String> {
        let enums::Sessions::Sessions(sessions) =
            functions::get_active_sessions(self.ready_client(id)?)
                .await
                .map_err(public_error)?;
        Ok(list(sessions))
    }

    /// Logs another device out; never this one.
    pub async fn end_device(&self, id: &str, device: &str) -> Result<(), String> {
        let session: i64 = device.parse().map_err(|_| "No such device")?;
        let known = self.devices(id).await?;
        let there = known.devices.iter().find(|known| known.id == device);
        if !there.is_some_and(|device| device.can_end) {
            return Err("That device is not logged in any more.".into());
        }
        functions::terminate_session(session, self.ready_client(id)?)
            .await
            .map(drop)
            .map_err(refusal)
    }

    pub async fn end_other_devices(&self, id: &str) -> Result<(), String> {
        functions::terminate_all_other_sessions(self.ready_client(id)?)
            .await
            .map(drop)
            .map_err(refusal)
    }

    pub async fn set_idle_days(&self, id: &str, days: u32) -> Result<(), String> {
        if !IDLE_CHOICES.contains(&days) {
            return Err("Not one of the choices".into());
        }
        functions::set_inactive_session_ttl(days as i32, self.ready_client(id)?)
            .await
            .map(drop)
            .map_err(refusal)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(id: i64, current: bool) -> types::Session {
        types::Session {
            id,
            is_current: current,
            is_password_pending: false,
            is_unconfirmed: id == 7,
            can_accept_secret_chats: true,
            can_accept_calls: true,
            device_type: enums::SessionDeviceType::Linux,
            api_id: 1,
            application_name: "Example".into(),
            application_version: "1.2".into(),
            is_official_application: false,
            device_model: "Desk".into(),
            platform: String::new(),
            system_version: "Linux".into(),
            log_in_date: 10,
            last_active_date: 20,
            ip_address: "192.0.2.1".into(),
            location: "Example City".into(),
        }
    }

    #[test]
    fn this_device_comes_first_and_cannot_be_ended() {
        let listed = list(types::Sessions {
            sessions: vec![session(7, false), session(0, true), session(9, false)],
            inactive_session_ttl_days: 180,
        });
        let ids: Vec<&str> = listed.devices.iter().map(|d| d.id.as_str()).collect();
        assert_eq!(ids, ["0", "7", "9"]);
        assert!(!listed.devices[0].can_end && listed.devices[1].can_end);
        assert!(listed.devices[1].doubtful && !listed.devices[2].doubtful);
        assert_eq!(listed.devices[0].app, "Example 1.2");
        assert_eq!(listed.devices[0].system, "Linux");
        assert!(listed.ends_others);
        assert_eq!(listed.idle_days, Some(180));
        let alone = list(types::Sessions {
            sessions: vec![session(0, true)],
            inactive_session_ttl_days: 7,
        });
        assert!(!alone.ends_others);
    }
}
