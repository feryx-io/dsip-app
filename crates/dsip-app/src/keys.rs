//! Where this device's keys are kept (app plan A6a): the identity key and the device key under the platform's
//! protection, not in files: the Keychain on macOS and iOS, the Android Keystore, Windows' Credential Manager, the
//! Secret Service on Linux. One item per install, named by the device's DID, holds both keys; the identity folder
//! keeps what is public (`identity.json`, `delegation.json`).
//!
//! **The identity key is made from one 32-byte seed** ([`make_identity`], `KeyPair::from_seed`), and the seed is kept
//! with the keys: a DSIP 2.0 key is four seeds (128 bytes), and a recovery code a person can print holds 32
//! ([`crate::backup`]). The same derivation carries an install from DSIP 1.0, whose identity key was one seed
//! ([`upgrade_from_1`]).
//!
//! The store is chosen once per process ([`use_system_store`]: the app and the CLI do, at their start); a process
//! that chooses none (a test, a tool reading an identity folder) reads and writes files as before. An identity whose
//! keys are still in files is moved into the store by [`secure_identity`], read back from the store before the files
//! go. A Linux desktop with no Secret Service keeps the files, which its owner alone reads.
//!
//! On iOS the item is readable after the phone's first unlock, so a push wakes a locked phone (A5d), and stays on
//! this device: no backup or sync carries it (decision 5; A6d offers a synced copy).
//!
//! Spec: none (infrastructure). §7.3 names the keys; where a device keeps them is its own.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use dsip_core::envelope::Envelope;
use dsip_core::keys::KeyPair;
use dsip_transport::identity::{IdentityMeta, KeyAgreement};
use serde::{Deserialize, Serialize};

use crate::Error;

/// The store's service name for this app's items.
pub const SERVICE: &str = "com.feryx.dsip";

/// The name items were kept under before the app's id was `com.feryx.dsip`: an item found only there is moved.
const OLD_SERVICE: &str = "com.thevoiceguy.dsip";

/// The files that hold the keys of an identity not (yet) in a store.
const KEY_FILES: [&str; 2] = ["controller.key", "device.key"];

/// The file the identity key's seed is kept in while the keys are in files (hex, its owner's alone).
const SEED_FILE: &str = "identity.seed";

/// What is appended to the name of an identity folder from DSIP 1.0 when it is moved aside ([`upgrade_from_1`]).
pub const ASIDE: &str = ".dsip-1.0";

/// The file dsip-rs keeps an identity's key agreement key in (its secret and the delegation naming it).
const KEY_AGREEMENT_FILE: &str = "key-agreement.json";

/// What an item holds: both keys, each the hex of its 128 secret bytes (`KeyPair::secret_hex`); and the identity's key agreement key (§7.3, spec-gap 179), its secret hex and
/// the delegation naming it, when it has one.
#[derive(Serialize, Deserialize, PartialEq)]
struct Seeds {
    /// The identity key; none on a device that joined without it (A6, pairing).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    controller: Option<String>,
    /// The 32-byte seed the identity key was made from, hex ([`make_identity`]); none for a key made otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    seed: Option<String>,
    device: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    key_agreement: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    key_agreement_delegation: Option<String>,
    /// The secrets the key agreement key replaced, hex, the latest first: they open what was sealed to them (§7.3).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    key_agreement_retired: Vec<String>,
    /// The revoked devices the key was made to exclude, each with its `revoked_at` (§7.3, spec-gap 236).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    key_agreement_withheld: BTreeMap<String, i64>,
    /// The revoked devices the key is still to be replaced for (M§12.4, spec-gap 251).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    key_agreement_due: BTreeMap<String, i64>,
}

impl Seeds {
    fn of(id: &dsip_phone::Identity, seed: Option<String>) -> Seeds {
        Seeds {
            controller: id.controller.as_ref().map(|c| c.secret_hex()),
            seed,
            device: id.device.secret_hex(),
            key_agreement: id.key_agreement.as_ref().map(|k| hex(&k.secret)),
            key_agreement_delegation: id.key_agreement.as_ref().map(|k| k.delegation.frame()),
            key_agreement_retired: id.key_agreement.iter().flat_map(|k| &k.retired).map(|s| hex(s)).collect(),
            key_agreement_withheld: id.key_agreement.as_ref().map(|k| k.withheld.clone()).unwrap_or_default(),
            key_agreement_due: id.key_agreement.as_ref().map(|k| k.due.clone()).unwrap_or_default(),
        }
    }
}

