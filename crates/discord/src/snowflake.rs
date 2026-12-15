use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::{Error, Result};

/// Discord's snowflake epoch: 2015-01-01T00:00:00.000Z in Unix milliseconds.
pub const DISCORD_EPOCH_MS: u64 = 1_420_070_400_000;

static NONCE_SEQUENCE: AtomicU64 = AtomicU64::new(0);

/// Parses a decimal Discord snowflake ID.
pub fn parse_id(raw: &str) -> Result<u64> {
    raw.trim()
        .parse::<u64>()
        .map_err(|_| Error::InvalidInput(format!("invalid Discord snowflake id: {raw:?}")))
}

/// Extracts the creation time of a Discord snowflake in Unix milliseconds.
pub fn timestamp_ms(id: u64) -> u64 {
    (id >> 22).saturating_add(DISCORD_EPOCH_MS)
}

/// Extracts the creation time of a Discord snowflake in Unix seconds.
pub fn timestamp_secs(id: u64) -> i64 {
    (timestamp_ms(id) / 1_000) as i64
}

/// Extracts Unix seconds from a decimal snowflake string.
pub fn timestamp_secs_str(id: &str) -> Option<i64> {
    parse_id(id).ok().map(timestamp_secs)
}

/// Generates a Snowflake-formatted client `nonce` matching the official web client.
///
/// Discord's official clients attach a snowflake `nonce` to `POST /messages` for
/// idempotency and deduplication.
pub fn generate_nonce() -> String {
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(DISCORD_EPOCH_MS);
    let delta = now_ms.saturating_sub(DISCORD_EPOCH_MS);
    let seq = NONCE_SEQUENCE.fetch_add(1, Ordering::Relaxed) & 0x3fffff;
    let snowflake = (delta << 22) | seq;
    snowflake.to_string()
}

/// Parses a target identifier accepted by chat/topic operations.
///
/// Supports either:
/// - a plain snowflake id (`"<dialog_or_group_or_topic_id>"`), or
/// - a forum-qualified topic id (`"<forum_id>~t<topic_id>"`), matching crm-chat's
///   forum topic separator convention.
pub fn parse_target_id(target: &str) -> Result<(Option<u64>, u64)> {
    if let Some((forum_raw, suffix)) = target.split_once('~') {
        let forum_id = parse_id(forum_raw)?;
        let topic_raw = suffix.strip_prefix('t').ok_or_else(|| {
            Error::InvalidInput(format!("expected `~t<topic_id>` suffix in target {target:?}"))
        })?;
        let topic_id = parse_id(topic_raw)?;
        Ok((Some(forum_id), topic_id))
    } else {
        Ok((None, parse_id(target)?))
    }
}

/// Formats a forum-qualified topic target id (`"<forum_id>~t<topic_id>"`).
pub fn format_forum_topic_target(forum_id: &str, topic_id: &str) -> String {
    format!("{forum_id}~t{topic_id}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snowflake_epoch_timestamp() {
        // Known Discord snowflake: 175928847299117063 -> 2016-04-30T11:18:25.796Z
        assert_eq!(timestamp_ms(175_928_847_299_117_063), 1_462_015_105_796);
        assert_eq!(timestamp_secs(175_928_847_299_117_063), 1_462_015_105);
    }

    #[test]
    fn nonce_is_monotonic_and_recent() {
        let a = parse_id(&generate_nonce()).expect("valid snowflake");
        let b = parse_id(&generate_nonce()).expect("valid snowflake");
        assert!(b > a);
        assert!(timestamp_secs(a) >= 1_700_000_000);
    }

    #[test]
    fn target_id_parsing() {
        assert_eq!(parse_target_id("123456789").unwrap(), (None, 123_456_789));
        assert_eq!(
            parse_target_id("111~t222").unwrap(),
            (Some(111), 222)
        );
        assert!(parse_target_id("111~x222").is_err());
        assert!(parse_target_id("not-a-number").is_err());
    }
}
