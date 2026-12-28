//! The identity's other devices, on a device that holds the identity key: those it welcomed ([`crate::pairing`]) are
//! remembered in the identity folder, brought into the identity's personal group and its conversations, and removed
//! when the user says so.
//!
//! The personal group is what the identity's devices tell one another things in. This device renews the others'
//! delegations there (each lasts 30 days, and only a holder of the identity key makes one), and after a removal gives
//! the devices that stay the new key agreement key. It is made with the first other device.
//!
//! Spec: M§12.3 "Adding a device", M§12.4 "Removing a device"; core §7.4 "Revocation", §7.3 "After a device is
//! revoked". Which devices there are is kept here and nowhere else (Impl: the file is this device's own, a list of what
//! it did; what admits a device is its delegation).

use std::path::Path;

use dsip_core::envelope::Envelope;
use dsip_mls::sqlite::SqliteProvider;
use dsip_messenger::Messenger;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::messaging::AppHost;
use crate::state::DeviceView;
use crate::Error;

const FILE: &str = "devices.json";
/// The most a device's name may be, in characters.
const NAME_MAX: usize = 40;
/// One change of the file at a time: the pairing screens and the running app both make them.
static FILE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Another device of this identity, as this one knows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Known {
    device: String,
    /// The name it gave itself when it joined.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    added_at: i64,
    /// Its signed `delegation-revocation`, once removed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    revocation: Option<Value>,
}

