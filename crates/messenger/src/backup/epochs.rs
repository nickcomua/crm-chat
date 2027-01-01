//! The backup's epochs: each has a root key, from which every key of its
//! time derives. A new epoch starts when a device leaves.
//!
//! A virtual device holds one epoch's key. The newer ones follow by the
//! entropy each was started with, sealed to the device; the older ones lie
//! each under its successor's key.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};
use wacore_libsignal::protocol::PrivateKey;

use super::crypto::{kdf, open, open_hpke, Broken, Plain};
use super::requests::{base64, from_base64, EpochEdge, EpochSet, SyncEpoch, VirtualDeviceInfo};
use super::secret::VirtualDevice;
use crate::e2ee::media::base64_bytes;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Epoch {
    /// Its place in the chain, in decimal (the paper's "anonymous id").
    pub number: String,
    #[serde(with = "base64_bytes")]
    pub root_key: Vec<u8>,
}

pub type Epochs = BTreeMap<String, Epoch>;

/// An epoch's number: at most 11 digits.
fn number(bytes: &[u8]) -> Result<String, Broken> {
    let fits = (1..=11).contains(&bytes.len()) && bytes.iter().all(u8::is_ascii_digit);
    if !fits {
        return Err(Broken);
    }
    Ok(String::from_utf8_lossy(bytes).into_owned())
}

impl Epoch {
    pub fn new(number_: &[u8], root_key: &[u8]) -> Result<Self, Broken> {
        if root_key.len() != 32 {
            return Err(Broken);
        }
        Ok(Self {
            number: number(number_)?,
            root_key: root_key.to_vec(),
        })
    }

    pub fn position(&self) -> u64 {
        self.number.parse().unwrap_or_default()
    }

    /// The epoch's key for `purpose`.
    pub fn key(&self, purpose: &str) -> zeroize::Zeroizing<[u8; 32]> {
        let info = format!("{purpose}_{}", base64(self.number.as_bytes()));
        kdf(&self.root_key, &[], info.as_bytes())
    }

    pub fn fingerprint(&self) -> [u8; 18] {
        fingerprint(&self.root_key, "MEBEpochRootKey")
    }

    /// The next epoch, from the entropy it was started with. `psk` is the
    /// fingerprint of the key this epoch contributes, when the server sent
    /// it.
    fn next(
        &self,
        id: &str,
        next: &Start<'_>,
        storage_key: &PrivateKey,
        psk: Option<&str>,
    ) -> Result<Epoch, Broken> {
        let info = format!("epoch_chaining_{}_{id}", self.number);
        let chain = kdf::<64>(&self.root_key, &[], info.as_bytes());
        let (salt, pre_shared) = chain.split_at(32);
        if psk.is_some_and(|psk| base64(&fingerprint(pre_shared, "MEBCryptoPreSharedKey")) != psk) {
            return Err(Broken);
        }
        let aad = format!("epoch__{}", next.number);
        let entropy = open_hpke(
            storage_key,
            next.auth_key,
            pre_shared,
            aad.as_bytes(),
            next.entropy,
        )?;
        let root_key = kdf::<32>(&entropy, salt, b"epoch_root_key");
        Epoch::new(next.number.as_bytes(), root_key.as_slice())
    }
}

/// How an epoch was started.
struct Start<'a> {
    number: &'a str,
    auth_key: &'a [u8],
    entropy: &'a [u8],
}

fn fingerprint(key: &[u8], name: &str) -> [u8; 18] {
    *kdf(key, &[], format!("meb/debug/fingerprint/{name}").as_bytes())
}

/// A value of the previous epoch, under this one's key; base64 inside.
fn previous_value(epoch: &Epoch, sealed: &[u8]) -> Result<Plain, Broken> {
    let key = epoch.key("epoch_data_storage");
    from_base64_bytes(&open(key.as_slice(), sealed, b"epoch_data_metadata")?)
}

fn from_base64_bytes(text: &[u8]) -> Result<Plain, Broken> {
    let text = std::str::from_utf8(text).map_err(|_| Broken)?;
    from_base64(text).map(Plain::new).ok_or(Broken)
}

