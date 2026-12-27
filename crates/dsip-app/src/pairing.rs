//! Another device of an identity, without the identity key (app plan A6, decision 5 (a)): the new device holds its own
//! key, the identity's delegation of it (§7.4), and the identity's key agreement key (§7.3), and nothing that signs as
//! the identity. Through no server:
//!
//! 1. [`start`], on the new device: its device key, kept in `pairing.json` until it is done, and a **join code**,
//!    `DSIPJ3-` and the device's `did:dsip` with a checksum: short enough to type, and a QR. A `did:dsip` is the hash
//!    of the device's key record (§7.2), so the code names the device's keys without carrying them: DSIP 2.0's are
//!    3.2 KB, where 1.0's fitted in the code (`DSIPJ1-`).
//! 2. The **device card** ([`card`]), `DSIPD2-` and base64url of the device's key record, its MLS key and the
//!    device's signature over that: what the other device needs to delegate it and to seal to it, about 10 KB. It is
//!    checked against the join code (the record hashes to the DID, and its key signed the card), so it needs no
//!    trusted path: the other device fetches it over the local network (the handoff, below), or it is pasted after
//!    the join code ([`full_join`]: `DSIPJ3-…/DSIPD2-…`).
//! 3. [`welcome`], on a device holding the identity key: the identity's delegation of that device, and the key
//!    agreement secret sealed to the key agreement key of the device's record (HPKE over X-Wing, §10.4's suite), as a
//!    **welcome code**, `DSIPW3-` and base64url of a JSON object compressed with DEFLATE (RFC 1951): about 20 KB,
//!    which is sent over the handoff or pasted, and is no longer a QR or typed.
//! 4. [`finish`], on the new device: the secret opened, the delegation checked, and the device joined
//!    (`Identity::join`), its keys moved into the store.
//!
//! [`check_code`] is the same on both screens: the new device's DID, shortened, for the person to compare. The device
//! holding the identity shows it ([`look`]) and welcomes nothing until the person says that they match.
//!
//! **The handoff.** The new device listens on the local network while it shows its join code ([`Handoff`]), and the
//! join code's QR form carries where, and a secret made for this pairing: `DSIPJ3-…/K<secret>/192.168.1.20:40123`,
//! each part after a `/` (still QR's alphanumeric mode). A device that scans it asks there for the device card, and
//! then [`send`]s the welcome code there. Between devices on different networks both are pasted.
//!
//! **The invitation.** That needs the device holding the identity to scan, and a desktop has no camera. So it can
//! invite instead ([`Invite`]): it listens, and shows a QR code of a secret and of where,
//! `DSIPH2-<secret>/192.168.1.5:40124`. The new device scans that and [`ask`]s there with its join code and card. The
//! person compares the check codes and says so on the inviting device ([`Invite::welcome`]), which only then makes
//! the welcome code and answers with it. An invitation is good for one device.
//!
//! **The secret** stands for having seen the other device's screen, and is never sent. On a connection the listening
//! device first sends a nonce; every line after it is sealed (XChaCha20-Poly1305) under a key derived from the secret
//! and that nonce, and says what it is ([`Channel`]). So a device that did not see the QR code can neither ask for
//! anything, nor hand anything over, nor read what passes. The listener takes one welcome code.
//!
//! App versions before 0.12.1 had `DSIPJ2-` and `DSIPH1-` codes; the two do not pair, and say so.
//!
//! Spec: none (infrastructure). §7.3–§7.4 say what the device ends holding; how it receives it is the identity's own.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use dsip_core::envelope::Envelope;
use dsip_core::keys::KeyPair;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::Error;

const JOIN: &str = "DSIPJ3";
/// The device card's prefix.
const CARD: &str = "DSIPD2-";
/// What the device signs its card's keys after.
const CARD_SIGNED: &[u8] = b"dsip pairing device card v2\0";
/// The welcome code's prefix: its JSON compressed.
const WELCOME: &str = "DSIPW3-";
/// The most a welcome code's JSON may decompress to: it is about 20 KiB; more is not a welcome code.
const WELCOME_MAX: usize = 64 * 1024;
const INFO: &[u8] = b"dsip pairing v2";
/// The most a welcome code or a device card sent over the handoff may be.
const SENT_MAX: usize = 96 * 1024;
/// The most addresses a join code's QR form carries.
const ADDRESSES_MAX: usize = 4;
/// How long a handoff connection may take, at each step.
const STEP: Duration = Duration::from_secs(5);
const PENDING: &str = "pairing.json";
/// An invitation's prefix (see the module's "invitation").
const INVITE: &str = "DSIPH2";
/// What a device of an older app version needs.
const TOO_OLD: &str = "the other device has an older version of the app: update both to 0.12.1 or later";
/// How long a connection may take to say what it has to say, in all.
const TURN: Duration = Duration::from_secs(10);
/// How long the new device waits for the person to compare the check codes on the inviting one.
const ANSWER: Duration = Duration::from_secs(180);

fn bad(why: impl Into<String>) -> Error {
    Error::Keys(why.into())
}

fn checksum(body: &[u8]) -> [u8; 2] {
    use sha2::Digest;
    let d = sha2::Sha256::digest(body);
    [d[0], d[1]]
}

/// What the new device keeps until it is done: its device key (`KeyPair::secret_hex`).
#[derive(Serialize, Deserialize)]
struct Pending {
    device: String,
    /// What the device calls itself, for the identity's list of its devices.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
}

/// A code as typed, in capitals, without the spaces and dashes between groups.
fn normal(code: &str) -> String {
    code.to_ascii_uppercase().chars().filter(|c| !c.is_whitespace() && *c != '-').collect()
}

/// The device's key, shortened for the person to compare on both screens: the first twelve characters of its DID's hash
/// (60 bits), in fours.
pub fn check_code(device_did: &str) -> String {
    let hash = device_did.strip_prefix(dsip_core::did::DID_DSIP).unwrap_or(device_did);
    let short: Vec<char> = hash.chars().take(12).collect();
    short.chunks(4).map(|c| c.iter().collect::<String>()).collect::<Vec<_>>().join("-")
}

fn kept(dir: &Path) -> Result<Pending, Error> {
    std::fs::read(dir.join(PENDING))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .ok_or_else(|| bad("this device has not started joining (no join code was made here)"))
}

/// The device starting to join in `dir`, from what [`start`] kept.
fn pending(dir: &Path) -> Result<KeyPair, Error> {
    let pending = kept(dir)?;
    KeyPair::from_hex(&pending.device).ok_or_else(|| bad(format!("{PENDING} is damaged: start again")))
}

