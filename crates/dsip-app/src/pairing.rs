//! Another device of an identity, without the identity key (app plan A6, decision 5 (a)): the new device holds its own
//! key, the identity's delegation of it (§7.4), and the identity's key agreement key (§7.3), and nothing that signs as
//! the identity. Through no server:
//!
//! 1. [`start`], on the new device: its device key, kept in `pairing.json` until it is done, and a **join code**,
//!    `DSIPJ2-` and the device's `did:dsip` with a checksum: short enough to type, and a QR. A `did:dsip` is the hash
//!    of the device's key record (§7.2), so the code names the device's keys without carrying them: DSIP 2.0's are
//!    3.2 KB, where 1.0's fitted in the code (`DSIPJ1-`).
//! 2. The **device card** ([`card`]), `DSIPD1-` and base64url of the device's key record and its MLS key: what the
//!    other device needs to delegate it and to seal to it, about 6 KB. It is checked against the join code (the
//!    record hashes to the DID; the delegation the new device takes names its own MLS key), so it needs no trusted
//!    path: the other device fetches it over the local network (the handoff, below), or it is pasted after the join
//!    code ([`full_join`]: `DSIPJ2-…/DSIPD1-…`).
//! 3. [`welcome`], on a device holding the identity key: the identity's delegation of that device, and the key
//!    agreement secret sealed to the key agreement key of the device's record (HPKE over X-Wing, §10.4's suite), as a
//!    **welcome code**, `DSIPW3-` and base64url of a JSON object compressed with DEFLATE (RFC 1951): about 20 KB,
//!    which is sent over the handoff or pasted, and is no longer a QR or typed.
//! 4. [`finish`], on the new device: the secret opened, the delegation checked, and the device joined
//!    (`Identity::join`), its keys moved into the store.
//!
//! [`check_code`] is the same on both screens: the new device's DID, shortened, for the person to compare, so a join
//! code swapped on its way is seen.
//!
//! **The handoff.** The new device listens on the local network while it shows its join code ([`Handoff`]), and the
//! join code's QR form carries where: `DSIPJ2-…/192.168.1.20:40123`, the addresses after the code, each after a `/`
//! (still QR's alphanumeric mode). A device that scans it asks there for the device card (one TCP connection: `CARD`
//! and a newline, answered with the card), and then [`send`]s the welcome code there (another: the code and a
//! newline, answered `OK` or `NO` and why). Nothing here needs to be secret or trusted: the card is checked against
//! the join code, the welcome code is sealed to the device's key, and what it delegates is checked ([`check`]) as
//! when it is pasted. A code from someone else's identity is shown as theirs before anything joins. Between devices
//! on different networks both are pasted.
//!
//! **The invitation.** That needs the device holding the identity to scan, and a desktop has no camera. So it can
//! invite instead ([`Invite`]): it listens, and shows a QR code of where and of a one-time token,
//! `DSIPH1-<token>/192.168.1.5:40124`. The new device scans that and [`ask`]s there: one TCP connection, the token and
//! its join code with its device card on one line, answered with the welcome code, or `NO` and why. The token stands
//! for what scanning the new device's screen proves in the other direction: that the device asking is one whose
//! holder sees this screen. It is good for one welcome, and the check code is shown on both screens as ever.
//!
//! Spec: none (infrastructure). §7.3–§7.4 say what the device ends holding; how it receives it is the identity's own.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use dsip_core::envelope::Envelope;
use dsip_core::keys::KeyPair;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::Error;

const JOIN: &str = "DSIPJ2";
/// The device card's prefix.
const CARD: &str = "DSIPD1-";
/// What a device asks a [`Handoff`] for its card with.
const CARD_ASK: &str = "CARD";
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
const STEP: std::time::Duration = std::time::Duration::from_secs(5);
const PENDING: &str = "pairing.json";
/// An invitation's prefix (see the module's "invitation").
const INVITE: &str = "DSIPH1";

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
}

/// A code as typed, in capitals, without the spaces and dashes between groups.
fn normal(code: &str) -> String {
    code.to_ascii_uppercase().chars().filter(|c| !c.is_whitespace() && *c != '-').collect()
}

/// The device's key, shortened for the person to compare on both screens: its DID's last eight characters.
pub fn check_code(device_did: &str) -> String {
    let tail: String = device_did.chars().rev().take(8).collect::<Vec<_>>().into_iter().rev().collect();
    format!("{}-{}", &tail[..4], &tail[4..])
}