impl VirtualDevice {
    /// One of the virtual device's secrets.
    pub fn open(&self, name: &str, sealed: &[u8]) -> Result<Plain, Broken> {
        [&format!("virtual_device:{name}"), "secret_values_metadata"]
            .iter()
            .find_map(|aad| open(self.key.as_slice(), sealed, aad.as_bytes()).ok())
            .ok_or(Broken)
            .and_then(|text| from_base64_bytes(&text))
    }

    /// Every epoch the virtual device leads to.
    pub fn epochs(&self, info: &VirtualDeviceInfo) -> Result<Epochs, Broken> {
        let secrets = &info.encrypted_secret_values;
        let number = self.open("epoch_anon_id", &secrets.encrypted_epoch_anon_id)?;
        let root_key = self.open("epoch_root_key", &secrets.encrypted_epoch_root_key)?;
        let base = Epoch::new(&number, &root_key)?;
        if info.epoch_id.is_empty() || info.last_epoch_id.is_empty() {
            return Err(Broken);
        }
        let server: HashMap<&str, &SyncEpoch> = info
            .sync_epochs
            .iter()
            .map(|epoch| (epoch.epoch_id.as_str(), epoch))
            .collect();
        let mut epochs = Epochs::from([(info.epoch_id.clone(), base.clone())]);
        // An epoch already known would be a loop.
        let keep = |epochs: &mut Epochs, id: &str, epoch: &Epoch| match epochs
            .insert(id.to_owned(), epoch.clone())
        {
            None => Ok(()),
            Some(_) => Err(Broken),
        };

        if info.epoch_id != info.last_epoch_id {
            let key = &secrets.encrypted_epoch_storage_private_key;
            let key = self.open("epoch_storage_private_key", key)?;
            let key = PrivateKey::deserialize(&key).map_err(|_| Broken)?;
            let (mut id, mut epoch) = (info.epoch_id.as_str(), base.clone());
            while id != info.last_epoch_id {
                let next = server.get(id).ok_or(Broken)?.next_epoch_id.as_str();
                let start = server.get(next).ok_or(Broken)?;
                let start = Start {
                    number: &start.epoch_anon_id,
                    auth_key: &start.epoch_auth_public_key,
                    entropy: &start.encrypted_epoch_key,
                };
                epoch = epoch.next(id, &start, &key, None)?;
                id = next;
                keep(&mut epochs, id, &epoch)?;
            }
        }

        let (mut id, mut epoch) = (info.epoch_id.as_str(), base);
        while let Some(current) = server.get(id).filter(|e| !e.prev_epoch_id.is_empty()) {
            id = current.prev_epoch_id.as_str();
            let data = current.epoch_data_v2.as_ref().ok_or(Broken)?;
            let number = previous_value(&epoch, &data.epoch_anon_id)?;
            let root_key = previous_value(&epoch, &data.epoch_root_key)?;
            epoch = Epoch::new(&number, &root_key)?;
            keep(&mut epochs, id, &epoch)?;
        }
        Ok(epochs)
    }
}

/// Adds the epochs a page of messages came with. Each edge must start at an
/// epoch known here and lead one place on, with the fingerprints it names;
/// one that does not fails them all.
pub fn extend(epochs: &mut Epochs, set: &EpochSet, storage_key: &PrivateKey) -> Result<(), Broken> {
    let mut extended = epochs.clone();
    for edge in &set.epoch_edges {
        let epoch = follow(&extended, edge, storage_key)?;
        extended.insert(edge.to_epoch.epoch_id.clone(), epoch);
    }
    *epochs = extended;
    Ok(())
}