/// The new device's first step: its device key, kept in `dir` (the identity folder it will join into, which must not
/// hold an identity yet), and the join code to give the other device. Its check code too. `name` is what the device is
/// called in the identity's list of its devices ("Ann's phone").
pub fn start(dir: &Path, name: &str) -> Result<(String, String), Error> {
    if dir.join("identity.json").exists() {
        return Err(bad(format!("{} holds an identity already", dir.display())));
    }
    std::fs::create_dir_all(dir).map_err(|e| bad(format!("{}: {e}", dir.display())))?;
    let device = KeyPair::generate();
    let pending = Pending { device: device.secret_hex(), name: crate::devices::shown_name(name) };
    let path = dir.join(PENDING);
    std::fs::write(&path, serde_json::to_vec(&pending).expect("JSON")).map_err(|e| bad(format!("{PENDING}: {e}")))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).map_err(|e| bad(format!("{PENDING}: {e}")))?;
    }
    Ok((join_code(&device), check_code(&device.did())))
}

/// The join code of `device`: `DSIPJ3-`, its `did:dsip`'s 52 characters and four of a checksum, in groups of five.
fn join_code(device: &KeyPair) -> String {
    let did = device.did();
    let name = did.strip_prefix(dsip_core::did::DID_DSIP).expect("a device key's DID is a did:dsip").to_ascii_uppercase();
    let text = format!("{name}{}", data_encoding::BASE32_NOPAD.encode(&checksum(name.as_bytes())));
    let groups: Vec<&str> = text.as_bytes().chunks(5).map(|c| std::str::from_utf8(c).expect("base32")).collect();
    format!("{JOIN}-{}", groups.join("-"))
}

/// The device a join code names (in its QR or pasted form too: what follows the code is not read here).
fn read_join(code: &str) -> Result<String, Error> {
    let text = normal(code.split('/').next().unwrap_or_default());
    let text = text.strip_prefix(JOIN).ok_or_else(|| {
        if text.starts_with("DSIPJ1") {
            bad("a join code of DSIP 1.0 (DSIPJ1-): the device joining needs the app's current version")
        } else if text.starts_with("DSIPJ2") {
            bad(TOO_OLD)
        } else {
            bad("not a join code (it starts DSIPJ3-)")
        }
    })?;
    // the 52 base32 characters of a did:dsip, and four of the checksum
    let ok = text.len() == 56 && text.is_ascii() && data_encoding::BASE32_NOPAD.decode(&text.as_bytes()[52..]).is_ok_and(|sum| sum == checksum(&text.as_bytes()[..52]));
    if !ok {
        return Err(bad("the join code is mistyped or incomplete"));
    }
    Ok(format!("{}{}", dsip_core::did::DID_DSIP, text[..52].to_ascii_lowercase()))
}

/// The device card of the device starting to join in `dir`: its key record and its MLS key, signed (see the
/// module's 2).
pub fn card(dir: &Path) -> Result<String, Error> {
    let device = pending(dir)?;
    let mls = device.mls_public();
    let name = kept(dir)?.name.unwrap_or_default();
    let sig = device.sign(&card_signed(device.record(), &mls, &name));
    let card = json!({"name": name, "record": device.record_b64(), "mls": dsip_core::b64::encode(&mls), "sig": dsip_core::b64::encode(&sig)});
    Ok(format!("{CARD}{}", dsip_core::b64::encode(card.to_string().as_bytes())))
}

/// What a card's signature is over: its label, the key record and the MLS key, which have one length each, and the
/// name.
fn card_signed(record: &[u8], mls: &[u8], name: &str) -> Vec<u8> {
    [CARD_SIGNED, record, mls, name.as_bytes()].concat()
}

/// `join_code` in the form to paste on the other device when the two are not on one network: the code, then the
/// device card after a `/`.
pub fn full_join(dir: &Path, join_code: &str) -> Result<String, Error> {
    Ok(format!("{}/{}", join_code.split('/').next().unwrap_or_default().trim(), card(dir)?))
}

/// The key record, MLS key and name in `card`, when they are `device`'s: the record hashes to its DID (§7.2), and its key
/// signed both. The DID does not name the MLS key: without the signature the identity could be brought to delegate
/// this device with another's.
fn read_card(card: &str, device: &str) -> Result<(Vec<u8>, Vec<u8>, String), Error> {
    let text = card.trim().strip_prefix(CARD).ok_or_else(|| bad(if card.contains("DSIPD1-") { TOO_OLD } else { "not a device card (it starts DSIPD2-)" }))?;
    let c: Value = dsip_core::b64::decode(text).and_then(|b| serde_json::from_slice(&b).ok()).ok_or_else(|| bad("the device card is incomplete"))?;
    let bytes = |k: &str| c[k].as_str().and_then(dsip_core::b64::decode).unwrap_or_default();
    let (record, mls) = (bytes("record"), bytes("mls"));
    if !dsip_core::did::is_key_record(&record) || dsip_core::did::did_from_record(&record) != device {
        return Err(bad("the device card is not the join code's device's"));
    }
    if mls.len() != dsip_core::delegation::MLS_KEY_LEN {
        return Err(bad("the device card holds no MLS key"));
    }
    let signer = dsip_core::did::record_keys(device, &record).map(|(sig, _)| sig);
    if !signer.is_some_and(|k| dsip_core::keys::verify(k, &card_signed(&record, &mls, c["name"].as_str().unwrap_or_default()), &bytes("sig"))) {
        return Err(bad("the device card is not signed by the device it is of"));
    }
    Ok((record, mls, c["name"].as_str().unwrap_or_default().to_string()))
}

/// The first part of `join` that is a device card.
fn pasted_card(join: &str) -> Option<&str> {
    join.split('/').skip(1).map(str::trim).find(|p| p.starts_with("DSIPD"))
}

/// The device whose join code is `join`, looked at before anything is made for it: the code with its device card, for
/// [`welcome`], and its check code, for the person to compare with the one the new device shows. The card is the one
/// pasted after the code, else the one the device gives at the addresses the code's QR form carries.
pub fn look(join: &str) -> Result<(String, String), Error> {
    let device = read_join(join)?;
    let card = match pasted_card(join) {
        Some(card) => card.to_string(),
        None => fetch_card(join)?,
    };
    read_card(&card, &device)?;
    Ok((format!("{}/{card}", join.split('/').next().unwrap_or_default().trim()), check_code(&device)))
}