/// The device starting to join in `dir`, from what [`start`] kept.
fn pending(dir: &Path) -> Result<KeyPair, Error> {
    let pending: Pending = std::fs::read(dir.join(PENDING))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .ok_or_else(|| bad("this device has not started joining (no join code was made here)"))?;
    KeyPair::from_hex(&pending.device).ok_or_else(|| bad(format!("{PENDING} is damaged: start again")))
}

/// The new device's first step: its device key, kept in `dir` (the identity folder it will join into, which must not
/// hold an identity yet), and the join code to give the other device. Its check code too.
pub fn start(dir: &Path) -> Result<(String, String), Error> {
    if dir.join("identity.json").exists() {
        return Err(bad(format!("{} holds an identity already", dir.display())));
    }
    std::fs::create_dir_all(dir).map_err(|e| bad(format!("{}: {e}", dir.display())))?;
    let device = KeyPair::generate();
    let pending = Pending { device: device.secret_hex() };
    let path = dir.join(PENDING);
    std::fs::write(&path, serde_json::to_vec(&pending).expect("JSON")).map_err(|e| bad(format!("{PENDING}: {e}")))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).map_err(|e| bad(format!("{PENDING}: {e}")))?;
    }
    Ok((join_code(&device), check_code(&device.did())))
}

/// The join code of `device`: `DSIPJ2-`, its `did:dsip`'s 52 characters and four of a checksum, in groups of five.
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
        } else {
            bad("not a join code (it starts DSIPJ2-)")
        }
    })?;
    // the 52 base32 characters of a did:dsip, and four of the checksum
    let ok = text.len() == 56 && text.is_ascii() && data_encoding::BASE32_NOPAD.decode(&text.as_bytes()[52..]).is_ok_and(|sum| sum == checksum(&text.as_bytes()[..52]));
    if !ok {
        return Err(bad("the join code is mistyped or incomplete"));
    }
    Ok(format!("{}{}", dsip_core::did::DID_DSIP, text[..52].to_ascii_lowercase()))
}

/// The device card of the device starting to join in `dir`: its key record and its MLS key (see the module's 2).
pub fn card(dir: &Path) -> Result<String, Error> {
    let device = pending(dir)?;
    let card = json!({"record": device.record_b64(), "mls": dsip_core::b64::encode(&device.mls_public())});
    Ok(format!("{CARD}{}", dsip_core::b64::encode(card.to_string().as_bytes())))
}

/// `join_code` in the form to paste on the other device when the two are not on one network: the code, then the
/// device card after a `/`.
pub fn full_join(dir: &Path, join_code: &str) -> Result<String, Error> {
    Ok(format!("{}/{}", join_code.split('/').next().unwrap_or_default().trim(), card(dir)?))
}

/// The key record and MLS key in `card`, when they are `device`'s: the record hashes to its DID (§7.2). The MLS key is
/// not named by the DID; the new device takes no delegation that names another ([`open`]).
fn read_card(card: &str, device: &str) -> Result<(Vec<u8>, Vec<u8>), Error> {
    let text = card.trim().strip_prefix(CARD).ok_or_else(|| bad("not a device card (it starts DSIPD1-)"))?;
    let c: Value = dsip_core::b64::decode(text).and_then(|b| serde_json::from_slice(&b).ok()).ok_or_else(|| bad("the device card is incomplete"))?;
    let bytes = |k: &str| c[k].as_str().and_then(dsip_core::b64::decode).unwrap_or_default();
    let (record, mls) = (bytes("record"), bytes("mls"));
    if !dsip_core::did::is_key_record(&record) || dsip_core::did::did_from_record(&record) != device {
        return Err(bad("the device card is not the join code's device's"));
    }
    if mls.len() != dsip_core::delegation::MLS_KEY_LEN {
        return Err(bad("the device card holds no MLS key"));
    }
    Ok((record, mls))
}

