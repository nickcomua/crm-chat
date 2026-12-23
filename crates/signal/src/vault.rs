//! What the person's devices share: Signal's storage service. It holds an
//! encrypted record for each contact and group, and one for the account,
//! and a list of them, the manifest, with a version.
//!
//! The service library reads it, but gives a record only decoded, which
//! loses what it does not know. Records are handed out here as their bytes,
//! changed by `wire`. The format is written down in the library's
//! `storage_service.rs`, whose own functions check this one in the tests.

use aes_gcm::{aead::Aead, Aes256Gcm, KeyInit};
use base64::Engine;
use crm_chat_network::{Error, Result};
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use http::Method;
use presage::libsignal_service::configuration::Endpoint;
use presage::libsignal_service::prelude::ProtobufMessage;
use presage::libsignal_service::proto::{
    ManifestRecord, ReadOperation, StorageItem, StorageItems, StorageManifest, WriteOperation,
};
use presage::libsignal_service::push_service::{HttpAuth, HttpAuthOverride, PushService};
use rand::RngCore;
use sha2::Sha256;

use crate::convert::BASE64;
use crate::wire;

/// The fields of a manifest that change with a write.
const VERSION: u32 = 1;
const IDENTIFIERS: u32 = 2;
const DEVICE: u32 = 3;
/// How many records are asked for at once.
const CHUNK: usize = 100;

pub struct Vault {
    service: PushService,
    auth: HttpAuth,
    key: [u8; 32],
}

/// The list of records, as it was read.
pub struct Manifest {
    pub read: ManifestRecord,
    bytes: Vec<u8>,
}

fn failed(error: impl std::fmt::Display) -> Error {
    Error::new(format!("What your phone shares cannot be reached: {error}"))
}

fn unreadable() -> Error {
    Error::new("What your phone shares cannot be read")
}

impl Vault {
    pub async fn open(service: PushService, key: [u8; 32]) -> Result<Self> {
        #[derive(serde::Deserialize)]
        struct Auth {
            username: String,
            password: String,
        }
        let asked = service.request(
            Method::GET,
            Endpoint::service("/v1/storage/auth"),
            HttpAuthOverride::NoOverride,
        );
        let answer = asked.map_err(failed)?.send().await.map_err(failed)?;
        let answer = answer.error_for_status().map_err(failed)?;
        let Auth { username, password } =
            serde_json::from_slice(&answer.bytes().await.map_err(failed)?).map_err(failed)?;
        Ok(Self {
            service,
            auth: HttpAuth { username, password },
            key,
        })
    }

    /// Answers the status and the body.
    async fn ask(&self, method: Method, path: String, body: Vec<u8>) -> Result<(u16, Vec<u8>)> {
        let asked = self.service.request(
            method,
            Endpoint::storage(path),
            HttpAuthOverride::Identified(self.auth.clone()),
        );
        let asked = asked
            .map_err(failed)?
            .header("Content-Type", "application/x-protobuf")
            .body(body);
        let answer = asked.send().await.map_err(failed)?;
        let status = answer.status().as_u16();
        let body = answer.bytes().await.map_err(failed)?.to_vec();
        match status {
            200..=299 | 404 | 409 => Ok((status, body)),
            _ => Err(failed(format!("Signal answered {status}"))),
        }
    }

    /// The list, unless `known` is its version still. `None` too where the
    /// account has none.
    pub async fn manifest(&self, known: Option<u64>) -> Result<Option<Manifest>> {
        let path = match known {
            Some(version) => format!("/v1/storage/manifest/version/{version}"),
            None => "/v1/storage/manifest".to_owned(),
        };
        let (status, body) = self.ask(Method::GET, path, Vec::new()).await?;
        if matches!(status, 204 | 404) {
            return Ok(None);
        }
        let sealed = StorageManifest::decode(&*body).map_err(|_| unreadable())?;
        let key = manifest_key(&self.key, sealed.version);
        let bytes = open(&key, &sealed.value).ok_or_else(unreadable)?;
        let read = ManifestRecord::decode(&*bytes).map_err(|_| unreadable())?;
        Ok(Some(Manifest { read, bytes }))
    }

    /// Records by their ids, as bytes. One the server does not have is left
    /// out.
    pub async fn records(
        &self,
        manifest: &Manifest,
        ids: &[Vec<u8>],
    ) -> Result<Vec<(Vec<u8>, Vec<u8>)>> {
        let mut records = Vec::with_capacity(ids.len());
        for ids in ids.chunks(CHUNK) {
            let wanted = ReadOperation {
                read_key: ids.to_vec(),
            };
            let path = "/v1/storage/read".to_owned();
            let (_, body) = self.ask(Method::PUT, path, wanted.encode_to_vec()).await?;
            let items = StorageItems::decode(&*body).map_err(|_| unreadable())?;
            for item in items.items {
                let key = item_key(&self.key, &item.key, &manifest.read.record_ikm);
                match open(&key, &item.value) {
                    Some(bytes) => records.push((item.key, bytes)),
                    None => tracing::warn!("a record of the account could not be read"),
                }
            }
        }
        Ok(records)
    }