fn fetch_card(join: &str) -> Result<String, Error> {
    let (addresses, secret) = (join_addresses(join), join_secret(join));
    let Some(secret) = secret.filter(|_| !addresses.is_empty()) else {
        return Err(bad("the join code alone does not carry the device's keys: scan its QR code on the same network, or paste the whole of what the new device copies"));
    };
    first_of(&addresses, |a| {
        let mut ch = Channel::connect(a, secret)?;
        ch.send("card?", "")?;
        ch.recv("card", TURN)
    })
    .map(|(card, _)| card)
}

/// What `with` got from the first of `addresses` it got something from, and that address; else why the last gave
/// nothing. Only addresses of a local network are asked: a code can name any.
fn first_of<T>(addresses: &[SocketAddr], with: impl Fn(SocketAddr) -> Result<T, Error>) -> Result<(T, SocketAddr), Error> {
    let mut why = bad("no address of this network to ask");
    for &a in addresses.iter().filter(|a| is_local(a)) {
        match with(a) {
            Ok(got) => return Ok((got, a)),
            Err(e) => why = e,
        }
    }
    Err(why)
}

/// Whether `a` is an address a local network gives (RFC 1918, link-local, RFC 6598), or this device's own.
fn is_local(a: &SocketAddr) -> bool {
    match a.ip() {
        std::net::IpAddr::V4(v) => v.is_private() || v.is_link_local() || v.is_loopback() || (v.octets()[0] == 100 && v.octets()[1] & 0xc0 == 64),
        std::net::IpAddr::V6(_) => false,
    }
}

/// The other device's step, on one holding the identity key (the identity in `dir`): the identity's delegation of
/// the device `join` names, and the key agreement secret sealed to it, as the welcome code. `join` is the join code
/// with its device card after it ([`full_join`], [`look`]). The device's check code too: the person has compared it
/// with the one the new device shows before this is called, since what is signed here cannot be taken back.
pub fn welcome(dir: &Path, join: &str) -> Result<(String, String), Error> {
    let device = read_join(join)?;
    let card = pasted_card(join).ok_or_else(|| bad("the join code alone does not carry the device's keys"))?;
    let (record, mls, name) = read_card(card, &device)?;
    let (_, ka_public) = dsip_core::did::record_keys(&device, &record).ok_or_else(|| bad("the device card is not the join code's device's"))?;
    crate::keys::ensure_key_agreement(dir)?;
    let id = crate::keys::load_identity(dir)?;
    let ka = id.key_agreement.as_ref().ok_or_else(|| bad("no key agreement key to hand over"))?;
    let delegation = id.delegate_device(&device, Some(&mls), dsip_transport::now_s())?;
    let (enc, ct) = dsip_core::hpke::hpke_seal(ka_public, INFO, device.as_bytes(), &ka.secret, &dsip_core::hpke::fresh_eseed())
        .ok_or_else(|| bad("the device's key agreement key is not one"))?;
    let w = json!({
        "identity": id.meta.identity,
        "name": id.meta.display_name,
        "delegation": delegation.frame(),
        "key_agreement": ka.delegation.frame(),
        "enc": dsip_core::b64::encode(&enc),
        "ct": dsip_core::b64::encode(&ct),
    });
    // §7.4: from here on it is one of the identity's devices, whether or not the code reaches it
    crate::devices::added(dir, &device, crate::devices::shown_name(&name), dsip_transport::now_s())?;
    let packed = miniz_oxide::deflate::compress_to_vec(w.to_string().as_bytes(), 10);
    Ok((format!("{WELCOME}{}", dsip_core::b64::encode(&packed)), check_code(&device)))
}

/// A welcome code read on the new device: everything [`finish`] joins with, checked.
struct Opened {
    identity: String,
    name: String,
    device: KeyPair,
    delegation: Envelope,
    ka: dsip_transport::identity::KeyAgreement,
}

/// The new device's last step: the welcome code read, the key agreement secret opened with its device key, the
/// delegation and the key agreement delegation checked against it, and the device joined in `dir`. The identity's DID.
pub fn finish(dir: &Path, welcome_code: &str) -> Result<String, Error> {
    let o = open(dir, welcome_code)?;
    let id = dsip_phone::Identity::join(dir, &o.identity, &o.name, o.device, o.delegation, o.ka)?;
    let _ = std::fs::remove_file(dir.join(PENDING));
    crate::keys::ready_identity(dir);
    Ok(id.meta.identity)
}

/// Whether `welcome_code` is for the device starting to join in `dir`, checked as [`finish`] checks it, with nothing
/// joined: the identity it is from, and that identity's name.
pub fn check(dir: &Path, welcome_code: &str) -> Result<(String, String), Error> {
    let o = open(dir, welcome_code)?;
    Ok((o.identity, o.name))
}

fn open(dir: &Path, welcome_code: &str) -> Result<Opened, Error> {
    let device = pending(dir)?;
    let text = welcome_code.trim();
    let json = if let Some(text) = text.strip_prefix(WELCOME) {
        dsip_core::b64::decode(text).and_then(|b| miniz_oxide::inflate::decompress_to_vec_with_limit(&b, WELCOME_MAX).ok())
    } else if text.starts_with("DSIPW2-") || text.starts_with("DSIPW1-") {
        return Err(bad("a welcome code of DSIP 1.0: the other device needs the app's current version"));
    } else {
        return Err(bad("not a welcome code (it starts DSIPW3-)"));
    };
    let w: Value = json.and_then(|b| serde_json::from_slice(&b).ok()).ok_or_else(|| bad("the welcome code is incomplete"))?;
    let s = |k: &str| w[k].as_str().unwrap_or_default().to_string();
    let bytes = |k: &str| dsip_core::b64::decode(&s(k)).unwrap_or_default();
    let secret: [u8; 32] = dsip_core::hpke::hpke_open(&bytes("enc"), &device.ka_seed(), INFO, device.did().as_bytes(), &bytes("ct"))
        .and_then(|pt| pt.try_into().ok())
        .ok_or_else(|| bad("the welcome code is not for this device"))?;
    let identity = s("identity");
    let delegation = Envelope::from_frame(&s("delegation")).map_err(|e| bad(format!("the delegation: {e:?}")))?;
    let ka_delegation = Envelope::from_frame(&s("key_agreement")).map_err(|e| bad(format!("the key agreement delegation: {e:?}")))?;
    // Both are the identity's (§7.3, §7.4). A did:dsip identity's verify here, by their signatures, with the key record
    // the delegation presents (§7.2); a did:web identity's need its document, which relays and peers fetch: here their
    // fields are checked, and the signatures where they are used.
    let payload = |e: &Envelope| -> Value { dsip_core::b64::decode(&e.payload).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default() };
    let ka_payload = payload(&ka_delegation);
    if ka_payload["subject"] != identity.as_str() || ka_payload["key"] != dsip_core::b64::encode(&dsip_core::hpke::xwing_public(&secret)).as_str() {
        return Err(bad("the key agreement key handed over is not the one the identity's delegation names"));
    }
    // §7.4: the delegation names this device's MLS key, which its DID does not: one naming another is not taken
    if dsip_core::delegation::mls_key(&delegation).is_none_or(|k| k != device.mls_public()) {
        return Err(bad("the delegation does not name this device's MLS key"));
    }
    if identity.starts_with(dsip_core::did::DID_DSIP) {
        let resolver = dsip_core::did::StaticResolver::default();
        let ctx = dsip_core::envelope::Context::new(dsip_transport::now_s(), &resolver);
        let ver = dsip_core::envelope::verify_raw(&delegation, &ctx, false).map_err(|_| bad("the delegation does not verify"))?;
        if ver.signer_did != identity {
            return Err(bad("the delegation is not the identity's"));
        }
        let presented = dsip_core::b64::decode(&delegation.protected)
            .and_then(|raw| dsip_core::envelope::ProtectedHeader::parse(&raw).ok())
            .map(|h| h.key_records())
            .unwrap_or_default();
        let ka_value: Value = serde_json::from_str(&ka_delegation.frame()).expect("a frame is JSON");
        dsip_schema::key_agreement::verify_with(&ka_value, &ctx, &presented, None, Some(&identity))
            .map_err(|why| bad(format!("the key agreement delegation does not verify: {why}")))?;
    }
    let ka = dsip_transport::identity::KeyAgreement { secret, delegation: ka_delegation, retired: vec![], withheld: Default::default(), due: Default::default() };
    Ok(Opened { identity, name: s("name"), device, delegation, ka })
}