/// `name` as shown: without control characters, at most [`NAME_MAX`] long; none when nothing is left.
pub(crate) fn shown_name(name: &str) -> Option<String> {
    let name: String = name.chars().filter(|c| !c.is_control()).take(NAME_MAX).collect();
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// The devices in the file; none when there is no file yet, or it does not read.
fn read(dir: &Path) -> Option<Vec<Known>> {
    let bytes = std::fs::read(dir.join(FILE)).ok()?;
    serde_json::from_slice(&bytes).map_err(|e| tracing::warn!("{FILE}: {e}")).ok()
}

fn change(dir: &Path, f: impl FnOnce(&mut Vec<Known>)) -> Result<(), Error> {
    let _one = FILE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut known = read(dir).unwrap_or_default();
    f(&mut known);
    let io = |e: std::io::Error| Error::Keys(format!("{FILE}: {e}"));
    let new = dir.join(format!("{FILE}.new"));
    std::fs::write(&new, serde_json::to_vec_pretty(&known).expect("JSON")).map_err(io)?;
    std::fs::rename(&new, dir.join(FILE)).map_err(io)
}

/// `device` was welcomed to the identity in `dir`.
pub(crate) fn added(dir: &Path, device: &str, name: Option<String>, now: i64) -> Result<(), Error> {
    change(dir, |known| {
        known.retain(|k| k.device != device);
        known.push(Known { device: device.into(), name, added_at: now, revocation: None });
    })
}

/// `device` was revoked, with `revocation`.
pub(crate) fn removed(dir: &Path, device: &str, revocation: &Envelope) -> Result<(), Error> {
    let frame: Value = serde_json::from_str(&revocation.frame()).expect("a frame is JSON");
    change(dir, |known| {
        if let Some(k) = known.iter_mut().find(|k| k.device == device) {
            k.revocation = Some(frame);
        }
    })
}

/// The revocations this device made: what its hints and its mailbox's `hello` present (§7.4 "Presented alongside").
pub(crate) fn revocations(dir: &Path) -> Vec<Envelope> {
    read(dir).unwrap_or_default().iter().filter_map(|k| Envelope::from_frame(&k.revocation.as_ref()?.to_string()).ok()).collect()
}

/// The devices to show: those not removed, the one added last first.
pub(crate) fn views(dir: &Path) -> Vec<DeviceView> {
    let mut views: Vec<DeviceView> = read(dir)
        .unwrap_or_default()
        .into_iter()
        .filter(|k| k.revocation.is_none())
        .map(|k| DeviceView { check: crate::pairing::check_code(&k.device), device: k.device, name: k.name, added_at: k.added_at })
        .collect();
    views.sort_by_key(|v| std::cmp::Reverse(v.added_at));
    views
}

/// Whether `device` is one of those [`views`] shows.
pub(crate) fn is_known(dir: &Path, device: &str) -> bool {
    views(dir).iter().any(|v| v.device == device)
}

/// Bring the identity's devices to where they belong: a removed one out of every group, the others into the personal
/// group and every conversation. Only on a device holding the identity key (`holds_key`), and while its mailbox is
/// bound. Whether all is done; what is not is looked at again.
pub(crate) async fn tend(mx: &mut Messenger<SqliteProvider>, host: &mut AppHost, dir: &Path) -> Result<bool, String> {
    let now = || dsip_transport::now_s() as f64;
    let me = mx.config().identity.clone();
    if read(dir).is_none() {
        // once: devices paired before the app kept this file, as far as the mailbox knows them
        let answer = mx.fetch_key_packages(host, &me, None).await.map_err(|e| e.to_string())?;
        let found = mx.engine().key_package_devices(&me, &answer, now()).unwrap_or_default();
        let own = mx.config().device.did();
        let at = dsip_transport::now_s();
        change(dir, |known| {
            for d in found.into_iter().filter(|d| !d.recorder && d.device != own) {
                if known.iter().all(|k| k.device != d.device) {
                    known.push(Known { device: d.device, name: None, added_at: at, revocation: None });
                }
            }
        })
        .map_err(|e| e.to_string())?;
        host.devices_changed();
    }
    let known = read(dir).unwrap_or_default();
    if known.is_empty() {
        return Ok(true);
    }
    if mx.engine().personal().is_none() {
        // another device holding the identity key may have made it (M§6.8)
        let there = mx.engine().available().into_iter().find(|a| a.kind == "personal");
        match there {
            Some(a) => {
                let out = mx.engine_mut().external_join(&a.group, now()).map_err(|e| e.0)?;
                mx.handle(host, out).await.map_err(|e| e.to_string())?;
            }
            None => {
                let frames = mx.engine_mut().create_personal(now()).map_err(|e| e.0)?;
                mx.save(host).map_err(|e| e.to_string())?;
                mx.send_frames(host, &frames).await.map_err(|e| e.to_string())?;
            }
        }
        mx.settle(host).await;
        if mx.engine().personal().is_none() {
            return Ok(false);
        }
    }
    // M§12.4: a revoked device out of the personal group and every conversation; then the new key agreement key goes
    // to those that stay, by itself
    for device in mx.engine().devices_to_remove() {
        let out = mx.engine_mut().remove_device(&device, now()).map_err(|e| e.0)?;
        mx.save(host).map_err(|e| e.to_string())?;
        mx.handle(host, out).await.map_err(|e| e.to_string())?;
        mx.settle(host).await;
        tracing::info!("devices: {device} is taken out of this identity's groups");
    }
    let mut done = mx.engine().devices_to_remove().is_empty();
    for k in known.iter().filter(|k| k.revocation.is_none()) {
        if let Err(why) = bring_in(mx, host, &me, &k.device).await {
            tracing::info!("devices: {} is not in every group yet: {why}", k.device);
            done = false;
        }
    }
    Ok(done)
}

/// Add `device` to the groups it is not in: the personal group first, with what a new member cannot read of it sent
/// again (M§12.3 step 3), then each conversation.
async fn bring_in(mx: &mut Messenger<SqliteProvider>, host: &mut AppHost, me: &str, device: &str) -> Result<(), String> {
    let now = || dsip_transport::now_s() as f64;
    for gid in mx.engine().groups_for_new_device(device, now()) {
        // each add takes a KeyPackage of its own (M§5.5)
        let answer = mx.fetch_key_packages(host, me, None).await.map_err(|e| e.to_string())?;
        let frame = mx.engine_mut().add_device(&gid, device, &answer, now()).map_err(|e| e.0)?;
        crate::messaging::commit(mx, host, &frame).await?;
        if mx.engine().personal().as_deref() == Some(&gid) {
            let frames = mx.engine_mut().resend_archive_keys(now());
            mx.save(host).map_err(|e| e.to_string())?;
            mx.send_frames(host, &frames).await.map_err(|e| e.to_string())?;
            mx.settle(host).await;
        }
    }
    match mx.engine().groups_for_new_device(device, now()).len() {
        0 => Ok(()),
        n => Err(format!("{n} groups to go")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_is_kept_shown_and_no_longer_shown_once_removed() {
        let dir = std::env::temp_dir().join(format!("dsip-app-devices-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert!(read(&dir).is_none() && views(&dir).is_empty() && revocations(&dir).is_empty());
        let keys = dsip_core::keys::KeyPair::generate();
        let (a, b) = (keys.did(), dsip_core::keys::KeyPair::generate().did());
        added(&dir, &a, shown_name(" Ann's\nphone "), 10).unwrap();
        added(&dir, &b, shown_name("\t"), 20).unwrap();
        let shown = views(&dir);
        assert_eq!(shown.iter().map(|v| v.device.as_str()).collect::<Vec<_>>(), [b.as_str(), a.as_str()], "the last added first");
        assert_eq!((shown[0].name.as_deref(), shown[1].name.as_deref()), (None, Some("Ann'sphone")));
        assert_eq!(shown[1].check, crate::pairing::check_code(&a));
        let revocation = dsip_core::envelope::sign(&serde_json::json!({"device": a}), &keys, &keys.kid());
        removed(&dir, &a, &revocation).unwrap();
        assert!(!is_known(&dir, &a) && is_known(&dir, &b));
        assert_eq!(revocations(&dir), [revocation]);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