    /// Puts `record` in the place of the one with the id `old`. Answers its
    /// new id and the new version; `None` when another device wrote first.
    pub async fn replace(
        &self,
        manifest: &Manifest,
        old: &[u8],
        record: &[u8],
        device: u32,
    ) -> Result<Option<(Vec<u8>, u64)>> {
        let mut id = vec![0; 16];
        rand::rng().fill_bytes(&mut id);
        let write = replacement(&self.key, manifest, old, &id, record, device);
        let write = write.ok_or_else(unreadable)?;
        let version = write.manifest.as_ref().map_or(0, |list| list.version);
        let path = "/v1/storage".to_owned();
        let (status, _) = self.ask(Method::PUT, path, write.encode_to_vec()).await?;
        match status {
            409 => Ok(None),
            404 => Err(failed("Signal does not know it")),
            _ => Ok(Some((id, version))),
        }
    }
}

/// The write that puts `record` under a new id in the place of `old`.
fn replacement(
    key: &[u8; 32],
    manifest: &Manifest,
    old: &[u8],
    id: &[u8],
    record: &[u8],
    device: u32,
) -> Option<WriteOperation> {
    let version = manifest.read.version + 1;
    let listed = wire::values(&manifest.bytes, IDENTIFIERS)?;
    let is_old = |entry: &[u8]| wire::values(entry, 1).is_some_and(|raw| raw == [old]);
    let entry = listed.into_iter().find(|entry| is_old(entry))?;
    let entry = wire::set_value(entry, 1, id)?;
    let list = wire::change_list(&manifest.bytes, IDENTIFIERS, is_old, Some(&entry))?;
    let list = wire::set_number(&list, VERSION, version)?;
    let list = wire::set_number(&list, DEVICE, device.into())?;
    Some(WriteOperation {
        manifest: Some(StorageManifest {
            version,
            value: seal(&manifest_key(key, version), &list)?,
        }),
        insert_item: vec![StorageItem {
            key: id.to_vec(),
            value: seal(&item_key(key, id, &manifest.read.record_ikm), record)?,
        }],
        delete_key: vec![old.to_vec()],
        clear_all: false,
    })
}

fn hmac(key: &[u8; 32], text: &str) -> [u8; 32] {
    let mut mac = <Hmac<Sha256> as KeyInit>::new_from_slice(key).expect("a key of any length");
    mac.update(text.as_bytes());
    mac.finalize().into_bytes().into()
}

fn manifest_key(key: &[u8; 32], version: u64) -> [u8; 32] {
    hmac(key, &format!("Manifest_{version}"))
}

/// Accounts have had a secret of their own for the records since 2024.
fn item_key(key: &[u8; 32], id: &[u8], secret: &[u8]) -> [u8; 32] {
    if secret.is_empty() {
        return hmac(key, &format!("Item_{}", BASE64.encode(id)));
    }
    let mut made = [0; 32];
    let info: [&[u8]; 2] = [b"20240801_SIGNAL_STORAGE_SERVICE_ITEM_", id];
    Hkdf::<Sha256>::new(None, secret)
        .expand_multi_info(&info, &mut made)
        .expect("32 bytes are not too many");
    made
}

/// A nonce of 12 bytes, then the sealed text.
fn open(key: &[u8; 32], sealed: &[u8]) -> Option<Vec<u8>> {
    let (nonce, text) = sealed.split_first_chunk::<12>()?;
    Aes256Gcm::new(key.into()).decrypt(nonce.into(), text).ok()
}

fn seal(key: &[u8; 32], text: &[u8]) -> Option<Vec<u8>> {
    let mut nonce = [0; 12];
    rand::rng().fill_bytes(&mut nonce);
    let sealed = Aes256Gcm::new(key.into()).encrypt((&nonce).into(), text);
    Some([&nonce[..], &sealed.ok()?].concat())
}

#[cfg(test)]
mod tests {
    use super::*;
    use presage::libsignal_service::master_key::StorageServiceKey;
    use presage::libsignal_service::proto::manifest_record::Identifier;
    use presage::libsignal_service::proto::{storage_record::Record, ContactRecord, StorageRecord};
    use presage::libsignal_service::StorageService;

    #[test]
    fn a_changed_record_is_read_by_the_library() {
        let key = [7; 32];
        let theirs = StorageServiceKey { inner: key };
        for secret in [vec![], vec![4; 32]] {
            let id = |raw: u8| Identifier {
                raw: vec![raw; 16],
                r#type: 1,
            };
            let read = ManifestRecord {
                version: 41,
                source_device: 1,
                identifiers: vec![id(1), id(2)],
                record_ikm: secret.clone(),
            };
            let manifest = Manifest {
                bytes: read.encode_to_vec(),
                read,
            };
            let record = StorageRecord {
                record: Some(Record::Contact(ContactRecord {
                    archived: true,
                    ..Default::default()
                })),
            };
            let bytes = record.encode_to_vec();
            let write = replacement(&key, &manifest, &[1; 16], &[9; 16], &bytes, 3);
            let write = write.expect("a write");
            assert_eq!(write.delete_key, [[1; 16]]);
            let list = StorageService::decrypt_manifest(&theirs, &write.manifest.expect("a list"));
            let list = list.expect("the library reads it");
            assert_eq!((list.version, list.source_device), (42, 3));
            assert_eq!(list.identifiers, [id(2), id(9)]);
            let item = &write.insert_item[0];
            let read = StorageService::decrypt_item(&theirs, item, Some(&secret));
            assert_eq!(read.expect("the library reads it"), record);
            // And back.
            let sealed = StorageService::encrypt_item(&theirs, vec![5; 16], &record, Some(&secret));
            assert_eq!(
                open(&item_key(&key, &[5; 16], &secret), &sealed.value),
                Some(bytes)
            );
            // A record that is not listed is not written over.
            assert!(replacement(&key, &manifest, &[3; 16], &[9; 16], b"", 3).is_none());
        }
    }
}