/// The addresses a join code's QR form carries (none for a code as typed).
pub fn join_addresses(code: &str) -> Vec<SocketAddr> {
    code.trim().split('/').skip(1).filter_map(|a| a.trim().parse().ok()).take(ADDRESSES_MAX).collect()
}

/// The secret a join code's QR form carries, after a `K`.
fn join_secret(code: &str) -> Option<&str> {
    code.trim().split('/').skip(1).find_map(|p| p.trim().strip_prefix('K')).filter(|s| !s.is_empty())
}

/// A pairing's secret: 128 bits, in QR's alphanumeric mode.
fn new_secret() -> String {
    data_encoding::BASE32_NOPAD.encode(&dsip_core::keys::random::<16>())
}

/// One connection between two devices of which one has seen the other's QR code: lines sealed under the secret in it
/// (see the module's "secret").
struct Channel {
    stream: TcpStream,
    key: [u8; 32],
}

impl Channel {
    /// The listening side: a nonce of its own, sent in clear.
    fn accept(stream: TcpStream, secret: &str) -> Result<Channel, Error> {
        stream.set_nonblocking(false).map_err(|e| bad(e.to_string()))?;
        let nonce = dsip_core::b64::encode(&dsip_core::keys::random::<16>());
        let mut ch = Channel { stream, key: Channel::key(secret, &nonce) };
        ch.write(&nonce)?;
        Ok(ch)
    }

    fn connect(to: SocketAddr, secret: &str) -> Result<Channel, Error> {
        let mut stream = TcpStream::connect_timeout(&to, STEP).map_err(|e| bad(format!("{to}: {e}")))?;
        let nonce = read_line(&mut stream, 64, Instant::now() + STEP)?;
        Ok(Channel { stream, key: Channel::key(secret, &nonce) })
    }

    fn key(secret: &str, nonce: &str) -> [u8; 32] {
        use sha2::Digest;
        // both are of base32's or base64url's characters, so the space ends the secret
        sha2::Sha256::digest(format!("dsip pairing channel v3 {secret} {nonce}").as_bytes()).into()
    }

    fn write(&mut self, line: &str) -> Result<(), Error> {
        self.stream.set_write_timeout(Some(STEP)).map_err(|e| bad(e.to_string()))?;
        self.stream.write_all(format!("{line}\n").as_bytes()).map_err(|e| bad(e.to_string()))
    }

    /// Send `text`, as a `what`.
    fn send(&mut self, what: &str, text: &str) -> Result<(), Error> {
        let nonce = dsip_core::keys::random::<24>();
        let sealed = XChaCha20Poly1305::new((&self.key).into())
            .encrypt(XNonce::from_slice(&nonce), Payload { msg: text.as_bytes(), aad: what.as_bytes() })
            .map_err(|_| bad("sealing"))?;
        self.write(&dsip_core::b64::encode(&[&nonce[..], &sealed].concat()))
    }

    /// The other device's line of the kind `what`, within `wait`. A `no` instead is its reason, as an error.
    fn recv(&mut self, what: &str, wait: Duration) -> Result<String, Error> {
        let (kind, text) = self.recv_any(&[what, "no"], wait)?;
        if kind == "no" && what != "no" {
            return Err(bad(format!("the other device said no: {text}")));
        }
        Ok(text)
    }

    /// The other device's line, of one of `kinds`: which, and its text.
    fn recv_any<'k>(&mut self, kinds: &[&'k str], wait: Duration) -> Result<(&'k str, String), Error> {
        let line = read_line(&mut self.stream, SENT_MAX, Instant::now() + wait)?;
        let sealed = dsip_core::b64::decode(line.trim()).filter(|b| b.len() > 24).ok_or_else(|| bad("not a device pairing with this one"))?;
        let (nonce, ct) = sealed.split_at(24);
        let cipher = XChaCha20Poly1305::new((&self.key).into());
        kinds
            .iter()
            .find_map(|k| Some((*k, String::from_utf8(cipher.decrypt(XNonce::from_slice(nonce), Payload { msg: ct, aad: k.as_bytes() }).ok()?).ok()?)))
            .ok_or_else(|| bad("the other device did not see this pairing's QR code: scan the one shown now"))
    }

    /// Whether the other device is still there: it says nothing while it waits.
    fn open(&self) -> bool {
        let quiet = self.stream.set_nonblocking(true).is_ok()
            && matches!(self.stream.peek(&mut [0u8; 1]), Err(e) if e.kind() == std::io::ErrorKind::WouldBlock);
        self.stream.set_nonblocking(false).is_ok() && quiet
    }
}

/// Where a device listens on the local network while it shows a QR code, and the secret in that.
struct Post {
    listener: TcpListener,
    addresses: Vec<SocketAddr>,
    secret: String,
}