/// The device card that goes with `join`: the one pasted after the code, else the one the device gives at the
/// addresses the code's QR form carries.
fn card_of(join: &str) -> Result<String, Error> {
    if let Some(card) = join.split('/').skip(1).map(str::trim).find(|p| p.starts_with(CARD)) {
        return Ok(card.to_string());
    }
    let addresses = join_addresses(join);
    if addresses.is_empty() {
        return Err(bad("the join code alone does not carry the device's keys: scan its QR code on the same network, or paste the whole of what the new device copies"));
    }
    let mut why = bad("no address to ask");
    for a in addresses {
        let got = (|| -> Result<String, Error> {
            let io = |e: std::io::Error| bad(format!("{a}: {e}"));
            let mut stream = TcpStream::connect_timeout(&a, STEP).map_err(io)?;
            stream.set_read_timeout(Some(STEP)).map_err(io)?;
            stream.set_write_timeout(Some(STEP)).map_err(io)?;
            stream.write_all(format!("{CARD_ASK}\n").as_bytes()).map_err(io)?;
            read_line(&mut stream, SENT_MAX)
        })();
        match got {
            Ok(card) if card.starts_with(CARD) => return Ok(card),
            Ok(_) => why = bad(format!("{a} is not a device joining")),
            Err(e) => why = e,
        }
    }
    Err(why)
}