/// Use the platform's store from now on, in this process; `false` where there is none (a Linux desktop without a
/// Secret Service), and the keys stay in files. Called once, at the start; later calls change nothing.
pub fn use_system_store() -> bool {
    static CHOSEN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CHOSEN.get_or_init(|| match system_store() {
        Ok(store) => {
            keyring_core::set_default_store(store);
            true
        }
        Err(e) => {
            tracing::info!("keys: no system store ({e}); identity keys stay in files their owner alone reads");
            false
        }
    })
}

#[cfg(target_os = "macos")]
fn system_store() -> keyring_core::Result<Arc<keyring_core::CredentialStore>> {
    // The login keychain: the data protection keychain needs a signed app's entitlements (A4c).
    Ok(apple_native_keyring_store::keychain::Store::new()?)
}

#[cfg(target_os = "ios")]
fn system_store() -> keyring_core::Result<Arc<keyring_core::CredentialStore>> {
    Ok(apple_native_keyring_store::protected::Store::new()?)
}

#[cfg(windows)]
fn system_store() -> keyring_core::Result<Arc<keyring_core::CredentialStore>> {
    Ok(windows_native_keyring_store::Store::new()?)
}

#[cfg(target_os = "android")]
fn system_store() -> keyring_core::Result<Arc<keyring_core::CredentialStore>> {
    // The Keystore wraps a SharedPreferences file's values; ndk_context is set up by the app's JNI init.
    Ok(android_native_keyring_store::Store::new()?)
}

#[cfg(all(target_os = "linux", not(target_os = "android")))]
fn system_store() -> keyring_core::Result<Arc<keyring_core::CredentialStore>> {
    let store = zbus_secret_service_keyring_store::Store::new()?;
    // A session bus with no Secret Service answers only when asked: ask now.
    use keyring_core::api::CredentialStoreApi;
    match store.build(SERVICE, "probe", None)?.get_secret() {
        Ok(_) | Err(keyring_core::Error::NoEntry) => Ok(store),
        Err(e) => Err(e),
    }
}

/// The item for the install whose device is `device`.
fn entry(device: &str) -> keyring_core::Result<keyring_core::Entry> {
    entry_in(SERVICE, device)
}

fn entry_in(service: &str, device: &str) -> keyring_core::Result<keyring_core::Entry> {
    // iOS: readable once the phone has been unlocked since it started (a push may wake it locked), this device only.
    if cfg!(target_os = "ios") {
        let mods: std::collections::HashMap<&str, &str> = [("access-policy", "after-first-unlock-this-device-only")].into();
        return keyring_core::Entry::new_with_modifiers(service, device, &mods);
    }
    keyring_core::Entry::new(service, device)
}

/// The most one item of the store is given. Windows' Credential Manager takes 2,560 bytes in a credential
/// (`CRED_MAX_CREDENTIAL_BLOB_SIZE`), and an identity's keys with its key agreement key and the delegation naming it
/// are longer than that, their signatures being post-quantum.
const PART: usize = 2048;

/// What an item says when its secret is kept in parts: this, then how many.
const IN_PARTS: &[u8] = b"dsip-parts:";

/// The item holding part `i` of `device`'s secret.
fn part(device: &str, i: usize) -> keyring_core::Result<keyring_core::Entry> {
    entry(&format!("{device}/{i}"))
}

/// Keep `secret` as `device`'s: in its item when it fits one ([`PART`]), and otherwise in as many items as it takes,
/// the device's own saying how many. The parts are written first, so the item names nothing that is not there; parts
/// left from a longer secret go.
fn put(device: &str, secret: &[u8]) -> keyring_core::Result<()> {
    let parts: Vec<&[u8]> = if secret.len() <= PART { vec![] } else { secret.chunks(PART).collect() };
    for (i, bytes) in parts.iter().enumerate() {
        part(device, i)?.set_secret(bytes)?;
    }
    match parts.len() {
        0 => entry(device)?.set_secret(secret)?,
        n => entry(device)?.set_secret(&[IN_PARTS, n.to_string().as_bytes()].concat())?,
    }
    forget_parts(device, parts.len());
    Ok(())
}

/// `device`'s secret as [`put`] kept it.
fn get(device: &str) -> keyring_core::Result<Vec<u8>> {
    let item = entry(device)?.get_secret()?;
    let Some(n) = item.strip_prefix(IN_PARTS) else { return Ok(item) };
    let n: usize = std::str::from_utf8(n).ok().and_then(|n| n.parse().ok()).ok_or_else(|| keyring_core::Error::BadEncoding(item.clone()))?;
    let mut secret = Vec::new();
    for i in 0..n {
        secret.extend(part(device, i)?.get_secret()?);
    }
    Ok(secret)
}

/// The parts of `device`'s secret from `from` on go, as far as there are any.
fn forget_parts(device: &str, from: usize) {
    for i in from.. {
        if !matches!(part(device, i).and_then(|p| p.delete_credential()), Ok(())) {
            break;
        }
    }
}