impl Post {
    /// On every interface, on a port the system chooses, with a new secret.
    fn open() -> Result<Post, Error> {
        let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0)).map_err(|e| bad(format!("listening: {e}")))?;
        let port = listener.local_addr().map_err(|e| bad(e.to_string()))?.port();
        listener.set_nonblocking(true).map_err(|e| bad(e.to_string()))?;
        Ok(Post { listener, addresses: local_addresses(port), secret: new_secret() })
    }

    fn port(&self) -> u16 {
        self.listener.local_addr().map(|a| a.port()).unwrap_or_default()
    }

    /// `text` with each address after a `/`.
    fn with_addresses(&self, text: String) -> String {
        self.addresses.iter().fold(text, |t, a| format!("{t}/{a}"))
    }

    /// What `answer` makes of a connection within `wait`: each is answered in turn, and one it makes nothing of is
    /// followed by the next.
    fn serve<T>(&self, wait: Duration, answer: impl Fn(Channel) -> Result<Option<T>, Error>) -> Result<Option<T>, Error> {
        let until = Instant::now() + wait;
        loop {
            match self.listener.accept() {
                Ok((stream, from)) => match Channel::accept(stream, &self.secret).and_then(&answer) {
                    Ok(Some(got)) => return Ok(Some(got)),
                    Ok(None) => {}
                    Err(e) => tracing::info!("pairing: a connection from {from} came to nothing: {e}"),
                },
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    if Instant::now() >= until {
                        return Ok(None);
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(e) => return Err(bad(format!("listening: {e}"))),
            }
        }
    }
}

/// A welcome code received by the [`Handoff`], or asked for with [`ask`]: checked for this device, not joined yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Received {
    /// The code, for [`finish`].
    pub welcome: String,
    /// The identity it is from.
    pub identity: String,
    /// That identity's name.
    pub name: String,
}

/// The new device listening on the local network, to give its device card and take its welcome code, while it shows
/// its join code: see the module's "handoff". Dropped, it stops.
pub struct Handoff {
    dir: PathBuf,
    post: Post,
    /// Whether it took a welcome code: it takes one.
    taken: AtomicBool,
}

impl Handoff {
    /// Listen for the welcome code of the device starting to join in `dir`, on every interface, on a port the system
    /// chooses.
    pub fn listen(dir: &Path) -> Result<Handoff, Error> {
        Ok(Handoff { dir: dir.to_path_buf(), post: Post::open()?, taken: false.into() })
    }

    /// Where another device on this network reaches it: this device's IPv4 addresses with the port (none when it has
    /// none but the loopback's).
    pub fn addresses(&self) -> &[SocketAddr] {
        &self.post.addresses
    }

    /// The port it listens on.
    pub fn port(&self) -> u16 {
        self.post.port()
    }

    /// `join_code` in its QR form: the code, the secret, then each address, after a `/` each. The code alone when
    /// there are no addresses.
    pub fn qr(&self, join_code: &str) -> String {
        if self.post.addresses.is_empty() {
            return join_code.to_string();
        }
        self.post.with_addresses(format!("{join_code}/K{}", self.post.secret))
    }

    /// The welcome code for this device, when it comes within `wait` from a device that saw the QR code. One that is
    /// not for this device is answered so, and the next one read.
    pub fn receive(&self, wait: Duration) -> Result<Option<Received>, Error> {
        self.post.serve(wait, |mut ch| {
            let (kind, text) = ch.recv_any(&["card?", "welcome"], TURN)?;
            if self.taken.load(Ordering::SeqCst) {
                let _ = ch.send("no", "this device has its welcome code already");
                return Ok(None);
            }
            if kind == "card?" {
                ch.send("card", &card(&self.dir)?)?;
                return Ok(None);
            }
            match check(&self.dir, &text) {
                Ok((identity, name)) => {
                    self.taken.store(true, Ordering::SeqCst);
                    // it is here, whatever becomes of the answer
                    let _ = ch.send("ok", "");
                    Ok(Some(Received { welcome: text.trim().to_string(), identity, name }))
                }
                Err(e) => {
                    let _ = ch.send("no", &e.to_string());
                    Err(e)
                }
            }
        })
    }
}

/// A device holding the identity in `dir` inviting a new one, while it shows the invitation's QR code: see the
/// module's "invitation". Dropped, it stops.
pub struct Invite {
    dir: PathBuf,
    post: Post,
    /// The device that asked, waiting for the person: its connection, its join code with its card, its check code.
    asking: Mutex<Option<(Channel, String, String)>>,
    /// Whether a device has asked with the secret: the invitation is good for one.
    spent: AtomicBool,
}

impl Invite {
    /// Listen for a new device to ask for its welcome code, on every interface, on a port the system chooses, with a
    /// new secret.
    pub fn listen(dir: &Path) -> Result<Invite, Error> {
        // only a device holding the identity key welcomes: said now, not when a device asks
        crate::keys::load_identity(dir)?.identity_key()?;
        Ok(Invite { dir: dir.to_path_buf(), post: Post::open()?, asking: Mutex::new(None), spent: false.into() })
    }

    /// Where a device on this network reaches it (none when this device has no address but the loopback's).
    pub fn addresses(&self) -> &[SocketAddr] {
        &self.post.addresses
    }

    /// The port it listens on.
    pub fn port(&self) -> u16 {
        self.post.port()
    }

    /// The invitation as a QR code's text: `DSIPH2-`, the secret, then each address after a `/` (QR's alphanumeric
    /// mode).
    pub fn qr(&self) -> String {
        self.post.with_addresses(format!("{INVITE}-{}", self.post.secret))
    }

    /// The check code of the device that asks within `wait`, having seen the QR code. It waits, with nothing made for
    /// it, until [`Invite::welcome`] or [`Invite::refuse`]. An invitation takes one device: make another for another.
    pub fn asked(&self, wait: Duration) -> Result<Option<String>, Error> {
        self.post.serve(wait, |mut ch| {
            let join = ch.recv("join", TURN)?;
            let looked = if self.spent.load(Ordering::SeqCst) {
                Err(bad("this invitation was used: show a new one"))
            } else if pasted_card(&join).is_none() {
                Err(bad("no device card")) // nothing is fetched from an address the asking device names
            } else {
                look(&join)
            };
            match looked {
                Ok((join, check)) => {
                    self.spent.store(true, Ordering::SeqCst);
                    *self.asking.lock().unwrap_or_else(|e| e.into_inner()) = Some((ch, join, check.clone()));
                    Ok(Some(check))
                }
                Err(e) => {
                    let _ = ch.send("no", &e.to_string());
                    Err(e)
                }
            }
        })
    }

