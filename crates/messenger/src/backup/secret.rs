//! The PIN and the recovery code, from the dialog to the one place that
//! uses them.
//!
//! Neither type can be printed. Both are wiped when dropped; what the shell
//! and the operating system copied before (the page's text field, the
//! command's JSON) is out of this crate's hands.

use zeroize::Zeroizing;

use super::crypto::kdf;
use super::BackupError;

const CODE_LENGTH: usize = 40;

/// What version 2 codes are written in. `B`, `G`, `I` and `O` are left out
/// because they are read as `8`, `C`, `1` and `0`.
const ALPHABET: &[u8] = b"ACDEFHJKLMNPQRSTUVWXYZ0123456789";

/// What the person typed: a PIN or a recovery code.
pub struct Secret(Zeroizing<String>);

impl From<String> for Secret {
    fn from(text: String) -> Self {
        Self(Zeroizing::new(text))
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret")
    }
}

impl Secret {
    /// The PIN: exactly 6 digits, so that a typing slip costs no attempt.
    pub(super) fn pin(&self) -> Result<Zeroizing<Vec<u8>>, BackupError> {
        let pin = self.0.trim().as_bytes();
        if pin.len() != 6 || !pin.iter().all(u8::is_ascii_digit) {
            return Err(BackupError::PinShape);
        }
        Ok(Zeroizing::new(pin.to_vec()))
    }

    pub(super) fn code(&self) -> Result<RecoveryCode, BackupError> {
        RecoveryCode::parse(self.0.as_bytes()).ok_or(BackupError::CodeShape)
    }
}

/// A recovery code: version, identifier, entropy, and 4 characters that
/// could correct a typing slip. How those are computed is not published, so
/// they are not checked here; a wrong code finds no device.
pub struct RecoveryCode(Zeroizing<Vec<u8>>);

/// What a recovery code opens: an entry of the backup, and the key to the
/// secrets in it.
pub struct VirtualDevice {
    pub id: Vec<u8>,
    pub key: Zeroizing<[u8; 32]>,
}

impl RecoveryCode {
    /// Reads a code as people write it: in groups, in either case, with
    /// letters for the digits they look like.
    pub fn parse(text: &[u8]) -> Option<Self> {
        let mut code = Zeroizing::new(Vec::with_capacity(text.len()));
        code.extend(
            text.iter()
                .filter(|c| !c.is_ascii_whitespace() && **c != b'-'),
        );
        if code.len() != CODE_LENGTH {
            return None;
        }
        match code[0] {
            b'2' => {
                for c in code.iter_mut() {
                    *c = match c.to_ascii_uppercase() {
                        b'B' => b'8',
                        b'G' => b'C',
                        b'I' => b'1',
                        b'O' => b'0',
                        other => other,
                    };
                }
                code.iter()
                    .all(|c| ALPHABET.contains(c))
                    .then_some(Self(code))
            }
            // Uncertain: version 1 is known from one client only, which
            // takes the code as it is.
            b'1' => code
                .iter()
                .all(u8::is_ascii_alphanumeric)
                .then_some(Self(code)),
            _ => None,
        }
    }

    /// `owner` is the backup's delegator id, or else the account's user id.
    pub fn virtual_device(&self, owner: &str) -> VirtualDevice {
        let (entropy, id_length) = match self.0[0] {
            b'1' => (&self.0[2..37], 8),
            _ => (&self.0[2..36], 16),
        };
        let info = format!(
            "BackupRecoveryCode_v{}_{}_{owner}",
            char::from(self.0[0]),
            char::from(self.0[1]),
        );
        let split = |derived: &[u8]| {
            let (id, key) = derived.split_at(id_length);
            VirtualDevice {
                id: id.to_vec(),
                key: Zeroizing::new(key.try_into().expect("32 bytes are left")),
            }
        };
        if id_length == 8 {
            split(kdf::<40>(entropy, &[], info.as_bytes()).as_slice())
        } else {
            split(kdf::<48>(entropy, &[], info.as_bytes()).as_slice())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CODE: &str = "20ACDEFHJKLMNPQRSTUVWXYZ0123456789ACDEFH";

    fn parse(text: &str) -> Option<String> {
        let code = RecoveryCode::parse(text.as_bytes())?;
        Some(String::from_utf8(code.0.to_vec()).expect("ascii"))
    }

    #[test]
    fn reads_a_code_as_people_write_it() {
        let grouped = CODE
            .as_bytes()
            .chunks(4)
            .map(|group| String::from_utf8_lossy(group).to_lowercase())
            .collect::<Vec<_>>()
            .join(" - ");
        assert_eq!(parse(&format!(" {grouped}\n")).as_deref(), Some(CODE));
        let lookalikes = CODE.replace('8', "b").replace('C', "g").replace('0', "o");
        assert_eq!(parse(&lookalikes).as_deref(), Some(CODE));
        for wrong in [
            &CODE[1..],
            &format!("{CODE}A"),
            &CODE.replace('A', "!"),
            &CODE.replacen('2', "3", 1),
            "",
        ] {
            assert_eq!(parse(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_pin_is_six_digits() {
        let pin = |text: &str| Secret::from(text.to_owned()).pin().map(|pin| pin.to_vec());
        assert_eq!(pin(" 012345 "), Ok(b"012345".to_vec()));
        for wrong in ["", "12345", "1234567", "12345a", "12 345", "１２３４５６"] {
            assert_eq!(pin(wrong), Err(BackupError::PinShape), "{wrong}");
        }
    }

    #[test]
    fn a_secret_prints_nothing_of_itself() {
        assert_eq!(format!("{:?}", Secret::from("123456".to_owned())), "Secret");
    }

    /// HKDF is checked against its RFC by its own crate; here it is that
    /// the version decides the lengths, and the owner is bound in.
    #[test]
    fn the_device_depends_on_the_code_and_the_owner() {
        let code = RecoveryCode::parse(CODE.as_bytes()).expect("a code");
        let device = code.virtual_device("100");
        assert_eq!(device.id.len(), 16);
        let expected = kdf::<48>(&CODE.as_bytes()[2..36], &[], b"BackupRecoveryCode_v2_0_100");
        assert_eq!(device.id, expected[..16]);
        assert_eq!(device.key.as_slice(), &expected[16..]);
        assert_ne!(code.virtual_device("101").id, device.id);
        let old = RecoveryCode::parse(CODE.replacen('2', "1", 1).as_bytes()).expect("a code");
        assert_eq!(old.virtual_device("100").id.len(), 8);
    }
}