/// The secret of `device`'s item; one kept under the old name ([`OLD_SERVICE`]) is moved to [`SERVICE`] first:
/// written, read back, then the old one deleted.
fn secret_of(device: &str) -> keyring_core::Result<Vec<u8>> {
    match get(device) {
        Err(keyring_core::Error::NoEntry) => {}
        found => return found,
    }
    let old = entry_in(OLD_SERVICE, device)?;
    let secret = old.get_secret()?;
    put(device, &secret)?;
    if get(device)? == secret {
        let _ = old.delete_credential();
        tracing::info!("keys: {device} moved from {OLD_SERVICE} to {SERVICE}");
    }
    Ok(secret)
}

fn store_error(e: keyring_core::Error) -> Error {
    Error::Keys(e.to_string())
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn unhex(s: &str) -> Option<[u8; 32]> {
    let s = s.trim();
    let bytes: Option<Vec<u8>> = (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect();
    bytes?.try_into().ok()
}

fn read(dir: &Path, name: &str) -> Result<String, Error> {
    std::fs::read_to_string(dir.join(name)).map_err(|e| Error::Keys(format!("{}: {e}", dir.join(name).display())))
}

/// What `device`'s item holds, if this process uses a store and it has one.
fn stored(device: &str) -> Option<Seeds> {
    keyring_core::get_default_store()?;
    serde_json::from_slice(&secret_of(device).ok()?).ok()
}

/// The seed the identity key in `dir` was made from, as kept: in its file, or in `device`'s item.
fn kept_seed(dir: &Path, device: &str) -> Option<String> {
    match std::fs::read_to_string(dir.join(SEED_FILE)) {
        Ok(text) => Some(text.trim().to_string()),
        Err(_) => stored(device).and_then(|s| s.seed),
    }
}

/// The 32-byte seed the identity key of the identity in `dir` was made from: what a recovery code holds
/// ([`crate::backup`]). An error on a device without the identity key, and for a key not made from a seed this
/// device keeps (an identity folder made by another tool).
pub(crate) fn identity_seed(dir: &Path) -> Result<[u8; 32], Error> {
    let id = load_identity(dir)?;
    let key = id.identity_key()?.did();
    kept_seed(dir, &id.meta.device)
        .and_then(|t| unhex(&t))
        .filter(|seed| KeyPair::from_seed(*seed).did() == key)
        .ok_or_else(|| Error::Keys("this identity's key was not made from a seed this device keeps: it has no recovery code".into()))
}

/// Make an identity in `dir` under `display_name`: its identity key made from `seed` (a new random one when none is
/// given), a new device key and the delegation between them (§7.3, §7.4); the seed kept with the keys, and all of
/// them moved into the platform's store when this process uses one ([`ready_identity`]). Its DID.
///
/// Spec: none (infrastructure). Impl: the four seeds of the key come from the one as `KeyPair::from_seed` derives
/// them; how a holder makes its keys is its own (§7.3).
pub fn make_identity(dir: &Path, display_name: &str, seed: Option<[u8; 32]>) -> Result<String, Error> {
    if dir.join("identity.json").exists() {
        return Err(Error::Keys(format!("{} holds an identity already", dir.display())));
    }
    let seed = seed.unwrap_or_else(dsip_core::keys::random);
    let controller = KeyPair::from_seed(seed);
    let io = |what: &Path, e: std::io::Error| Error::Keys(format!("{}: {e}", what.display()));
    // dsip-phone makes a device of the identity whose key a folder holds: here, a folder made to hold only that key
    let src = dir.with_extension("making");
    let _ = std::fs::remove_dir_all(&src);
    let made = (|| -> Result<String, Error> {
        dsip_phone::Identity::init(&src, display_name, None, None)?;
        std::fs::write(src.join("controller.key"), controller.secret_hex()).map_err(|e| io(&src, e))?;
        let id = dsip_phone::Identity::init(dir, display_name, None, Some(&src))?;
        std::fs::write(dir.join(SEED_FILE), hex(&seed)).map_err(|e| io(dir, e))?;
        restrict_files(dir)?;
        Ok(id.meta.identity)
    })();
    let _ = std::fs::remove_dir_all(&src);
    let did = made?;
    if did != controller.did() {
        return Err(Error::Keys("the identity made is not the seed's".into()));
    }
    ready_identity(dir);
    Ok(did)
}

/// Carry the install in `dir` from DSIP 1.0 to 2.0, when it is one (its device is a `did:key`): the folder is moved
/// aside whole (its name and [`ASIDE`]; nothing in it is deleted, and nothing in it is read again), and a 2.0
/// identity is made in `dir` from the seed of the 1.0 identity key, under the same name, with the person's own
/// profile choices. So the person keeps their name and their recovery code, and has a new DID, no contacts and no
/// conversations: a `did:key` has no 2.0 form, and nothing a 1.0 peer or server held is of use to a 2.0 one.
///
/// A device that had joined the identity without its key (pairing) has no seed: its folder is moved aside and `dir`
/// is left without an identity, to be set up again. Whether anything was moved.
///
/// Spec: none (infrastructure). Impl: deriving the 2.0 key from the 1.0 seed is this app's choice (user decision,
/// 2026-12-08); nothing on the wire shows it.
pub fn upgrade_from_1(dir: &Path) -> Result<bool, Error> {
    let Ok(text) = std::fs::read_to_string(dir.join("identity.json")) else { return Ok(false) };
    let meta: IdentityMeta = serde_json::from_str(&text).map_err(|e| Error::Keys(format!("identity.json: {e}")))?;
    if !meta.device.starts_with("did:key:") {
        return Ok(false);
    }
    // the 1.0 identity key was one seed: in its file, or in the item of the 1.0 device
    let seed = std::fs::read_to_string(dir.join("controller.key")).ok().or_else(|| stored(&meta.device).and_then(|s| s.controller)).and_then(|t| unhex(&t));
    let name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let aside = (1..).map(|n| dir.with_file_name(if n == 1 { format!("{name}{ASIDE}") } else { format!("{name}{ASIDE}-{n}") })).find(|p| !p.exists()).expect("a free name");
    std::fs::rename(dir, &aside).map_err(|e| Error::Keys(format!("moving {} aside: {e}", dir.display())))?;
    tracing::info!("keys: the DSIP 1.0 install of {} is moved to {}", meta.identity, aside.display());
    let Some(seed) = seed else {
        tracing::warn!("keys: this device held no identity key of {}: it is set up again", meta.identity);
        return Ok(true);
    };
    let did = make_identity(dir, &meta.display_name, Some(seed))?;
    // the person's own choices of name and picture are theirs whatever the protocol's version
    let _ = std::fs::copy(aside.join(crate::profile::PROFILE_FILE), dir.join(crate::profile::PROFILE_FILE));
    tracing::info!("keys: {} is now {did}", meta.identity);
    Ok(true)
}

/// Whether the identity in `dir` still keeps its keys in files.
fn in_files(dir: &Path) -> bool {
    KEY_FILES.iter().any(|f| dir.join(f).exists())
}

/// The identity in `dir`: its keys from the files there, or from the store.
pub fn load_identity(dir: &Path) -> Result<dsip_phone::Identity, Error> {
    if in_files(dir) || keyring_core::get_default_store().is_none() {
        return Ok(dsip_phone::Identity::load(dir)?);
    }
    let meta: IdentityMeta = serde_json::from_str(&read(dir, "identity.json")?).map_err(|e| Error::Keys(format!("identity.json: {e}")))?;
    let delegation = Envelope::from_frame(&read(dir, "delegation.json")?).map_err(|e| Error::Keys(format!("delegation.json: {e:?}")))?;
    let secret = secret_of(&meta.device).map_err(|e| match e {
        keyring_core::Error::NoEntry => Error::Keys(format!("the keys of {} are not in this device's store", meta.device)),
        e => store_error(e),
    })?;
    let seeds: Seeds = serde_json::from_slice(&secret).map_err(|e| Error::Keys(format!("the stored keys: {e}")))?;
    let key = |s: &str| KeyPair::from_hex(s).ok_or_else(|| Error::Keys("the stored keys are not keys".into()));
    let controller = seeds.controller.as_deref().map(key).transpose()?;
    let device = key(&seeds.device)?;
    if device.did() != meta.device {
        return Err(Error::Keys(format!("the stored device key is not {}'s", meta.device)));
    }
    let key_agreement = match (&seeds.key_agreement, &seeds.key_agreement_delegation) {
        (Some(secret), Some(frame)) => Some(KeyAgreement {
            secret: unhex(secret).ok_or_else(|| Error::Keys("the stored key agreement key is not a key".into()))?,
            delegation: Envelope::from_frame(frame).map_err(|e| Error::Keys(format!("the stored key agreement delegation: {e:?}")))?,
            retired: seeds.key_agreement_retired.iter().map(|s| unhex(s)).collect::<Option<_>>()
                .ok_or_else(|| Error::Keys("a stored key agreement key that was replaced is not a key".into()))?,
            withheld: seeds.key_agreement_withheld.clone(),
            due: seeds.key_agreement_due.clone(),
        }),
        _ => None,
    };
    let key_agreement = later_of(key_agreement, left_in_file(dir)?);
    Ok(dsip_phone::Identity { dir: dir.to_path_buf(), controller, device, delegation, meta, key_agreement })
}

/// The key agreement key in the file dsip-rs writes one to, when there is one: a running phone replaces its key there
/// first (`Phone::key_agreement`), and [`keep_key_agreement`] moves it into the store. An app that stopped in between
/// finds it here.
fn left_in_file(dir: &Path) -> Result<Option<KeyAgreement>, Error> {
    match std::fs::read_to_string(dir.join(KEY_AGREEMENT_FILE)) {
        Ok(text) => serde_json::from_str(&text).map(Some).map_err(|e| Error::Keys(format!("{KEY_AGREEMENT_FILE}: {e}"))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Error::Keys(format!("{KEY_AGREEMENT_FILE}: {e}"))),
    }
}

/// The one of the two whose delegation was issued later (§7.3 "A sender never goes back"); the file's when they are
/// as old, since it holds at least what the store does.
fn later_of(stored: Option<KeyAgreement>, file: Option<KeyAgreement>) -> Option<KeyAgreement> {
    let issued = |k: &KeyAgreement| crate::messaging::issued_at(&k.delegation);
    match (stored, file) {
        (Some(s), Some(f)) => Some(if issued(&f) >= issued(&s) { f } else { s }),
        (s, f) => f.or(s),
    }
}

/// Keep `ka`, the key agreement key the running phone replaced its own with, where the identity's keys are ([`keep`]).
pub(crate) fn keep_key_agreement(dir: &Path, ka: KeyAgreement) -> Result<(), Error> {
    let mut id = load_identity(dir)?;
    id.key_agreement = Some(ka);
    keep(dir, &id)
}

/// The key files readable by their owner alone (Unix; dsip-rs writes them under the umask).
fn restrict_files(dir: &Path) -> Result<(), Error> {
    #[cfg(unix)]
    for f in KEY_FILES.iter().chain([&SEED_FILE]) {
        use std::os::unix::fs::PermissionsExt;
        let path = dir.join(f);
        if path.exists() {
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).map_err(|e| Error::Keys(format!("{f}: {e}")))?;
        }
    }
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

/// Move the keys of the identity in `dir` from its files into the store: written, read back, then the files removed.
/// Whether they are in the store now (`false`: no store in this process, and the files stay, their owner's alone).
pub fn secure_identity(dir: &Path) -> Result<bool, Error> {
    if keyring_core::get_default_store().is_none() {
        restrict_files(dir)?;
        return Ok(false);
    }
    if !in_files(dir) {
        // moved already: they must be there, and a key agreement key left in its file since goes to them
        let id = load_identity(dir)?;
        if dir.join(KEY_AGREEMENT_FILE).exists() {
            keep(dir, &id)?;
        }
        return Ok(true);
    }
    let id = dsip_phone::Identity::load(dir)?;
    store(dir, &id)?;
    for f in KEY_FILES.iter().chain([&KEY_AGREEMENT_FILE, &SEED_FILE]) {
        match std::fs::remove_file(dir.join(f)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(Error::Keys(format!("{f}: {e}"))),
            _ => {}
        }
    }
    tracing::info!("keys: {} moved into the system store", id.meta.device);
    Ok(true)
}

/// Write the keys of `id` (the identity in `dir`) to its item, with the seed kept for its identity key, and read
/// them back.
fn store(dir: &Path, id: &dsip_phone::Identity) -> Result<(), Error> {
    let seeds = Seeds::of(id, kept_seed(dir, &id.meta.device));
    put(&id.meta.device, &serde_json::to_vec(&seeds).expect("JSON")).map_err(store_error)?;
    let back: Seeds = get(&id.meta.device).ok().and_then(|s| serde_json::from_slice(&s).ok()).ok_or_else(|| Error::Keys("the store did not give the keys back".into()))?;
    if back != seeds {
        return Err(Error::Keys("the store gave other keys back".into()));
    }
    Ok(())
}

/// After dsip-rs changed the identity in `dir` (`id`: a key agreement key issued, a move to `did:web`), keep its keys
/// where they are: where they are in the store, the store's item is written again and the key agreement file dsip-rs
/// wrote goes; where they are in files, those stay, their owner's alone.
pub(crate) fn keep(dir: &Path, id: &dsip_phone::Identity) -> Result<(), Error> {
    if !in_files(dir) && keyring_core::get_default_store().is_some() {
        store(dir, id)?;
        match std::fs::remove_file(dir.join(KEY_AGREEMENT_FILE)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(Error::Keys(format!("{KEY_AGREEMENT_FILE}: {e}"))),
            _ => {}
        }
    }
    Ok(())
}

/// Give the identity in `dir` a key agreement key, when it has none (A6c; core §7.3, spec-gap 179): the first secret
/// derived from its identity key, so every device holding that key holds the same one, and the identity's delegation
/// naming it. What is sealed to the identity then opens with it, and its hint carries the delegation. Kept where the
/// identity's keys are: the store, or `key-agreement.json`, its owner's alone. Whether one was issued.
pub fn ensure_key_agreement(dir: &Path) -> Result<bool, Error> {
    let mut id = load_identity(dir)?;
    if id.key_agreement.is_some() {
        return Ok(false);
    }
    let secret = id.derived_key_agreement_secret(0)?;
    id.issue_key_agreement(secret, dsip_transport::now_s())?;
    keep(dir, &id)?;
    tracing::info!("keys: {} has a key agreement key", id.meta.identity);
    Ok(true)
}

/// [`secure_identity`], and where the store refuses (a build without the entitlements a keychain wants, a store that
/// fails), the keys left in their files, their owner's alone, and the reason logged.
pub fn secure_or_keep(dir: &Path) {
    if let Err(e) = secure_identity(dir) {
        tracing::warn!("keys: the identity's keys stay in files: {e}");
        if let Err(e) = restrict_files(dir) {
            tracing::warn!("keys: {e}");
        }
    }
}

/// What every start, and every identity made or restored here, goes through: an install from DSIP 1.0 carried over
/// ([`upgrade_from_1`]), the keys moved into the store ([`secure_or_keep`]), and a key agreement key issued when
/// there is none ([`ensure_key_agreement`]; its failure is logged, and what is sealed to the identity keeps opening
/// with the derived key).
pub fn ready_identity(dir: &Path) {
    match upgrade_from_1(dir) {
        // the identity made in its place went through here itself; with none made there is nothing to ready
        Ok(true) => return,
        Ok(false) => {}
        Err(e) => tracing::warn!("keys: carrying {} over from DSIP 1.0: {e}", dir.display()),
    }
    secure_or_keep(dir);
    if let Err(e) = ensure_key_agreement(dir) {
        tracing::warn!("keys: no key agreement key for {}: {e}", dir.display());
    }
}

/// Forget the stored keys of the install whose device is `device` (its identity removed from this device).
pub fn forget_keys(device: &str) -> Result<(), Error> {
    if keyring_core::get_default_store().is_none() {
        return Ok(());
    }
    forget_parts(device, 0);
    match entry(device).and_then(|e| e.delete_credential()) {
        Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
        Err(e) => Err(store_error(e)),
    }
}

/// Delete the identity in `dir` from this device: its keys in the store, then the folder and all it holds. Refused for
/// a folder that holds no identity.
pub fn delete_identity(dir: &Path) -> Result<(), Error> {
    let meta: IdentityMeta = serde_json::from_str(&read(dir, "identity.json")?).map_err(|e| Error::Keys(format!("identity.json: {e}")))?;
    forget_keys(&meta.device)?;
    std::fs::remove_dir_all(dir).map_err(|e| Error::Keys(format!("{}: {e}", dir.display())))
}

/// Tests that touch keyring's process-wide default store, or make identities while another may: one at a time.
#[cfg(test)]
pub(crate) static STORE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_move_into_the_store_and_load_from_it() {
        let _one = STORE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("dsip-app-keys-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let made = dsip_phone::Identity::init(&dir, "Ann", None, None).unwrap();
        // no store chosen: files, as before, their owner's alone; a key agreement key issued beside them
        assert!(!secure_identity(&dir).unwrap());
        assert!(ensure_key_agreement(&dir).unwrap());
        assert!(!ensure_key_agreement(&dir).unwrap(), "once");
        let ka = load_identity(&dir).unwrap().key_agreement.expect("issued");
        assert_eq!(ka.secret, made_with(&dir).derived_key_agreement_secret(0).unwrap());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(dir.join("controller.key")).unwrap().permissions().mode() & 0o777, 0o600);
        }
        assert_eq!(load_identity(&dir).unwrap().device.did(), made.device.did());

        keyring_core::set_default_store(keyring_core::mock::Store::new().unwrap());
        assert!(secure_identity(&dir).unwrap());
        assert!(!dir.join("controller.key").exists() && !dir.join("device.key").exists(), "the files are gone");
        let loaded = load_identity(&dir).unwrap();
        assert_eq!((loaded.identity_key().unwrap().did(), loaded.device.did()), (made.identity_key().unwrap().did(), made.device.did()));
        assert_eq!(loaded.delegation.frame(), made.delegation.frame());
        assert!(!dir.join(KEY_AGREEMENT_FILE).exists(), "the key agreement key moved too");
        assert_eq!(loaded.key_agreement.map(|k| (k.secret, k.delegation.frame())), Some((ka.secret, ka.delegation.frame())));
        assert!(secure_identity(&dir).unwrap(), "moved already");

        // an item kept under the app's old id: found there, moved to the new name, the old one gone
        let device = made.device.did();
        let secret = get(&device).unwrap();
        // with its key agreement key and the delegation naming it, more than Windows takes in one credential: in parts
        assert!(secret.len() > 2560, "{} bytes", secret.len());
        assert!(entry(&device).unwrap().get_secret().unwrap().starts_with(IN_PARTS));
        assert!((0..secret.len().div_ceil(PART)).all(|i| part(&device, i).unwrap().get_secret().unwrap().len() <= PART));
        forget_keys(&device).unwrap();
        assert!(matches!(part(&device, 0).unwrap().get_secret(), Err(keyring_core::Error::NoEntry)), "the parts go with the item");
        entry_in(OLD_SERVICE, &device).unwrap().set_secret(&secret).unwrap();
        assert_eq!(load_identity(&dir).unwrap().device.did(), device);
        assert_eq!(get(&device).unwrap(), secret);
        assert!(matches!(entry_in(OLD_SERVICE, &device).unwrap().get_secret(), Err(keyring_core::Error::NoEntry)));

        forget_keys(&made.device.did()).unwrap();
        assert!(matches!(load_identity(&dir), Err(Error::Keys(m)) if m.contains("not in this device's store")));

        // deleted from this device: the keys in the store too
        put(&device, &secret).unwrap();
        delete_identity(&dir).unwrap();
        assert!(!dir.exists() && matches!(get(&device), Err(keyring_core::Error::NoEntry)));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(delete_identity(&dir).is_err() && dir.exists(), "a folder that holds no identity is left");
        keyring_core::unset_default_store();
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_secret_longer_than_one_item_is_kept_in_parts_and_a_shorter_one_after_it_leaves_none() {
        let _one = STORE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        keyring_core::set_default_store(keyring_core::mock::Store::new().unwrap());
        let (device, long) = ("did:dsip:parts", (0..PART * 2 + 7).map(|i| i as u8).collect::<Vec<u8>>());
        put(device, &long).unwrap();
        assert_eq!(entry(device).unwrap().get_secret().unwrap(), b"dsip-parts:3");
        assert_eq!(get(device).unwrap(), long);
        // one that fits: the item itself, as before there were parts, and the parts gone
        put(device, b"{}").unwrap();
        assert_eq!(entry(device).unwrap().get_secret().unwrap(), b"{}");
        assert_eq!(get(device).unwrap(), b"{}");
        assert!(matches!(part(device, 0).unwrap().get_secret(), Err(keyring_core::Error::NoEntry)));
        // a part that is not there is an error, not half a secret
        put(device, &long).unwrap();
        part(device, 1).unwrap().delete_credential().unwrap();
        assert!(get(device).is_err());
        forget_keys(device).unwrap();
        keyring_core::unset_default_store();
    }

    /// Windows' own store takes what the app keeps: the limit this is for (2,560 bytes a credential) is its.
    #[cfg(windows)]
    #[test]
    fn the_credential_manager_keeps_a_secret_longer_than_one_credential() {
        let _one = STORE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        keyring_core::set_default_store(system_store().unwrap());
        let device = format!("did:dsip:test-{}", std::process::id());
        let long: Vec<u8> = (0..6000).map(|i| b'a' + (i % 26) as u8).collect();
        assert!(entry(&device).unwrap().set_secret(&long).is_err(), "one credential does not take it");
        put(&device, &long).unwrap();
        assert_eq!(get(&device).unwrap(), long);
        forget_keys(&device).unwrap();
        assert!(matches!(get(&device), Err(keyring_core::Error::NoEntry)));
        keyring_core::unset_default_store();
    }

    #[test]
    fn an_identity_key_is_made_from_a_seed_which_is_kept_with_the_keys() {
        let _one = STORE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("dsip-app-keys-seed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let seed = [9u8; 32];
        let did = make_identity(&dir, "Ann", Some(seed)).unwrap();
        assert_eq!(did, KeyPair::from_seed(seed).did(), "the key the seed makes");
        assert!(did.starts_with("did:dsip:"));
        assert_eq!(identity_seed(&dir).unwrap(), seed);
        assert!(matches!(make_identity(&dir, "Ann", None), Err(Error::Keys(m)) if m.contains("already")));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(dir.join(SEED_FILE)).unwrap().permissions().mode() & 0o777, 0o600);
        }
        // into the store: the seed goes with the keys, its file with theirs, and a later change keeps it
        keyring_core::set_default_store(keyring_core::mock::Store::new().unwrap());
        assert!(secure_identity(&dir).unwrap());
        assert!(!dir.join(SEED_FILE).exists() && !dir.join("controller.key").exists());
        assert_eq!(identity_seed(&dir).unwrap(), seed);
        keep(&dir, &load_identity(&dir).unwrap()).unwrap();
        assert_eq!(identity_seed(&dir).unwrap(), seed);
        keyring_core::unset_default_store();

        // a key not made from a seed (an identity folder another tool made) has no recovery code, and says so
        let other = dir.with_extension("other");
        let _ = std::fs::remove_dir_all(&other);
        dsip_phone::Identity::init(&other, "Bob", None, None).unwrap();
        assert!(matches!(identity_seed(&other), Err(Error::Keys(m)) if m.contains("no recovery code")));
        // one made without a seed given has a random one
        let third = dir.with_extension("third");
        let _ = std::fs::remove_dir_all(&third);
        let did3 = make_identity(&third, "Cy", None).unwrap();
        assert_eq!(KeyPair::from_seed(identity_seed(&third).unwrap()).did(), did3);
        assert_ne!(did3, did);
        for d in [dir, other, third] {
            std::fs::remove_dir_all(d).unwrap();
        }
    }

    #[test]
    fn an_install_from_dsip_1_is_moved_aside_and_its_identity_made_again_from_the_same_seed() {
        let _one = STORE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let base = std::env::temp_dir().join(format!("dsip-app-keys-upgrade-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let dir = base.join("identity");
        let seed = [3u8; 32];
        // what a 1.0 install kept: did:key DIDs, one seed a key, and what it knew of others
        let old = |dir: &Path, controller: bool| {
            std::fs::create_dir_all(dir.join("messaging")).unwrap();
            let meta = r#"{"identity": "did:key:z6MkOldIdentity", "device": "did:key:z6MkOldDevice", "display_name": "Ann"}"#;
            std::fs::write(dir.join("identity.json"), meta).unwrap();
            if controller {
                std::fs::write(dir.join("controller.key"), hex(&seed)).unwrap();
            }
            std::fs::write(dir.join("device.key"), hex(&[4u8; 32])).unwrap();
            std::fs::write(dir.join("delegation.json"), "{}").unwrap();
            std::fs::write(dir.join(crate::NAMES_FILE), r#"{"did:key:z6MkBob": "Bob"}"#).unwrap();
            std::fs::write(dir.join(crate::profile::PROFILE_FILE), r#"{"send_on_introduction": true}"#).unwrap();
            std::fs::write(dir.join("messaging").join("state.db"), "1.0").unwrap();
        };
        old(&dir, true);
        ready_identity(&dir);
        let aside = base.join(format!("identity{ASIDE}"));
        assert!(aside.join("messaging").join("state.db").exists() && aside.join(crate::NAMES_FILE).exists(), "moved whole, nothing deleted");
        let id = load_identity(&dir).unwrap();
        assert_eq!(id.meta.identity, KeyPair::from_seed(seed).did(), "the 2.0 identity of the same seed");
        assert_eq!(id.meta.display_name, "Ann");
        assert!(id.meta.device.starts_with("did:dsip:") && id.key_agreement.is_some(), "ready to run");
        assert_eq!(identity_seed(&dir).unwrap(), seed, "the recovery code is the one it was");
        assert!(dir.join(crate::profile::PROFILE_FILE).exists(), "the person's own choices come along");
        assert!(!dir.join(crate::NAMES_FILE).exists() && !dir.join("messaging").exists(), "nothing of 1.0's peers does");
        assert!(!upgrade_from_1(&dir).unwrap(), "once");

        // a second 1.0 install at the same place is moved beside the first; one that held no identity key (it had
        // joined) has no seed, and is left to be set up again
        std::fs::remove_dir_all(&dir).unwrap();
        old(&dir, false);
        assert!(upgrade_from_1(&dir).unwrap());
        assert!(base.join(format!("identity{ASIDE}-2")).join("identity.json").exists());
        assert!(!dir.exists(), "no identity here now");
        assert!(!upgrade_from_1(&dir).unwrap());
        std::fs::remove_dir_all(base).unwrap();
    }

    /// The identity in `dir` as its files hold it (for the secret it derives).
    fn made_with(dir: &Path) -> dsip_phone::Identity {
        dsip_phone::Identity::load(dir).unwrap()
    }

    #[test]
    fn hex_round_trips() {
        let seed = [7u8; 32];
        assert_eq!(unhex(&hex(&seed)), Some(seed));
        assert_eq!(unhex("zz"), None);
    }
}