    /// The person compared the check codes and they match: welcome the device that asked.
    pub fn welcome(&self) -> Result<(), Error> {
        let (mut ch, join, _) = self.take()?;
        if !ch.open() {
            return Err(bad("the new device is no longer waiting: start again on both"));
        }
        match welcome(&self.dir, &join) {
            Ok((code, _)) => ch.send("welcome", &code),
            Err(e) => {
                let _ = ch.send("no", &e.to_string());
                Err(e)
            }
        }
    }

    /// The check codes differ, or the person thinks better of it: the device that asked is told no.
    pub fn refuse(&self) -> Result<(), Error> {
        self.take()?.0.send("no", "the person there did not confirm this device")
    }

    fn take(&self) -> Result<(Channel, String, String), Error> {
        self.asking.lock().unwrap_or_else(|e| e.into_inner()).take().ok_or_else(|| bad("no device is asking"))
    }
}

/// The new device's side of an invitation: the device starting to join in `dir` asks the device whose invitation
/// `invite` is (its QR code's text) for its welcome code, waits while the person compares the check codes there, and
/// checks it as [`check`] does. Nothing is joined yet.
pub fn ask(dir: &Path, invite: &str) -> Result<Received, Error> {
    let text = invite.trim();
    let first = text.split('/').next().unwrap_or_default();
    let secret = first.strip_prefix(INVITE).and_then(|p| p.strip_prefix('-')).filter(|t| !t.is_empty())
        .ok_or_else(|| bad(if first.starts_with("DSIPH1-") { TOO_OLD } else { "not an invitation (it starts DSIPH2-)" }))?;
    let addresses = join_addresses(text);
    if addresses.is_empty() {
        return Err(bad("the invitation says nowhere to ask"));
    }
    let join = full_join(dir, &join_code(&pending(dir)?))?;
    let (mut ch, _) = first_of(&addresses, |a| Channel::connect(a, secret))?;
    ch.send("join", &join)?;
    let welcome = ch.recv("welcome", ANSWER)?;
    let (identity, name) = check(dir, &welcome)?;
    Ok(Received { welcome, identity, name })
}

/// Send `welcome_code` to the new device at the addresses its join code's QR form carries (`join_code`): the address
/// that took it. None when the code carries none (it was pasted): then the welcome code is shown, to copy to the new
/// device.
pub fn send(join_code: &str, welcome_code: &str) -> Result<Option<SocketAddr>, Error> {
    let addresses = join_addresses(join_code);
    let Some(secret) = join_secret(join_code).filter(|_| !addresses.is_empty()) else {
        return Ok(None);
    };
    let (_, to) = first_of(&addresses, |a| {
        let mut ch = Channel::connect(a, secret)?;
        ch.send("welcome", welcome_code.trim())?;
        ch.recv("ok", TURN)
    })?;
    Ok(Some(to))
}

/// A line from `stream`, of at most `max` bytes, without its newline, all of it by `until`.
fn read_line(stream: &mut TcpStream, max: usize, until: Instant) -> Result<String, Error> {
    let mut got = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(bad("the other device took too long"));
        }
        stream.set_read_timeout(Some(left)).map_err(|e| bad(e.to_string()))?;
        let n = stream.read(&mut buf).map_err(|e| match e.kind() {
            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut => bad("the other device took too long"),
            _ => bad(format!("reading: {e}")),
        })?;
        if n == 0 {
            return Err(bad("the other device closed the connection"));
        }
        got.extend_from_slice(&buf[..n]);
        if let Some(end) = got.iter().position(|&b| b == b'\n') {
            got.truncate(end);
            break;
        }
        if got.len() > max {
            return Err(bad("more than a welcome code"));
        }
    }
    String::from_utf8(got).map_err(|_| bad("not text"))
}