fn follow(epochs: &Epochs, edge: &EpochEdge, storage_key: &PrivateKey) -> Result<Epoch, Broken> {
    let (from, to) = (&edge.from_epoch, &edge.to_epoch);
    let source = epochs.get(&from.epoch_id).ok_or(Broken)?;
    let known = source.number.as_bytes() == from.epoch_anon_id
        && base64(&source.fingerprint()) == edge.from_epoch_fingerprint;
    if !known || to.epoch_id.is_empty() {
        return Err(Broken);
    }
    let to_number = number(&to.epoch_anon_id)?;
    let to_position: u64 = to_number.parse().map_err(|_| Broken)?;
    let epoch = if let Some(forward) = &edge.forward_edge {
        let own = storage_key.public_key().map_err(|_| Broken)?;
        if to_position != source.position() + 1
            || own.public_key_bytes()[..] != forward.epoch_storage_public_key[..]
        {
            return Err(Broken);
        }
        let start = Start {
            number: &to_number,
            auth_key: &forward.auth_public_key,
            entropy: &forward.encrypted_entropy,
        };
        let psk = Some(forward.psk_fingerprint.as_str());
        source.next(&from.epoch_id, &start, storage_key, psk)?
    } else {
        if source.position() != to_position + 1 {
            return Err(Broken);
        }
        let root_key = previous_value(source, &edge.backward_edge)?;
        Epoch::new(to_number.as_bytes(), &root_key)?
    };
    if base64(&epoch.fingerprint()) != edge.to_epoch_fingerprint {
        return Err(Broken);
    }
    Ok(epoch)
}

/// The other side: a made-up backup's epochs, for the tests.
#[cfg(test)]
pub mod made_up {
    use wacore_libsignal::protocol::{KeyPair, PublicKey};

    use super::super::crypto::sealing::{seal, seal_hpke};
    use super::super::requests::{EpochData, EpochRef, ForwardEdge};
    use super::*;

    /// A chain of epochs, as one who holds every key knows it.
    pub struct Chain {
        pub epochs: Vec<(String, Epoch)>,
        auth_keys: Vec<KeyPair>,
        entropies: Vec<[u8; 32]>,
    }

    impl Chain {
        pub fn new(length: usize) -> Self {
            let first = Epoch::new(b"7", &rand::random::<[u8; 32]>()).expect("an epoch");
            let mut chain = Self {
                epochs: vec![("500".to_owned(), first)],
                auth_keys: vec![KeyPair::generate(&mut rand::rng())],
                entropies: vec![[0; 32]],
            };
            while chain.epochs.len() < length {
                chain.grow();
            }
            chain
        }

        fn chaining(&self, at: usize) -> zeroize::Zeroizing<[u8; 64]> {
            let (id, epoch) = &self.epochs[at];
            let info = format!("epoch_chaining_{}_{id}", epoch.number);
            kdf(&epoch.root_key, &[], info.as_bytes())
        }

        fn grow(&mut self) {
            let last = self.epochs.len() - 1;
            let entropy: [u8; 32] = rand::random();
            let root = kdf::<32>(&entropy, &self.chaining(last)[..32], b"epoch_root_key");
            let number = (self.epochs[last].1.position() + 1).to_string();
            // Ids in no order, as the server's are.
            let id = (900 - self.epochs.len()).to_string();
            let epoch = Epoch::new(number.as_bytes(), root.as_slice()).expect("an epoch");
            self.epochs.push((id, epoch));
            self.auth_keys.push(KeyPair::generate(&mut rand::rng()));
            self.entropies.push(entropy);
        }

        /// Epoch `at`'s entropy, sealed to a device that knows the one
        /// before.
        fn entropy(&self, at: usize, storage_key: &PublicKey) -> Vec<u8> {
            let aad = format!("epoch__{}", self.epochs[at].1.number);
            let psk = &self.chaining(at - 1)[32..];
            let sender = &self.auth_keys[at];
            seal_hpke(
                storage_key,
                sender,
                psk,
                aad.as_bytes(),
                &self.entropies[at],
            )
        }

        fn under(&self, at: usize, value: &[u8]) -> Vec<u8> {
            let key = self.epochs[at].1.key("epoch_data_storage");
            seal(
                key.as_slice(),
                base64(value).as_bytes(),
                b"epoch_data_metadata",
            )
        }

