//! Serde helpers for the sites' loose JSON: numbers that arrive as strings
//! (YouTube's `contentLength`, TikTok's `DataSize`) and ids that are either.

use serde::{Deserialize, Deserializer};

#[derive(Deserialize)]
#[serde(untagged)]
enum NumOrStr {
    Int(u64),
    Float(f64),
    Str(String),
}

impl NumOrStr {
    fn as_u64(&self) -> Option<u64> {
        match self {
            NumOrStr::Int(n) => Some(*n),
            NumOrStr::Float(f) if *f >= 0.0 => Some(*f as u64),
            NumOrStr::Float(_) => None,
            NumOrStr::Str(s) => s.trim().parse().ok(),
        }
    }

    fn as_f64(&self) -> Option<f64> {
        match self {
            NumOrStr::Int(n) => Some(*n as f64),
            NumOrStr::Float(f) => Some(*f),
            NumOrStr::Str(s) => s.trim().parse().ok(),
        }
    }

    fn into_string(self) -> String {
        match self {
            NumOrStr::Int(n) => n.to_string(),
            NumOrStr::Float(f) => f.to_string(),
            NumOrStr::Str(s) => s,
        }
    }
}

/// `Option<u64>` from a number, a numeric string, null or a missing field.
pub(crate) fn opt_u64<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<u64>, D::Error> {
    Ok(Option::<NumOrStr>::deserialize(deserializer)?.and_then(|v| v.as_u64()))
}

/// `Option<u32>` likewise.
pub(crate) fn opt_u32<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<u32>, D::Error> {
    Ok(opt_u64(deserializer)?.and_then(|v| u32::try_from(v).ok()))
}

/// `Option<f64>` likewise.
pub(crate) fn opt_f64<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<f64>, D::Error> {
    Ok(Option::<NumOrStr>::deserialize(deserializer)?.and_then(|v| v.as_f64()))
}

/// A string id that may arrive as a number.
pub(crate) fn id_string<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    Ok(NumOrStr::deserialize(deserializer)?.into_string())
}

/// `String`, with null read as empty.
pub(crate) fn null_string<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    Ok(Option::<String>::deserialize(deserializer)?.unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Deserialize)]
    struct T {
        #[serde(default, deserialize_with = "opt_u64")]
        size: Option<u64>,
        #[serde(default, deserialize_with = "opt_f64")]
        duration: Option<f64>,
        #[serde(deserialize_with = "id_string")]
        id: String,
    }

    #[test]
    fn reads_numbers_and_strings() {
        let t: T =
            serde_json::from_str(r#"{"size":"5076682","duration":21,"id":7047596209028074758}"#)
                .unwrap();
        assert_eq!(t.size, Some(5_076_682));
        assert_eq!(t.duration, Some(21.0));
        assert_eq!(t.id, "7047596209028074758");
        let t: T = serde_json::from_str(r#"{"size":null,"id":"x"}"#).unwrap();
        assert_eq!(t.size, None);
        assert_eq!(t.duration, None);
    }
}
