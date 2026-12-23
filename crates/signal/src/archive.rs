//! The archive a phone makes of its messages for a device it has just
//! linked: a list of frames, packed, then locked with a key the phone gave
//! this device alone when it was linked.
//!
//! Only the fields read here are written down. Where the format says "one of
//! these", each is an optional field: the bytes are the same.

use std::io::{BufReader, Read};

use flate2::bufread::GzDecoder;
use hkdf::Hkdf;
use presage::libsignal_service::attachment_cipher::decrypt_in_place;
use presage::libsignal_service::libsignal_account_keys::BackupKey;
use presage::libsignal_service::protocol::Aci;
use prost::Message;
use sha2::Sha256;

/// No single frame is this large.
const FRAME: u64 = 64 * 1024 * 1024;

/// The key of the archive's lock, as an attachment's: the cipher's half
/// first.
fn lock(key: [u8; 32], me: Aci) -> [u8; 64] {
    let key: BackupKey = BackupKey(key);
    let id = key.derive_backup_id(&me);
    let info: [&[u8]; 2] = [b"20241007_SIGNAL_BACKUP_ENCRYPT_MESSAGE_BACKUP:", &id.0];
    let mut made = [0; 64];
    Hkdf::<Sha256>::new(None, &key.0)
        .expand_multi_info(&info, &mut made)
        .expect("64 bytes are not too many");
    made.rotate_left(32);
    made
}

/// The packed frames of a locked archive. `None`: the key is not its key, or
/// it did not come whole.
pub fn open(key: [u8; 32], me: Aci, mut sealed: Vec<u8>) -> Option<Vec<u8>> {
    decrypt_in_place(lock(key, me), &mut sealed).ok()?;
    Some(sealed)
}

/// The frames, one after another. What comes before the first of them, about
/// the archive itself, is left out.
pub struct Frames<'a> {
    from: BufReader<GzDecoder<&'a [u8]>>,
}

impl<'a> Frames<'a> {
    pub fn of(packed: &'a [u8]) -> std::io::Result<Self> {
        let mut frames = Self {
            from: BufReader::new(GzDecoder::new(packed)),
        };
        frames.bytes()?;
        Ok(frames)
    }

    /// The next frame's length, a varint, then its bytes. `None` at the end.
    fn bytes(&mut self) -> std::io::Result<Option<Vec<u8>>> {
        let broken = |why: &str| std::io::Error::new(std::io::ErrorKind::InvalidData, why);
        let mut length = 0u64;
        for at in 0..10 {
            let mut byte = [0];
            if self.from.read(&mut byte)? == 0 {
                return match at {
                    0 => Ok(None),
                    _ => Err(broken("the archive ends in a length")),
                };
            }
            length |= u64::from(byte[0] & 0x7f) << (7 * at);
            if byte[0] & 0x80 == 0 {
                break;
            }
        }
        if length > FRAME {
            return Err(broken("a frame of the archive is too long"));
        }
        let mut bytes = Vec::new();
        self.from.by_ref().take(length).read_to_end(&mut bytes)?;
        if bytes.len() as u64 != length {
            return Err(broken("the archive ends in a frame"));
        }
        Ok(Some(bytes))
    }
}

impl Iterator for Frames<'_> {
    type Item = std::io::Result<Frame>;

    fn next(&mut self) -> Option<Self::Item> {
        let bytes = self.bytes().transpose()?;
        Some(bytes.and_then(|bytes| Frame::decode(&*bytes).map_err(std::io::Error::other)))
    }
}

#[derive(Clone, PartialEq, Message)]
pub struct Frame {
    #[prost(message, optional, tag = "2")]
    pub recipient: Option<Recipient>,
    #[prost(message, optional, tag = "3")]
    pub chat: Option<Chat>,
    #[prost(message, optional, tag = "4")]
    pub item: Option<Item>,
}