        /// The epochs `range` as the server lists them to a virtual device.
        pub fn listed(
            &self,
            range: std::ops::Range<usize>,
            storage_key: &PublicKey,
        ) -> Vec<SyncEpoch> {
            let id = |at: Option<usize>| {
                at.filter(|at| range.contains(at))
                    .map_or_else(String::new, |at| self.epochs[at].0.clone())
            };
            let list = range.clone().map(|at| {
                let before = at.checked_sub(1);
                let data = before.filter(|b| range.contains(b)).map(|b| EpochData {
                    epoch_anon_id: self.under(at, self.epochs[b].1.number.as_bytes()),
                    epoch_root_key: self.under(at, &self.epochs[b].1.root_key),
                });
                SyncEpoch {
                    epoch_id: self.epochs[at].0.clone(),
                    epoch_anon_id: self.epochs[at].1.number.clone(),
                    epoch_auth_public_key: self.auth_keys[at].public_key.public_key_bytes().into(),
                    encrypted_epoch_key: match at {
                        0 => Vec::new(),
                        _ => self.entropy(at, storage_key),
                    },
                    next_epoch_id: id(Some(at + 1)),
                    prev_epoch_id: id(before),
                    epoch_data_v2: data,
                }
            });
            list.collect()
        }

        /// The edge between two neighbours, as a page of messages brings it.
        pub fn edge(&self, from: usize, to: usize, storage_key: &PublicKey) -> EpochEdge {
            let name = |at: usize| EpochRef {
                epoch_id: self.epochs[at].0.clone(),
                epoch_anon_id: self.epochs[at].1.number.clone().into_bytes(),
            };
            let mut edge = EpochEdge {
                from_epoch: name(from),
                to_epoch: name(to),
                from_epoch_fingerprint: base64(&self.epochs[from].1.fingerprint()),
                to_epoch_fingerprint: base64(&self.epochs[to].1.fingerprint()),
                ..EpochEdge::default()
            };
            if to > from {
                let psk = fingerprint(&self.chaining(from)[32..], "MEBCryptoPreSharedKey");
                edge.forward_edge = Some(ForwardEdge {
                    auth_public_key: self.auth_keys[to].public_key.public_key_bytes().into(),
                    encrypted_entropy: self.entropy(to, storage_key),
                    epoch_storage_public_key: storage_key.public_key_bytes().into(),
                    psk_fingerprint: base64(&psk),
                });
            } else {
                edge.backward_edge = self.under(from, &self.epochs[to].1.root_key);
            }
            edge
        }
    }
}

#[cfg(test)]
mod tests {
    use wacore_libsignal::protocol::KeyPair;
    use zeroize::Zeroizing;

    use super::made_up::Chain;
    use super::*;
    use crate::backup::crypto::sealing::seal;
    use crate::backup::requests::Secrets;

    fn device() -> VirtualDevice {
        VirtualDevice {
            id: vec![1],
            key: Zeroizing::new([4; 32]),
        }
    }

    /// What a virtual device that holds epoch `base` is told of `chain`.
    fn info(chain: &Chain, base: usize, storage: &KeyPair) -> VirtualDeviceInfo {
        let secret = |name: &str, value: &[u8]| {
            let aad = format!("virtual_device:{name}");
            seal(&[4; 32], base64(value).as_bytes(), aad.as_bytes())
        };
        let (id, epoch) = &chain.epochs[base];
        VirtualDeviceInfo {
            encrypted_secret_values: Secrets {
                encrypted_epoch_anon_id: secret("epoch_anon_id", epoch.number.as_bytes()),
                encrypted_epoch_root_key: secret("epoch_root_key", &epoch.root_key),
                encrypted_epoch_storage_private_key: secret(
                    "epoch_storage_private_key",
                    storage.private_key.serialize().as_slice(),
                ),
                ..Secrets::default()
            },
            epoch_id: id.clone(),
            last_epoch_id: chain.epochs.last().expect("epochs").0.clone(),
            sync_epochs: chain.listed(0..chain.epochs.len(), &storage.public_key),
        }
    }

    #[test]
    fn opens_every_epoch_from_any_of_them() {
        let (chain, storage) = (Chain::new(4), KeyPair::generate(&mut rand::rng()));
        let all: Epochs = chain.epochs.iter().cloned().collect();
        for base in 0..4 {
            let epochs = device().epochs(&info(&chain, base, &storage));
            assert!(epochs.expect("opens") == all, "from epoch {base}");
        }
    }