/// The other device's step, on one holding the identity key (the identity in `dir`): the identity's delegation of
/// the device `join` names, and the key agreement secret sealed to it, as the welcome code. `join` is the join code
/// with its device card pasted after it ([`full_join`]), or in its QR form, whose addresses give the card. The
/// device's check code too, to compare with the one the new device shows.
pub fn welcome(dir: &Path, join: &str) -> Result<(String, String), Error> {
    let device = read_join(join)?;
    let (record, mls) = read_card(&card_of(join)?, &device)?;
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
/// its join code: see the module's
/// "handoff". Dropped, it stops.
pub struct Handoff {
    dir: PathBuf,
    listener: TcpListener,
    addresses: Vec<SocketAddr>,
}

impl Handoff {
    /// Listen for the welcome code of the device starting to join in `dir`, on every interface, on a port the system
    /// chooses.
    pub fn listen(dir: &Path) -> Result<Handoff, Error> {
        let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0)).map_err(|e| bad(format!("listening: {e}")))?;
        let port = listener.local_addr().map_err(|e| bad(e.to_string()))?.port();
        listener.set_nonblocking(true).map_err(|e| bad(e.to_string()))?;
        Ok(Handoff { dir: dir.to_path_buf(), listener, addresses: local_addresses(port) })
    }

    /// Where another device on this network reaches it: this device's IPv4 addresses with the port (none when it has
    /// none but the loopback's).
    pub fn addresses(&self) -> &[SocketAddr] {
        &self.addresses
    }

    /// The port it listens on.
    pub fn port(&self) -> u16 {
        self.listener.local_addr().map(|a| a.port()).unwrap_or_default()
    }

    /// `join_code` in its QR form: the code, then each address after a `/`. The code alone when there are none.
    pub fn qr(&self, join_code: &str) -> String {
        let mut qr = join_code.to_string();
        for a in &self.addresses {
            qr.push('/');
            qr.push_str(&a.to_string());
        }
        qr
    }

    /// A welcome code for this device, when one comes within `wait`: each connection read and answered in turn, one
    /// that is not answered `NO` and the next one read.
    pub fn receive(&self, wait: Duration) -> Result<Option<Received>, Error> {
        let until = Instant::now() + wait;
        loop {
            match self.listener.accept() {
                Ok((stream, from)) => match self.answer(stream) {
                    Ok(r) => return Ok(Some(r)),
                    Err(e) => tracing::info!("a welcome code from {from} was not taken: {e}"),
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

    fn answer(&self, mut stream: TcpStream) -> Result<Received, Error> {
        let io = |e: std::io::Error| bad(e.to_string());
        stream.set_nonblocking(false).map_err(io)?;
        stream.set_read_timeout(Some(STEP)).map_err(io)?;
        stream.set_write_timeout(Some(STEP)).map_err(io)?;
        let line = read_line(&mut stream, SENT_MAX)?;
        if line.trim() == CARD_ASK {
            // the other device asks for this one's keys before it can make the welcome code
            stream.write_all(format!("{}\n", card(&self.dir)?).as_bytes()).map_err(io)?;
            return Err(bad("asked for the device card"));
        }
        match check(&self.dir, &line) {
            Ok((identity, name)) => {
                stream.write_all(b"OK\n").map_err(io)?;
                Ok(Received { welcome: line.trim().to_string(), identity, name })
            }
            Err(e) => {
                let _ = stream.write_all(format!("NO {e}\n").as_bytes());
                Err(e)
            }
        }
    }
}

/// A device holding the identity in `dir` inviting a new one, while it shows the invitation's QR code: see the
/// module's "invitation". Dropped, it stops.
pub struct Invite {
    dir: PathBuf,
    listener: TcpListener,
    addresses: Vec<SocketAddr>,
    token: String,
    /// Whether a device was welcomed with the token: it is good for one.
    spent: std::sync::atomic::AtomicBool,
}

/// A device welcomed through an [`Invite`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Welcomed {
    /// The device's DID.
    pub device: String,
    /// Its check code, to compare with the one it shows.
    pub check: String,
}

impl Invite {
    /// Listen for a new device to ask for its welcome code, on every interface, on a port the system chooses, with a
    /// new one-time token.
    pub fn listen(dir: &Path) -> Result<Invite, Error> {
        // only a device holding the identity key welcomes: said now, not when a device asks
        crate::keys::load_identity(dir)?.identity_key()?;
        let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0)).map_err(|e| bad(format!("listening: {e}")))?;
        let port = listener.local_addr().map_err(|e| bad(e.to_string()))?.port();
        listener.set_nonblocking(true).map_err(|e| bad(e.to_string()))?;
        let token = data_encoding::BASE32_NOPAD.encode(&dsip_core::keys::random::<10>());
        Ok(Invite { dir: dir.to_path_buf(), listener, addresses: local_addresses(port), token, spent: false.into() })
    }

    /// Where a device on this network reaches it (none when this device has no address but the loopback's).
    pub fn addresses(&self) -> &[SocketAddr] {
        &self.addresses
    }

    /// The port it listens on.
    pub fn port(&self) -> u16 {
        self.listener.local_addr().map(|a| a.port()).unwrap_or_default()
    }

    /// The invitation as a QR code's text: `DSIPH1-`, the token, then each address after a `/` (QR's alphanumeric
    /// mode).
    pub fn qr(&self) -> String {
        let mut qr = format!("{INVITE}-{}", self.token);
        for a in &self.addresses {
            qr.push('/');
            qr.push_str(&a.to_string());
        }
        qr
    }

    /// Welcome the device that asks within `wait` with this invitation's token: each connection read and answered in
    /// turn, one that is not welcomed answered `NO` and the next one read. Once a device is welcomed the token is
    /// spent: make another [`Invite`] for another device.
    pub fn serve(&self, wait: Duration) -> Result<Option<Welcomed>, Error> {
        let until = Instant::now() + wait;
        loop {
            match self.listener.accept() {
                Ok((stream, from)) => match self.answer(stream) {
                    Ok(w) => return Ok(Some(w)),
                    Err(e) => tracing::info!("a device asking from {from} was not welcomed: {e}"),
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

    fn answer(&self, mut stream: TcpStream) -> Result<Welcomed, Error> {
        let io = |e: std::io::Error| bad(e.to_string());
        stream.set_nonblocking(false).map_err(io)?;
        stream.set_read_timeout(Some(STEP)).map_err(io)?;
        stream.set_write_timeout(Some(STEP)).map_err(io)?;
        let line = read_line(&mut stream, SENT_MAX)?;
        let made = (|| -> Result<(String, Welcomed), Error> {
            let (token, join) = line.trim().split_once(' ').ok_or_else(|| bad("not a device asking to join"))?;
            if token != self.token || self.spent.load(std::sync::atomic::Ordering::SeqCst) {
                return Err(bad("not this invitation's token: scan the QR code this device shows now"));
            }
            // pasted form only: nothing is fetched from an address the asking device names
            let join = join.split('/').filter(|p| !p.trim().parse::<SocketAddr>().is_ok()).collect::<Vec<_>>().join("/");
            let (welcome_code, check) = welcome(&self.dir, &join)?;
            Ok((welcome_code, Welcomed { device: read_join(&join)?, check }))
        })();
        match made {
            Ok((welcome_code, w)) => {
                self.spent.store(true, std::sync::atomic::Ordering::SeqCst);
                stream.write_all(format!("{welcome_code}\n").as_bytes()).map_err(io)?;
                Ok(w)
            }
            Err(e) => {
                let _ = stream.write_all(format!("NO {e}\n").as_bytes());
                Err(e)
            }
        }
    }
}

/// The new device's side of an invitation: the device starting to join in `dir` asks the device whose invitation
/// `invite` is (its QR code's text) for its welcome code, and checks it as [`check`] does. Nothing is joined yet.
pub fn ask(dir: &Path, invite: &str) -> Result<Received, Error> {
    let text = invite.trim();
    let token = text
        .split('/')
        .next()
        .and_then(|p| p.strip_prefix(INVITE))
        .and_then(|p| p.strip_prefix('-'))
        .filter(|t| !t.is_empty())
        .ok_or_else(|| bad("not an invitation (it starts DSIPH1-)"))?;
    let addresses = join_addresses(text);
    if addresses.is_empty() {
        return Err(bad("the invitation says nowhere to ask"));
    }
    let join = full_join(dir, &join_code(&pending(dir)?))?;
    let mut why = bad("no address to ask");
    for a in addresses {
        let got = (|| -> Result<String, Error> {
            let io = |e: std::io::Error| bad(format!("{a}: {e}"));
            let mut stream = TcpStream::connect_timeout(&a, STEP).map_err(io)?;
            // the other device signs a delegation and seals before it answers
            stream.set_read_timeout(Some(STEP * 4)).map_err(io)?;
            stream.set_write_timeout(Some(STEP)).map_err(io)?;
            stream.write_all(format!("{token} {join}\n").as_bytes()).map_err(io)?;
            let reply = read_line(&mut stream, SENT_MAX)?;
            match reply.strip_prefix("NO") {
                Some(no) => Err(bad(format!("the other device did not welcome this one: {}", no.trim()))),
                None if reply.starts_with(WELCOME) => Ok(reply.trim().to_string()),
                None => Err(bad(format!("{a} is not a device inviting"))),
            }
        })();
        match got {
            Ok(welcome_code) => {
                let (identity, name) = check(dir, &welcome_code)?;
                return Ok(Received { welcome: welcome_code, identity, name });
            }
            Err(e) => why = e,
        }
    }
    Err(why)
}

/// Send `welcome_code` to the new device at the addresses its join code's QR form carries (`join_code`): the address
/// that took it. None when the code carries none (it was pasted): then the welcome code is shown, to copy to the new device.
pub fn send(join_code: &str, welcome_code: &str) -> Result<Option<SocketAddr>, Error> {
    let addresses = join_addresses(join_code);
    if addresses.is_empty() {
        return Ok(None);
    }
    send_to(&addresses, welcome_code).map(Some)
}

/// Send `welcome_code` to the first of `addresses` that takes it; why the last did not, when none did.
pub fn send_to(addresses: &[SocketAddr], welcome_code: &str) -> Result<SocketAddr, Error> {
    let mut why = bad("no address to send it to");
    for &a in addresses {
        let sent = (|| -> Result<(), Error> {
            let io = |e: std::io::Error| bad(format!("{a}: {e}"));
            let mut stream = TcpStream::connect_timeout(&a, STEP).map_err(io)?;
            stream.set_read_timeout(Some(STEP)).map_err(io)?;
            stream.set_write_timeout(Some(STEP)).map_err(io)?;
            stream.write_all(format!("{}\n", welcome_code.trim()).as_bytes()).map_err(io)?;
            let reply = read_line(&mut stream, 1024)?;
            match reply.strip_prefix("NO") {
                None if reply.trim() == "OK" => Ok(()),
                Some(no) => Err(bad(format!("the new device did not take it: {}", no.trim()))),
                None => Err(bad(format!("{a} is not a device joining"))),
            }
        })();
        match sent {
            Ok(()) => return Ok(a),
            Err(e) => why = e,
        }
    }
    Err(why)
}

/// A line from `stream`, of at most `max` bytes, without its newline: the end of the stream ends it too.
fn read_line(stream: &mut TcpStream, max: usize) -> Result<String, Error> {
    let mut got = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        let n = stream.read(&mut buf).map_err(|e| bad(format!("reading: {e}")))?;
        if n == 0 {
            break;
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
        let (join, check) = start(&second).unwrap();
        assert!(join.starts_with("DSIPJ2-") && join.len() == 7 + 56 + 11, "a did:dsip and a checksum: {join}");
        assert_eq!(read_join(&join).unwrap(), pending(&second).unwrap().did());
        // typed alone it does not carry the device's keys, and says what to do
        assert!(matches!(welcome(&first, &join), Err(Error::Keys(m)) if m.contains("does not carry")));
        // pasted with its device card (the code itself in lower case with spaces, as a person may give it)
        let pasted = full_join(&second, &join).unwrap();
        let (code, card) = pasted.split_once('/').unwrap();
        assert!(card.starts_with(CARD) && card.len() < 8 * 1024, "{} characters", card.len());
        let (welcome_code, check_there) = welcome(&first, &format!("{}/{card}", code.to_lowercase().replace('-', " "))).unwrap();
        assert_eq!(check_there, check, "the same check code on both screens");
        assert!(welcome_code.starts_with(WELCOME) && welcome_code.len() < 32 * 1024, "{} characters", welcome_code.len());
        // a card of another device is not this join code's
        let (third_join, _) = start(&base.join("third")).unwrap();
        let swapped = format!("{join}/{}", super::card(&base.join("third")).unwrap());
        assert!(matches!(welcome(&first, &swapped), Err(Error::Keys(m)) if m.contains("not the join code's")));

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
        let (_, _) = start(&base.join("fourth")).unwrap();
        assert!(matches!(finish(&base.join("fourth"), &other_welcome), Err(Error::Keys(m)) if m.contains("not for this device")));
        let i = join.len() - 2;
        let typo = format!("{}{}{}", &join[..i], if &join[i..i + 1] == "A" { "B" } else { "A" }, &join[i + 1..]);
        assert!(matches!(welcome(&first, &typo), Err(Error::Keys(m)) if m.contains("mistyped")));
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn the_welcome_code_comes_back_over_the_local_network_to_the_device_that_scanned_nothing() {
        let _one = crate::keys::STORE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let base = std::env::temp_dir().join(format!("dsip-app-pairing-handoff-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (first, second) = (base.join("first"), base.join("second"));
        let did = crate::init_identity(&first, "Ann").unwrap();

        // the new device: its join code, and the same with where it listens, for the QR code
        let (join, _) = start(&second).unwrap();
        let handoff = Handoff::listen(&second).unwrap();
        let here = SocketAddr::from((Ipv4Addr::LOCALHOST, handoff.port()));
        let qr = format!("{join}/{here}/not-an-address");
        assert_eq!(join_addresses(&qr), vec![here], "the addresses after the code; what is not one is passed over");
        assert!(join_addresses(&join).is_empty(), "a code as typed carries none");
        let own = handoff.qr(&join);
        assert!(own.starts_with(&join) && join_addresses(&own).len() == handoff.addresses().len());
        assert!(handoff.addresses().iter().all(|a| !a.ip().is_loopback() && a.port() == handoff.port()));

        // a welcome code for another device is refused, and the handoff goes on listening
        let (other_join, _) = start(&base.join("third")).unwrap();
        let (other_welcome, _) = welcome(&first, &full_join(&base.join("third"), &other_join).unwrap()).unwrap();
        // the device holding the identity reads the QR form as the join code, asks the new device for its card where
        // the QR says it listens, and sends the welcome code back there
        let sender = std::thread::spawn(move || {
            let (welcome_code, _) = welcome(&first, &qr).unwrap();
            let refused = send_to(&[here], &other_welcome);
            (refused, send(&qr, &welcome_code), welcome_code)
        });
        let got = handoff.receive(Duration::from_secs(20)).unwrap().expect("received");
        let (refused, sent, welcome_code) = sender.join().unwrap();
        assert!(matches!(refused, Err(Error::Keys(m)) if m.contains("not for this device")), "said why");
        assert_eq!(sent.unwrap(), Some(here));
        assert_eq!(got, Received { welcome: welcome_code.clone(), identity: did.clone(), name: "Ann".into() });
        assert!(!second.join("identity.json").exists(), "checked, not joined: the person starts it");
        assert_eq!(finish(&second, &got.welcome).unwrap(), did);

        // nothing sent: nothing received; nowhere to send: the code is shown instead
        assert_eq!(handoff.receive(Duration::from_millis(200)).unwrap(), None);
        assert_eq!(send(&join, &welcome_code).unwrap(), None);
        drop(handoff);
        assert!(send_to(&[here], &welcome_code).is_err(), "a handoff dropped listens no more");
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn a_device_with_no_camera_invites_and_the_new_device_asks_it_for_its_welcome_code() {
        let _one = crate::keys::STORE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let base = std::env::temp_dir().join(format!("dsip-app-pairing-invite-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (first, second, third) = (base.join("first"), base.join("second"), base.join("third"));
        let did = crate::init_identity(&first, "Ann").unwrap();
        let (_, check) = start(&second).unwrap();
        start(&third).unwrap();

        // the device holding the identity shows where it listens, and a token good for one device
        let invite = Invite::listen(&first).unwrap();
        let here = SocketAddr::from((Ipv4Addr::LOCALHOST, invite.port()));
        let shown = invite.qr();
        assert!(shown.starts_with("DSIPH1-") && join_addresses(&shown).len() == invite.addresses().len());
        assert!(shown.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || "-./:".contains(c)), "QR's alphanumeric mode: {shown}");
        let token = shown.split('/').next().unwrap().to_string();
        let scanned = format!("{token}/{here}");

        let asker = {
            let (second, third, scanned) = (second.clone(), third.clone(), scanned.clone());
            std::thread::spawn(move || {
                // a device that did not see the QR code has no token: refused, and the invitation stands
                let guessed = ask(&third, &format!("DSIPH1-AAAAAAAAAAAAAAAA/{here}"));
                (guessed, ask(&second, &scanned))
            })
        };
        let welcomed = invite.serve(Duration::from_secs(30)).unwrap().expect("welcomed");
        let (guessed, got) = asker.join().unwrap();
        assert!(matches!(guessed, Err(Error::Keys(m)) if m.contains("token")), "said why");
        let got = got.unwrap();
        assert_eq!(welcomed, Welcomed { device: pending(&second).unwrap().did(), check }, "the same check code on both screens");
        assert_eq!((got.identity.as_str(), got.name.as_str()), (did.as_str(), "Ann"));
        assert!(!second.join("identity.json").exists(), "checked, not joined: the person starts it");
        assert_eq!(finish(&second, &got.welcome).unwrap(), did);
        assert!(crate::keys::load_identity(&second).unwrap().controller.is_none());

        // nobody asking: nothing; not an invitation, or one that says nowhere: said so
        assert_eq!(invite.serve(Duration::from_millis(200)).unwrap(), None);
        assert!(matches!(ask(&third, "DSIPJ2-AAAA"), Err(Error::Keys(m)) if m.contains("not an invitation")));
        assert!(matches!(ask(&third, &token), Err(Error::Keys(m)) if m.contains("nowhere")));
        drop(invite);
        assert!(ask(&third, &scanned).is_err(), "an invitation dropped listens no more");
        // a device without the identity key cannot invite
        assert!(Invite::listen(&second).is_err());
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn a_handoff_takes_no_more_than_a_welcome_code() {
        let dir = std::env::temp_dir().join(format!("dsip-app-pairing-flood-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let handoff = Handoff::listen(&dir).unwrap();
        let here = SocketAddr::from((Ipv4Addr::LOCALHOST, handoff.port()));
        let sender = std::thread::spawn(move || send_to(&[here], &"A".repeat(SENT_MAX * 2)));
        assert_eq!(handoff.receive(Duration::from_secs(3)).unwrap(), None);
        assert!(sender.join().unwrap().is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_codes_of_dsip_1_are_said_to_be() {
        let _one = crate::keys::STORE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let base = std::env::temp_dir().join(format!("dsip-app-pairing-v1-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (first, second) = (base.join("first"), base.join("second"));
        crate::init_identity(&first, "Ann").unwrap();
        start(&second).unwrap();
        assert!(matches!(welcome(&first, "DSIPJ1-AAAAA-BBBBB"), Err(Error::Keys(m)) if m.contains("DSIP 1.0")));
        assert!(matches!(finish(&second, "DSIPW2-abc"), Err(Error::Keys(m)) if m.contains("DSIP 1.0")));
        assert!(matches!(finish(&second, "DSIPW1-abc"), Err(Error::Keys(m)) if m.contains("DSIP 1.0")));
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn a_welcome_code_that_would_decompress_too_far_is_refused() {
        let _one = crate::keys::STORE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("dsip-app-pairing-bomb-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        start(&dir).unwrap();
        let bomb = miniz_oxide::deflate::compress_to_vec(&vec![b' '; WELCOME_MAX * 64], 10);
        let code = format!("{WELCOME}{}", dsip_core::b64::encode(&bomb));
        assert!(matches!(finish(&dir, &code), Err(Error::Keys(m)) if m.contains("incomplete")));
        assert!(matches!(finish(&dir, "DSIPX9-hello"), Err(Error::Keys(m)) if m.contains("not a welcome code")));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