/// This device's IPv4 addresses other than the loopback's, private ones first, with `port`.
fn local_addresses(port: u16) -> Vec<SocketAddr> {
    let mut v4: Vec<Ipv4Addr> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|i| match i.ip() {
            std::net::IpAddr::V4(a) if !a.is_loopback() && !a.is_unspecified() => Some(a),
            _ => None,
        })
        .collect();
    v4.sort_by_key(|a| (!a.is_private(), a.is_link_local()));
    v4.dedup();
    v4.into_iter().take(ADDRESSES_MAX).map(|a| SocketAddr::from((a, port))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_device_joins_by_two_codes_and_holds_no_identity_key() {
        let _one = crate::keys::STORE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let base = std::env::temp_dir().join(format!("dsip-app-pairing-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (first, second) = (base.join("first"), base.join("second"));
        let did = crate::init_identity(&first, "Ann").unwrap();

        // the new device: a join code, which names its DID and is short enough to type
        let (join, check) = start(&second, "a phone").unwrap();
        assert!(join.starts_with("DSIPJ3-") && join.len() == 7 + 56 + 11, "a did:dsip and a checksum: {join}");
        assert_eq!(read_join(&join).unwrap(), pending(&second).unwrap().did());
        // typed alone it does not carry the device's keys, and says what to do
        assert!(matches!(welcome(&first, &join), Err(Error::Keys(m)) if m.contains("does not carry")));
        // pasted with its device card (the code itself in lower case with spaces, as a person may give it)
        let pasted = full_join(&second, &join).unwrap();
        let (code, card) = pasted.split_once('/').unwrap();
        assert!(card.starts_with(CARD) && card.len() < 16 * 1024, "{} characters", card.len());
        let (welcome_code, check_there) = welcome(&first, &format!("{}/{card}", code.to_lowercase().replace('-', " "))).unwrap();
        assert_eq!(check_there, check, "the same check code on both screens");
        assert!(welcome_code.starts_with(WELCOME) && welcome_code.len() < 32 * 1024, "{} characters", welcome_code.len());
        // a card of another device is not this join code's
        let (third_join, _) = start(&base.join("third"), "a phone").unwrap();
        let swapped = format!("{join}/{}", super::card(&base.join("third")).unwrap());
        assert!(matches!(welcome(&first, &swapped), Err(Error::Keys(m)) if m.contains("not the join code's")));
        assert!(look(&swapped).is_err());
        // nor is one with another's MLS key, which the device did not sign
        let mut other: Value = serde_json::from_slice(&dsip_core::b64::decode(card.strip_prefix(CARD).unwrap()).unwrap()).unwrap();
        other["mls"] = json!(dsip_core::b64::encode(&KeyPair::generate().mls_public()));
        let changed = format!("{join}/{CARD}{}", dsip_core::b64::encode(other.to_string().as_bytes()));
        assert!(matches!(welcome(&first, &changed), Err(Error::Keys(m)) if m.contains("not signed")));
        // looking makes nothing, and gives what the welcome is made of
        assert_eq!(look(&pasted).unwrap(), (pasted.clone(), check.clone()));

        assert_eq!(finish(&second, &welcome_code).unwrap(), did);
        let (a, b) = (crate::keys::load_identity(&first).unwrap(), crate::keys::load_identity(&second).unwrap());
        assert!(b.controller.is_none(), "no identity key on the new device");
        assert_eq!(b.meta.identity, did);
        assert_ne!(b.device.did(), a.device.did());
        assert_eq!(b.key_agreement.as_ref().map(|k| k.secret), a.key_agreement.as_ref().map(|k| k.secret), "the same key agreement key");
        assert!(!second.join(PENDING).exists(), "the one-time key is gone");
        // what needs the identity key, the new device cannot do
        assert!(crate::backup::export_identity(&second, "a long passphrase", None).is_err());

        // a welcome code for another device does not open here; a mistyped join code is said so
        let (other_welcome, _) = welcome(&first, &full_join(&base.join("third"), &third_join).unwrap()).unwrap();
        assert!(matches!(finish(&base.join("fourth"), &other_welcome), Err(Error::Keys(m)) if m.contains("not started")));
        let (_, _) = start(&base.join("fourth"), "a phone").unwrap();
        assert!(matches!(finish(&base.join("fourth"), &other_welcome), Err(Error::Keys(m)) if m.contains("not for this device")));
        let i = join.len() - 2;
        let typo = format!("{}{}{}", &join[..i], if &join[i..i + 1] == "A" { "B" } else { "A" }, &join[i + 1..]);
        assert!(matches!(welcome(&first, &typo), Err(Error::Keys(m)) if m.contains("mistyped")));
        std::fs::remove_dir_all(base).unwrap();
    }

    /// `qr` with this machine's loopback for its addresses.
    fn here(qr: &str, port: u16) -> String {
        let kept: Vec<&str> = qr.split('/').filter(|p| p.parse::<SocketAddr>().is_err()).collect();
        format!("{}/127.0.0.1:{port}", kept.join("/"))
    }

    fn folder(name: &str) -> PathBuf {
        let base = std::env::temp_dir().join(format!("dsip-app-pairing-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        base
    }

    #[test]
    fn the_welcome_code_comes_back_over_the_local_network_to_the_device_that_scanned_nothing() {
        let _one = crate::keys::STORE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let base = folder("handoff");
        let (first, second) = (base.join("first"), base.join("second"));
        let did = crate::init_identity(&first, "Ann").unwrap();

        // the new device: its join code, and the same with a secret and where it listens, for the QR code
        let (join, check_here) = start(&second, "a phone").unwrap();
        let handoff = Handoff::listen(&second).unwrap();
        let own = handoff.qr(&join);
        assert!(own.starts_with(&join) && join_addresses(&own).len() == handoff.addresses().len());
        assert!(own.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || "-./:".contains(c)), "QR's alphanumeric mode: {own}");
        assert!(handoff.addresses().iter().all(|a| !a.ip().is_loopback() && a.port() == handoff.port()));
        let qr = format!("{join}/K{}/127.0.0.1:{}/not-an-address", handoff.post.secret, handoff.port());
        assert_eq!(join_addresses(&qr).len(), 1, "the addresses after the code; what is not one is passed over");
        assert!(join_addresses(&join).is_empty() && join_secret(&join).is_none(), "a code as typed carries neither");

        let (other_join, _) = start(&base.join("third"), "a phone").unwrap();
        let (other_welcome, _) = welcome(&first, &full_join(&base.join("third"), &other_join).unwrap()).unwrap();
        // the device holding the identity asks for the card where the QR says, shows the check code, and once the
        // person says it matches sends the welcome code back there
        let sender = std::thread::spawn(move || {
            // one that found the port and did not see the QR code gets nothing and hands nothing over
            let unseen = qr.replace(&handoff_secret(&qr), &new_secret());
            let guessed = (look(&unseen), send(&unseen, &other_welcome));
            let (full, check_there) = look(&qr).unwrap();
            let (welcome_code, _) = welcome(&first, &full).unwrap();
            let refused = send(&qr, &other_welcome);
            let sent = send(&qr, &welcome_code);
            (guessed, check_there, refused, sent, welcome_code, qr)
        });
        let got = handoff.receive(Duration::from_secs(30)).unwrap().expect("received");
        let (guessed, check_there, refused, sent, welcome_code, qr) = sender.join().unwrap();
        assert!(guessed.0.is_err() && guessed.1.is_err(), "{guessed:?}");
        assert_eq!(check_there, check_here, "the same check code on both screens");
        assert!(matches!(refused, Err(Error::Keys(m)) if m.contains("not for this device")), "said why");
        assert_eq!(sent.unwrap().map(|a| a.port()), Some(handoff.port()));
        assert_eq!(got, Received { welcome: welcome_code.clone(), identity: did.clone(), name: "Ann".into() });
        assert!(!second.join("identity.json").exists(), "checked, not joined: the person starts it");

        // it takes one
        let again = { let (qr, w) = (qr.clone(), welcome_code.clone()); std::thread::spawn(move || send(&qr, &w)) };
        assert_eq!(handoff.receive(Duration::from_secs(2)).unwrap(), None);
        assert!(matches!(again.join().unwrap(), Err(Error::Keys(m)) if m.contains("already")));
        assert_eq!(finish(&second, &got.welcome).unwrap(), did);

        // nowhere to send: the code is shown instead
        assert_eq!(send(&join, &welcome_code).unwrap(), None);
        drop(handoff);
        assert!(send(&qr, &welcome_code).is_err(), "a handoff dropped listens no more");
        std::fs::remove_dir_all(base).unwrap();
    }

    fn handoff_secret(qr: &str) -> String {
        join_secret(qr).unwrap().to_string()
    }

    #[test]
    fn a_device_with_no_camera_invites_and_welcomes_once_the_person_has_compared_the_codes() {
        let _one = crate::keys::STORE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let base = folder("invite");
        let (first, second, third) = (base.join("first"), base.join("second"), base.join("third"));
        let did = crate::init_identity(&first, "Ann").unwrap();
        let (_, check) = start(&second, "a phone").unwrap();
        start(&third, "a phone").unwrap();

        let invite = Invite::listen(&first).unwrap();
        let shown = invite.qr();
        assert!(shown.starts_with("DSIPH2-") && join_addresses(&shown).len() == invite.addresses().len());
        assert!(shown.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || "-./:".contains(c)), "QR's alphanumeric mode: {shown}");
        let scanned = here(&shown, invite.port());
        assert!(matches!(invite.welcome(), Err(Error::Keys(m)) if m.contains("no device")));

        let asker = {
            let (second, third, scanned, port) = (second.clone(), third.clone(), scanned.clone(), invite.port());
            std::thread::spawn(move || {
                // a device that did not see the QR code: nothing comes of it, and the invitation stands
                let guessed = ask(&third, &format!("DSIPH2-{}/127.0.0.1:{port}", new_secret()));
                (guessed, ask(&second, &scanned))
            })
        };
        assert_eq!(invite.asked(Duration::from_secs(30)).unwrap().as_deref(), Some(check.as_str()), "the same check code on both screens");
        // the person compares: the new device waits, and has nothing yet
        std::thread::sleep(Duration::from_millis(300));
        assert!(!asker.is_finished(), "nothing is handed over before the person confirms");
        invite.welcome().unwrap();
        let (guessed, got) = asker.join().unwrap();
        assert!(guessed.is_err());
        let got = got.unwrap();
        assert_eq!((got.identity.as_str(), got.name.as_str()), (did.as_str(), "Ann"));
        assert!(!second.join("identity.json").exists(), "checked, not joined: the person starts it");
        assert_eq!(finish(&second, &got.welcome).unwrap(), did);
        assert!(crate::keys::load_identity(&second).unwrap().controller.is_none());

        // the invitation was for one device
        let late = { let (third, scanned) = (third.clone(), scanned.clone()); std::thread::spawn(move || ask(&third, &scanned)) };
        assert_eq!(invite.asked(Duration::from_secs(2)).unwrap(), None);
        assert!(matches!(late.join().unwrap(), Err(Error::Keys(m)) if m.contains("was used")));

        // the codes differ: refused, and told so; a device that went away is not welcomed
        let next = Invite::listen(&first).unwrap();
        let refused = { let (third, scanned) = (third.clone(), here(&next.qr(), next.port())); std::thread::spawn(move || ask(&third, &scanned)) };
        assert!(next.asked(Duration::from_secs(30)).unwrap().is_some());
        next.refuse().unwrap();
        assert!(matches!(refused.join().unwrap(), Err(Error::Keys(m)) if m.contains("did not confirm")));
        let gone = Invite::listen(&first).unwrap();
        let left = {
            let (join, secret, port) = (full_join(&third, &join_code(&pending(&third).unwrap())).unwrap(), gone.post.secret.clone(), gone.port());
            std::thread::spawn(move || Channel::connect(SocketAddr::from((Ipv4Addr::LOCALHOST, port)), &secret).unwrap().send("join", &join).unwrap())
        };
        assert!(gone.asked(Duration::from_secs(30)).unwrap().is_some());
        left.join().unwrap();
        assert!(matches!(gone.welcome(), Err(Error::Keys(m)) if m.contains("no longer waiting")));

        // not an invitation, one of an older version, one that says nowhere, one of another network: said so
        assert!(matches!(ask(&third, "DSIPJ3-AAAA"), Err(Error::Keys(m)) if m.contains("not an invitation")));
        assert!(matches!(ask(&third, "DSIPH1-AAAA/192.168.1.5:4000"), Err(Error::Keys(m)) if m.contains("older version")));
        assert!(matches!(ask(&third, "DSIPH2-AAAA"), Err(Error::Keys(m)) if m.contains("nowhere")));
        assert!(matches!(ask(&third, "DSIPH2-AAAA/8.8.8.8:53"), Err(Error::Keys(m)) if m.contains("this network")));
        drop(invite);
        assert!(ask(&third, &scanned).is_err(), "an invitation dropped listens no more");
        // a device without the identity key cannot invite
        assert!(Invite::listen(&second).is_err());
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn a_handoff_takes_no_more_than_a_welcome_code_and_waits_no_longer_than_a_turn() {
        let dir = folder("flood");
        let handoff = Handoff::listen(&dir).unwrap();
        let to = SocketAddr::from((Ipv4Addr::LOCALHOST, handoff.port()));
        let secret = handoff.post.secret.clone();
        let sender = std::thread::spawn(move || {
            let mut ch = Channel::connect(to, &secret).unwrap();
            ch.write(&"A".repeat(SENT_MAX * 2)).and_then(|()| ch.recv("ok", STEP))
        });
        assert_eq!(handoff.receive(Duration::from_secs(3)).unwrap(), None);
        assert!(sender.join().unwrap().is_err());

        // one that sends a byte now and then does not hold the listener
        let slow = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let at = slow.local_addr().unwrap();
        let drip = std::thread::spawn(move || {
            let mut s = TcpStream::connect(at).unwrap();
            while s.write_all(b"A").is_ok() {
                std::thread::sleep(Duration::from_millis(50));
            }
        });
        let (mut stream, _) = slow.accept().unwrap();
        let began = Instant::now();
        assert!(matches!(read_line(&mut stream, SENT_MAX, Instant::now() + Duration::from_millis(500)), Err(Error::Keys(m)) if m.contains("too long")));
        assert!(began.elapsed() < Duration::from_secs(2));
        drop(stream);
        drip.join().unwrap();
    }

    #[test]
    fn the_codes_of_dsip_1_are_said_to_be() {
        let _one = crate::keys::STORE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let base = std::env::temp_dir().join(format!("dsip-app-pairing-v1-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (first, second) = (base.join("first"), base.join("second"));
        crate::init_identity(&first, "Ann").unwrap();
        start(&second, "a phone").unwrap();
        assert!(matches!(welcome(&first, "DSIPJ1-AAAAA-BBBBB"), Err(Error::Keys(m)) if m.contains("DSIP 1.0")));
        assert!(matches!(look("DSIPJ2-AAAAA-BBBBB"), Err(Error::Keys(m)) if m.contains("older version")));
        assert!(matches!(finish(&second, "DSIPW2-abc"), Err(Error::Keys(m)) if m.contains("DSIP 1.0")));
        assert!(matches!(finish(&second, "DSIPW1-abc"), Err(Error::Keys(m)) if m.contains("DSIP 1.0")));
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn a_welcome_code_that_would_decompress_too_far_is_refused() {
        let _one = crate::keys::STORE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("dsip-app-pairing-bomb-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        start(&dir, "a phone").unwrap();
        let bomb = miniz_oxide::deflate::compress_to_vec(&vec![b' '; WELCOME_MAX * 64], 10);
        let code = format!("{WELCOME}{}", dsip_core::b64::encode(&bomb));
        assert!(matches!(finish(&dir, &code), Err(Error::Keys(m)) if m.contains("incomplete")));
        assert!(matches!(finish(&dir, "DSIPX9-hello"), Err(Error::Keys(m)) if m.contains("not a welcome code")));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