    #[test]
    fn a_broken_chain_opens_nothing() {
        let (chain, storage) = (Chain::new(4), KeyPair::generate(&mut rand::rng()));
        let opens = |change: &dyn Fn(&mut VirtualDeviceInfo)| {
            let mut info = info(&chain, 1, &storage);
            change(&mut info);
            device().epochs(&info).is_ok()
        };
        assert!(opens(&|_| {}));
        // A loop, forwards and backwards.
        assert!(!opens(
            &|i| i.sync_epochs[2].next_epoch_id = i.epoch_id.clone()
        ));
        assert!(!opens(
            &|i| i.sync_epochs[0].prev_epoch_id = i.epoch_id.clone()
        ));
        // Missing or altered pieces.
        assert!(!opens(&|i| i.last_epoch_id = "1".to_owned()));
        assert!(!opens(&|i| i.last_epoch_id.clear()));
        assert!(!opens(&|i| i.sync_epochs[1].epoch_data_v2 = None));
        assert!(!opens(&|i| i.sync_epochs[2].encrypted_epoch_key[40] ^= 1));
        assert!(!opens(&|i| i.sync_epochs[2].epoch_anon_id = "10".to_owned()));
        assert!(!opens(&|i| i
            .encrypted_secret_values
            .encrypted_epoch_root_key[30] ^= 1));
    }

    #[test]
    fn the_older_secrets_name_opens_too() {
        let sealed = seal(
            &[4; 32],
            base64(b"value").as_bytes(),
            b"secret_values_metadata",
        );
        let opened = device().open("epoch_root_key", &sealed).expect("opens");
        assert_eq!(opened.as_slice(), b"value");
        let other = seal(
            &[4; 32],
            base64(b"value").as_bytes(),
            b"virtual_device:other",
        );
        assert!(device().open("epoch_root_key", &other).is_err());
    }

    #[test]
    fn pages_bring_epochs_on_both_sides() {
        let (chain, storage) = (Chain::new(4), KeyPair::generate(&mut rand::rng()));
        let all: Epochs = chain.epochs.iter().cloned().collect();
        let edges = |pairs: &[(usize, usize)]| EpochSet {
            epoch_edges: pairs
                .iter()
                .map(|(from, to)| chain.edge(*from, *to, &storage.public_key))
                .collect(),
        };
        let known = || Epochs::from([chain.epochs[1].clone()]);
        let mut epochs = known();
        extend(
            &mut epochs,
            &edges(&[(1, 2), (2, 3), (1, 0)]),
            &storage.private_key,
        )
        .expect("extends");
        assert!(epochs == all);

        let refused = |set: EpochSet| {
            let mut epochs = known();
            let refused = extend(&mut epochs, &set, &storage.private_key).is_err();
            assert!(epochs == known(), "nothing half done");
            refused
        };
        // From an unknown epoch; with another's fingerprint; for another
        // device; two places on.
        assert!(refused(edges(&[(1, 0), (2, 3)])));
        let mut set = edges(&[(1, 2)]);
        set.epoch_edges[0].to_epoch_fingerprint = base64(&chain.epochs[3].1.fingerprint());
        assert!(refused(set));
        let mut set = edges(&[(1, 2)]);
        set.epoch_edges[0].from_epoch_fingerprint.clear();
        assert!(refused(set));
        let mut set = edges(&[(1, 2)]);
        if let Some(forward) = &mut set.epoch_edges[0].forward_edge {
            forward.psk_fingerprint.clear();
        }
        assert!(refused(set));
        let other = KeyPair::generate(&mut rand::rng());
        assert!(refused(EpochSet {
            epoch_edges: vec![chain.edge(1, 2, &other.public_key)],
        }));
        assert!(refused(edges(&[(1, 3)])));
    }

    #[test]
    fn an_epochs_number_is_short_and_decimal() {
        for wrong in [&b""[..], b"123456789012", b"-1", b"1a"] {
            assert!(Epoch::new(wrong, &[0; 32]).is_err());
        }
        assert!(Epoch::new(b"12345678901", &[0; 32]).is_ok());
        assert!(Epoch::new(b"1", &[0; 31]).is_err());
    }
}