/// Someone or something messages come from or go to, by a number that means
/// nothing outside the archive.
#[derive(Clone, PartialEq, Message)]
pub struct Recipient {
    #[prost(uint64, tag = "1")]
    pub id: u64,
    #[prost(message, optional, tag = "2")]
    pub contact: Option<Contact>,
    #[prost(message, optional, tag = "3")]
    pub group: Option<Group>,
    #[prost(message, optional, tag = "5")]
    pub own: Option<Nothing>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Nothing {}

#[derive(Clone, PartialEq, Message)]
pub struct Contact {
    #[prost(bytes = "vec", optional, tag = "1")]
    pub aci: Option<Vec<u8>>,
    #[prost(bytes = "vec", optional, tag = "2")]
    pub pni: Option<Vec<u8>>,
    #[prost(string, optional, tag = "11")]
    pub given: Option<String>,
    #[prost(string, optional, tag = "12")]
    pub family: Option<String>,
    #[prost(message, optional, tag = "16")]
    pub nickname: Option<Name>,
    #[prost(string, tag = "18")]
    pub book_given: String,
    #[prost(string, tag = "19")]
    pub book_family: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct Name {
    #[prost(string, tag = "1")]
    pub given: String,
    #[prost(string, tag = "2")]
    pub family: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct Group {
    #[prost(bytes = "vec", tag = "1")]
    pub key: Vec<u8>,
    #[prost(message, optional, tag = "5")]
    pub snapshot: Option<Snapshot>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Snapshot {
    #[prost(message, optional, tag = "2")]
    pub title: Option<Title>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Title {
    #[prost(string, tag = "1")]
    pub text: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct Chat {
    #[prost(uint64, tag = "1")]
    pub id: u64,
    #[prost(uint64, tag = "2")]
    pub recipient: u64,
    #[prost(uint64, optional, tag = "5")]
    pub timer: Option<u64>,
    #[prost(uint32, tag = "10")]
    pub timer_version: u32,
}

/// A message, or a line about what happened.
#[derive(Clone, PartialEq, Message)]
pub struct Item {
    #[prost(uint64, tag = "1")]
    pub chat: u64,
    #[prost(uint64, tag = "2")]
    pub author: u64,
    #[prost(uint64, tag = "3")]
    pub sent: u64,
    /// When its timer began.
    #[prost(uint64, optional, tag = "4")]
    pub started: Option<u64>,
    #[prost(uint64, optional, tag = "5")]
    pub timer: Option<u64>,
    /// How it was before its edits, the oldest first.
    #[prost(message, repeated, tag = "6")]
    pub before: Vec<Before>,
    #[prost(message, optional, tag = "8")]
    pub incoming: Option<Incoming>,
    #[prost(message, optional, tag = "9")]
    pub outgoing: Option<Outgoing>,
    #[prost(message, optional, tag = "11")]
    pub standard: Option<Standard>,
    #[prost(message, optional, tag = "12")]
    pub contact: Option<SharedContact>,
    #[prost(message, optional, tag = "13")]
    pub sticker: Option<StickerSent>,
    #[prost(message, optional, tag = "15")]
    pub update: Option<Update>,
    #[prost(message, optional, tag = "16")]
    pub payment: Option<Nothing>,
    #[prost(message, optional, tag = "17")]
    pub gift: Option<Nothing>,
    #[prost(message, optional, tag = "18")]
    pub once: Option<Once>,
    #[prost(message, optional, tag = "19")]
    pub to_story: Option<ToStory>,
    #[prost(message, optional, tag = "20")]
    pub poll: Option<Poll>,
    #[prost(message, optional, tag = "21")]
    pub pin: Option<Pin>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Before {
    #[prost(uint64, tag = "3")]
    pub sent: u64,
}

#[derive(Clone, PartialEq, Message)]
pub struct Incoming {
    #[prost(bool, tag = "3")]
    pub read: bool,
}

#[derive(Clone, PartialEq, Message)]
pub struct Outgoing {
    #[prost(message, repeated, tag = "1")]
    pub status: Vec<Status>,
}

/// How a message fared with one of those it went to.
#[derive(Clone, PartialEq, Message)]
pub struct Status {
    #[prost(message, optional, tag = "5")]
    pub delivered: Option<Nothing>,
    #[prost(message, optional, tag = "6")]
    pub read: Option<Nothing>,
    #[prost(message, optional, tag = "7")]
    pub viewed: Option<Nothing>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Standard {
    #[prost(message, optional, tag = "1")]
    pub quote: Option<Quote>,
    #[prost(message, optional, tag = "2")]
    pub text: Option<Text>,
    #[prost(message, repeated, tag = "3")]
    pub files: Vec<Attachment>,
    #[prost(message, repeated, tag = "4")]
    pub cards: Vec<Card>,
    /// The whole of a text that is too long for `text`.
    #[prost(message, optional, tag = "5")]
    pub long: Option<File>,
    #[prost(message, repeated, tag = "6")]
    pub reactions: Vec<Reaction>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Text {
    #[prost(string, tag = "1")]
    pub body: String,
    #[prost(message, repeated, tag = "2")]
    pub ranges: Vec<Range>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Range {
    #[prost(uint32, tag = "1")]
    pub start: u32,
    #[prost(uint32, tag = "2")]
    pub length: u32,
    #[prost(bytes = "vec", optional, tag = "3")]
    pub mention: Option<Vec<u8>>,
    /// The same numbers as in a message.
    #[prost(int32, optional, tag = "4")]
    pub style: Option<i32>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Quote {
    #[prost(uint64, optional, tag = "1")]
    pub sent: Option<u64>,
    #[prost(uint64, tag = "2")]
    pub author: u64,
    #[prost(message, optional, tag = "3")]
    pub text: Option<Text>,
    #[prost(message, repeated, tag = "4")]
    pub files: Vec<Nothing>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Attachment {
    #[prost(message, optional, tag = "1")]
    pub file: Option<File>,
    /// 1: a voice message, 2: without a border, 3: a GIF.
    #[prost(int32, tag = "2")]
    pub flag: i32,
}

#[derive(Clone, PartialEq, Message)]
pub struct File {
    #[prost(string, optional, tag = "4")]
    pub mime: Option<String>,
    #[prost(string, optional, tag = "7")]
    pub name: Option<String>,
    #[prost(uint32, optional, tag = "8")]
    pub width: Option<u32>,
    #[prost(uint32, optional, tag = "9")]
    pub height: Option<u32>,
    #[prost(message, optional, tag = "13")]
    pub place: Option<Location>,
}

/// Where a file is, and what it must be.
#[derive(Clone, PartialEq, Message)]
pub struct Location {
    #[prost(bytes = "vec", tag = "1")]
    pub key: Vec<u8>,
    /// The length of the open file.
    #[prost(uint32, tag = "3")]
    pub size: u32,
    /// Its name on the server for files sent; none: it is there no more.
    #[prost(string, optional, tag = "4")]
    pub cdn_key: Option<String>,
    #[prost(uint32, optional, tag = "5")]
    pub cdn: Option<u32>,
    /// The SHA-256 of the open file, for one the phone has opened.
    #[prost(bytes = "vec", optional, tag = "10")]
    pub open: Option<Vec<u8>>,
    /// The SHA-256 of the locked file, for any other.
    #[prost(bytes = "vec", optional, tag = "11")]
    pub locked: Option<Vec<u8>>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Card {
    #[prost(string, tag = "1")]
    pub url: String,
    #[prost(string, optional, tag = "2")]
    pub title: Option<String>,
    #[prost(message, optional, tag = "3")]
    pub picture: Option<File>,
    #[prost(string, optional, tag = "4")]
    pub description: Option<String>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Reaction {
    #[prost(string, tag = "1")]
    pub emoji: String,
    #[prost(uint64, tag = "2")]
    pub author: u64,
    #[prost(uint64, tag = "4")]
    pub order: u64,
}

#[derive(Clone, PartialEq, Message)]
pub struct SharedContact {
    #[prost(message, optional, tag = "1")]
    pub contact: Option<CardOf>,
    #[prost(message, repeated, tag = "2")]
    pub reactions: Vec<Reaction>,
}

#[derive(Clone, PartialEq, Message)]
pub struct CardOf {
    #[prost(message, optional, tag = "1")]
    pub name: Option<FullName>,
    #[prost(message, repeated, tag = "3")]
    pub numbers: Vec<Value>,
    #[prost(message, repeated, tag = "4")]
    pub mails: Vec<Value>,
    #[prost(string, tag = "7")]
    pub organization: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct FullName {
    #[prost(string, tag = "1")]
    pub given: String,
    #[prost(string, tag = "2")]
    pub family: String,
    #[prost(string, tag = "3")]
    pub prefix: String,
    #[prost(string, tag = "4")]
    pub suffix: String,
    #[prost(string, tag = "5")]
    pub middle: String,
    #[prost(string, tag = "6")]
    pub nickname: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct Value {
    #[prost(string, tag = "1")]
    pub value: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct StickerSent {
    #[prost(message, optional, tag = "1")]
    pub sticker: Option<Sticker>,
    #[prost(message, repeated, tag = "2")]
    pub reactions: Vec<Reaction>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Sticker {
    #[prost(bytes = "vec", tag = "1")]
    pub pack: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub key: Vec<u8>,
    #[prost(uint32, tag = "3")]
    pub id: u32,
    #[prost(string, optional, tag = "4")]
    pub emoji: Option<String>,
    #[prost(message, optional, tag = "5")]
    pub file: Option<File>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Once {
    /// None once it was seen.
    #[prost(message, optional, tag = "1")]
    pub file: Option<Attachment>,
    #[prost(message, repeated, tag = "2")]
    pub reactions: Vec<Reaction>,
}

/// An answer to a story. Which story, the archive does not say.
#[derive(Clone, PartialEq, Message)]
pub struct ToStory {
    #[prost(message, optional, tag = "1")]
    pub text: Option<StoryText>,
    #[prost(string, optional, tag = "2")]
    pub emoji: Option<String>,
    #[prost(message, repeated, tag = "3")]
    pub reactions: Vec<Reaction>,
}

#[derive(Clone, PartialEq, Message)]
pub struct StoryText {
    #[prost(message, optional, tag = "1")]
    pub text: Option<Text>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Poll {
    #[prost(string, tag = "1")]
    pub question: String,
    #[prost(bool, tag = "2")]
    pub multiple: bool,
    #[prost(message, repeated, tag = "3")]
    pub options: Vec<Choice>,
    #[prost(bool, tag = "4")]
    pub closed: bool,
    #[prost(message, repeated, tag = "5")]
    pub reactions: Vec<Reaction>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Choice {
    #[prost(string, tag = "1")]
    pub text: String,
    #[prost(message, repeated, tag = "2")]
    pub votes: Vec<Voted>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Voted {
    #[prost(uint64, tag = "1")]
    pub who: u64,
    /// Which of their votes it is.
    #[prost(uint32, tag = "2")]
    pub round: u32,
}

#[derive(Clone, PartialEq, Message)]
pub struct Pin {
    #[prost(uint64, tag = "1")]
    pub at: u64,
}

/// What happened in a chat; what this app says nothing of is left out.
#[derive(Clone, PartialEq, Message)]
pub struct Update {
    #[prost(message, optional, tag = "2")]
    pub group: Option<GroupUpdates>,
    #[prost(message, optional, tag = "3")]
    pub timer: Option<TimerSet>,
    #[prost(message, optional, tag = "7")]
    pub call: Option<Call>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Call {
    /// 2: with video.
    #[prost(int32, tag = "2")]
    pub kind: i32,
    /// 2: made by this account.
    #[prost(int32, tag = "3")]
    pub direction: i32,
    /// 2: not accepted; 3 and 4: missed.
    #[prost(int32, tag = "4")]
    pub state: i32,
}

#[derive(Clone, PartialEq, Message)]
pub struct GroupUpdates {
    #[prost(message, repeated, tag = "1")]
    pub updates: Vec<GroupUpdate>,
}

#[derive(Clone, PartialEq, Message)]
pub struct GroupUpdate {
    #[prost(message, optional, tag = "2")]
    pub made: Option<By>,
    #[prost(message, optional, tag = "3")]
    pub renamed: Option<Renamed>,
    #[prost(message, optional, tag = "4")]
    pub picture: Option<Picture>,
    #[prost(message, optional, tag = "10")]
    pub left: Option<By>,
    #[prost(message, optional, tag = "11")]
    pub removed: Option<Moved>,
    #[prost(message, optional, tag = "17")]
    pub joined: Option<By>,
    #[prost(message, optional, tag = "18")]
    pub added: Option<Moved>,
    #[prost(message, optional, tag = "28")]
    pub joined_by_link: Option<By>,
    #[prost(message, optional, tag = "34")]
    pub timer: Option<TimerSet>,
}

#[derive(Clone, PartialEq, Message)]
pub struct By {
    #[prost(bytes = "vec", tag = "1")]
    pub who: Vec<u8>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Renamed {
    #[prost(bytes = "vec", tag = "1")]
    pub who: Vec<u8>,
    #[prost(string, tag = "2")]
    pub name: String,
}

#[derive(Clone, PartialEq, Message)]
pub struct Picture {
    #[prost(bytes = "vec", tag = "1")]
    pub who: Vec<u8>,
    #[prost(bool, tag = "2")]
    pub removed: bool,
}

#[derive(Clone, PartialEq, Message)]
pub struct Moved {
    #[prost(bytes = "vec", tag = "1")]
    pub who: Vec<u8>,
    #[prost(bytes = "vec", tag = "2")]
    pub whom: Vec<u8>,
}

#[derive(Clone, PartialEq, Message)]
pub struct TimerSet {
    /// In milliseconds; 0: no longer.
    #[prost(uint64, tag = "1")]
    pub after: u64,
    /// Only in a group.
    #[prost(bytes = "vec", tag = "2")]
    pub who: Vec<u8>,
}

#[cfg(test)]
pub mod tests {
    use std::io::Write;

    use flate2::write::GzEncoder;
    use presage::libsignal_service::attachment_cipher::encrypt_in_place;
    use presage::libsignal_service::prelude::Uuid;

    use super::*;

    /// Frames as a phone packs them.
    pub fn packed(frames: &[Frame]) -> Vec<u8> {
        let mut pack = GzEncoder::new(Vec::new(), flate2::Compression::fast());
        // About the archive: a version and a date.
        pack.write_all(&Before { sent: 1 }.encode_length_delimited_to_vec())
            .expect("written");
        for frame in frames {
            pack.write_all(&frame.encode_length_delimited_to_vec())
                .expect("written");
        }
        pack.finish().expect("packed")
    }

    fn whole(hex: &str) -> Vec<u8> {
        let digit = |at| u8::from_str_radix(&hex[at..at + 2], 16).expect("hex");
        (0..hex.len()).step_by(2).map(digit).collect()
    }

    /// The values Signal's own library is tested with.
    #[test]
    fn the_lock_is_signals() {
        let pool = "dtjs858asj6tv0jzsqrsmj0ubp335pisj98e9ssnss8myoc08drhtcktyawvx45l";
        let key: BackupKey =
            BackupKey::derive_from_account_entropy_pool(&pool.parse().expect("a pool"));
        let me = Uuid::from_slice(&whole("659aa5f4a28dfcc11ea1b997537a3d95")).expect("an id");
        let made = lock(key.0, me.into());
        let cipher = "e143f4ad5668d8bfed2f88562f0693f53bda2c0e55c9d71730f30e24695fd6df";
        let mac = "f425e22a607c529717e1e1b29f9fe139f9d1c7e7d01e371c7753c544a3026649";
        assert_eq!(made[..32], whole(cipher));
        assert_eq!(made[32..], whole(mac));
    }

    #[test]
    fn a_locked_archive_gives_its_frames() {
        let me: Aci = Uuid::from_u128(1).into();
        let frames = [1, 300].map(|id| Frame {
            chat: Some(Chat {
                id,
                recipient: 7,
                ..Chat::default()
            }),
            ..Frame::default()
        });
        let mut sealed = packed(&frames);
        // Phones hide the size with zeros after the pack.
        sealed.extend([0; 40]);
        encrypt_in_place([9; 16], lock([5; 32], me), &mut sealed);
        assert_eq!(open([6; 32], me, sealed.clone()), None);
        let opened = open([5; 32], me, sealed).expect("opened");
        let read: Vec<Frame> = Frames::of(&opened)
            .expect("begun")
            .map(|frame| frame.expect("a frame"))
            .collect();
        assert_eq!(read, frames);
    }

    #[test]
    fn a_cut_archive_is_said() {
        let frame = Frame {
            chat: Some(Chat::default()),
            ..Frame::default()
        };
        let mut packed = packed(&[frame]);
        packed.truncate(packed.len() - 9);
        let read: std::io::Result<Vec<Frame>> = Frames::of(&packed).and_then(Iterator::collect);
        assert!(read.is_err());
    }
}
