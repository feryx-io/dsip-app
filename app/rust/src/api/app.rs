//! The running accounts, one set per process: started from the settings file ([`dsip_app::accounts::Install`]), driven
//! by [`dsip_app::Command`]s, watched through [`updates`]. Every value crosses as JSON, as on the control socket, with
//! the account it is of beside it.

use std::sync::{Mutex, OnceLock};

use dsip_app::accounts::{Accounts, Install};
use dsip_app::{App, Command, Response};

use crate::frb_generated::StreamSink;

/// The runtime the app's tasks run on, for the life of the process.
pub(crate) fn runtime() -> &'static tokio::runtime::Runtime {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| tokio::runtime::Builder::new_multi_thread().enable_all().thread_name("dsip-app").build().expect("a runtime"))
}

pub(crate) fn running() -> &'static Mutex<Option<Accounts>> {
    static ACCOUNTS: Mutex<Option<Accounts>> = Mutex::new(None);
    &ACCOUNTS
}

pub(crate) fn current() -> Option<Accounts> {
    running().lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Set up logging once, when Dart loads the library ([`init_logging`]).
#[flutter_rust_bridge::frb(init)]
pub fn init_app() {
    flutter_rust_bridge::setup_default_user_utils();
    init_logging();
}

/// Log to stderr; on Android to logcat (tag `dsip`), and on Windows to `%LOCALAPPDATA%\dsip\dsip.log` (the run
/// before kept as `dsip.old.log`), where an app's stderr goes nowhere; `RUST_LOG` filters. The first call sets it up;
/// later ones do nothing.
pub(crate) fn init_logging() {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into());
    let fmt = tracing_subscriber::fmt().with_env_filter(filter);
    #[cfg(target_os = "android")]
    let _ = fmt.with_ansi(false).without_time().with_writer(crate::android::Logcat::make).try_init();
    #[cfg(windows)]
    match log_file() {
        Some(file) => {
            let _ = fmt.with_ansi(false).with_writer(std::sync::Mutex::new(file)).try_init();
        }
        None => {
            let _ = fmt.with_writer(std::io::stderr).try_init();
        }
    }
    #[cfg(not(any(target_os = "android", windows)))]
    let _ = fmt.with_writer(std::io::stderr).try_init();
}

/// This run's log file on Windows, the last run's moved aside.
#[cfg(windows)]
fn log_file() -> Option<std::fs::File> {
    let dir = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("dsip");
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join("dsip.log");
    let _ = std::fs::rename(&path, dir.join("dsip.old.log"));
    std::fs::File::create(path).ok()
}

/// Make an identity in `dir` (a controller key, a device key and the delegation between them); its DID.
pub fn init_identity(dir: String, display_name: String) -> anyhow::Result<String> {
    // its keys go to the system's store (the Keychain, the Keystore, …: A6a)
    dsip_app::keys::use_system_store();
    Ok(dsip_app::init_identity(std::path::Path::new(&dir), &display_name)?)
}

/// Back up the identity in `dir`: its key sealed under `passphrase`, as `{"identity", "code", "file"}` JSON (the DID,
/// the recovery code, a backup file's text). The file keeps the servers in `settings` (the app's settings, as JSON)
/// too, when given.
pub fn export_identity(dir: String, passphrase: String, settings: Option<String>) -> anyhow::Result<String> {
    dsip_app::keys::use_system_store();
    let servers = match settings {
        Some(json) => Some(dsip_app::backup::Connection::from(&serde_json::from_str::<dsip_app::Settings>(&json)?)),
        None => None,
    };
    let b = dsip_app::backup::export_identity(std::path::Path::new(&dir), &passphrase, servers.as_ref())?;
    Ok(serde_json::json!({"identity": b.identity, "code": b.code, "file": b.file}).to_string())
}

/// The servers a backup file's `text` keeps, opened with `passphrase`, as settings JSON without an identity folder
/// (relay, mailbox, hints_nodes, stun, server); none from a code alone or a file made before they were kept.
pub fn backup_servers(text: String, passphrase: String) -> anyhow::Result<Option<String>> {
    Ok(dsip_app::backup::connection_in(&text, &passphrase)?.map(|c| serde_json::to_string(&c)).transpose()?)
}

/// Make the identity in `code` (a recovery code, or a backup file's text) this install's, in `dir`; its DID.
pub fn restore_identity(dir: String, code: String, passphrase: String, display_name: String) -> anyhow::Result<String> {
    dsip_app::keys::use_system_store();
    Ok(dsip_app::backup::restore_identity(std::path::Path::new(&dir), &code, &passphrase, &display_name)?)
}

/// The new device's first step in joining an identity (no identity key on it): `{"code", "check"}` JSON, the join
/// code to give a device holding the identity, and the check code both show.
/// `name` is what the device is called in the identity's list of its devices.
pub fn pairing_start(dir: String, name: String) -> anyhow::Result<String> {
    let (code, check) = dsip_app::pairing::start(std::path::Path::new(&dir), &name)?;
    Ok(serde_json::json!({"code": code, "check": check}).to_string())
}

/// The join code `code` of the device joining in `dir` with its device card after it: what is pasted on the other
/// device when the two are not on one network (`dsip_app::pairing::full_join`).
pub fn pairing_paste(dir: String, code: String) -> anyhow::Result<String> {
    Ok(dsip_app::pairing::full_join(std::path::Path::new(&dir), &code)?)
}

/// On a device holding the identity: the device whose join code is `join`, before anything is made for it, as
/// `{"join", "check"}` JSON: the join code with its keys, for [`pairing_welcome`], and the check code for the person to
/// compare with the one it shows. `join` is the code in its QR form (the new device is asked for its keys where it
/// listens) or as pasted whole ([`pairing_paste`]); the code alone does not carry the device's keys.
pub fn pairing_look(join: String) -> anyhow::Result<String> {
    let (join, check) = dsip_app::pairing::look(&join)?;
    Ok(serde_json::json!({"join": join, "check": check}).to_string())
}

/// The person compared the check codes and they match: the welcome code for the device [`pairing_look`] looked at,
/// from the identity in `dir`. `join` is what that gave.
pub fn pairing_welcome(dir: String, join: String) -> anyhow::Result<String> {
    dsip_app::keys::use_system_store();
    Ok(dsip_app::pairing::welcome(std::path::Path::new(&dir), &join)?.0)
}

/// The new device's handoff while it shows its join code (`dsip_app::pairing::Handoff`): one at a time, the last
/// started; stopped by [`pairing_stop`].
static HANDOFF: std::sync::Mutex<Option<std::sync::Arc<dsip_app::pairing::Handoff>>> = std::sync::Mutex::new(None);

/// The new device in `dir` listens on the local network, to give its keys and take its welcome code: the join code `code` in its QR form,
/// with where it listens, or None when it cannot listen or has no address but the loopback's (the QR is then the code
/// alone).
pub fn pairing_listen(dir: String, code: String) -> Option<String> {
    let handoff = match dsip_app::pairing::Handoff::listen(std::path::Path::new(&dir)) {
        Ok(h) if !h.addresses().is_empty() => h,
        Ok(_) => return None,
        Err(e) => {
            tracing::info!("not listening for the welcome code: {e}");
            return None;
        }
    };
    let qr = handoff.qr(&code);
    *HANDOFF.lock().unwrap_or_else(|e| e.into_inner()) = Some(std::sync::Arc::new(handoff));
    Some(qr)
}

/// A welcome code the handoff received within `wait_ms`, checked for this device and not joined yet:
/// `{"welcome", "identity", "name"}` JSON. None when none came, or the handoff is stopped.
pub fn pairing_receive(wait_ms: u32) -> anyhow::Result<Option<String>> {
    dsip_app::keys::use_system_store();
    let Some(handoff) = HANDOFF.lock().unwrap_or_else(|e| e.into_inner()).clone() else {
        std::thread::sleep(std::time::Duration::from_millis(wait_ms.into()));
        return Ok(None);
    };
    Ok(handoff.receive(std::time::Duration::from_millis(wait_ms.into()))?.map(|r| {
        serde_json::json!({"welcome": r.welcome, "identity": r.identity, "name": r.name}).to_string()
    }))
}

/// Stop the handoff and the invitation: neither listens any more.
pub fn pairing_stop() {
    *HANDOFF.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *INVITE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// The invitation a device holding the identity shows while it adds a device (`dsip_app::pairing::Invite`): one at a
/// time, the last started; stopped by [`pairing_stop`].
static INVITE: std::sync::Mutex<Option<std::sync::Arc<dsip_app::pairing::Invite>>> = std::sync::Mutex::new(None);

/// The device holding the identity in `dir` invites a new one: it listens on the local network, and this is the
/// invitation as a QR code's text, for the new device to scan. None when it cannot listen, has no address but the
/// loopback's, or holds no identity key.
pub fn pairing_invite(dir: String) -> Option<String> {
    dsip_app::keys::use_system_store();
    let invite = match dsip_app::pairing::Invite::listen(std::path::Path::new(&dir)) {
        Ok(i) if !i.addresses().is_empty() => i,
        Ok(_) => return None,
        Err(e) => {
            tracing::info!("not inviting a device: {e}");
            return None;
        }
    };
    let qr = invite.qr();
    *INVITE.lock().unwrap_or_else(|e| e.into_inner()) = Some(std::sync::Arc::new(invite));
    Some(qr)
}

fn invite() -> Option<std::sync::Arc<dsip_app::pairing::Invite>> {
    INVITE.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The check code of the device that asked within `wait_ms`, having scanned the invitation: it waits for
/// [`pairing_invite_answer`]. None when none asked, or the invitation is stopped.
pub fn pairing_invite_asked(wait_ms: u32) -> anyhow::Result<Option<String>> {
    let Some(invite) = invite() else {
        std::thread::sleep(std::time::Duration::from_millis(wait_ms.into()));
        return Ok(None);
    };
    Ok(invite.asked(std::time::Duration::from_millis(wait_ms.into()))?)
}

/// Whether the check codes match: the device that asked is welcomed, or told no.
pub fn pairing_invite_answer(matches: bool) -> anyhow::Result<()> {
    dsip_app::keys::use_system_store();
    let invite = invite().ok_or_else(|| anyhow::anyhow!("the invitation is over"))?;
    if matches {
        invite.welcome()?;
    } else {
        invite.refuse()?;
    }
    Ok(())
}

/// Whose welcome code `welcome` is, checked for the new device in `dir`, with nothing joined yet: `{"welcome",
/// "identity", "name"}` JSON. For one that was pasted, before [`pairing_finish`].
pub fn pairing_check(dir: String, welcome: String) -> anyhow::Result<String> {
    dsip_app::keys::use_system_store();
    let (identity, name) = dsip_app::pairing::check(std::path::Path::new(&dir), &welcome)?;
    Ok(serde_json::json!({"welcome": welcome.trim(), "identity": identity, "name": name}).to_string())
}

/// The new device in `dir` asks the device whose invitation it scanned (`invite`) for its welcome code,
/// waits while the person compares the check codes there, and checks it; not joined yet: `{"welcome", "identity", "name"}` JSON.
pub fn pairing_ask(dir: String, invite: String) -> anyhow::Result<String> {
    dsip_app::keys::use_system_store();
    let r = dsip_app::pairing::ask(std::path::Path::new(&dir), &invite)?;
    Ok(serde_json::json!({"welcome": r.welcome, "identity": r.identity, "name": r.name}).to_string())
}

/// Send the `welcome` code to the new device at the addresses its join code's QR form (`join`) carries: the address
/// that took it, or None when `join` carries none (it was pasted).
pub fn pairing_send(join: String, welcome: String) -> anyhow::Result<Option<String>> {
    Ok(dsip_app::pairing::send(&join, &welcome)?.map(|a| a.to_string()))
}

/// The new device's last step: joined with the `welcome` code, in `dir`; the identity's DID.
pub fn pairing_finish(dir: String, welcome: String) -> anyhow::Result<String> {
    dsip_app::keys::use_system_store();
    Ok(dsip_app::pairing::finish(std::path::Path::new(&dir), &welcome)?)
}

/// The document the identity in `dir` would serve on a domain of its own, as `did` (a `did:web`), naming `relay` and
/// the mailbox (`mailbox_did`, `mailbox_uri`) when given: `{"did", "url", "document"}` JSON. Nothing changes yet.
pub fn web_prepare(dir: String, did: String, relay: String, mailbox_did: Option<String>, mailbox_uri: Option<String>) -> anyhow::Result<String> {
    dsip_app::keys::use_system_store();
    let mb = mailbox_did.as_deref().zip(mailbox_uri.as_deref());
    Ok(serde_json::to_string(&dsip_app::web::prepare(std::path::Path::new(&dir), &did, &relay, mb)?)?)
}

/// What the domain of `plan` (from [`web_prepare`]) serves, compared with what it must: each difference, as a JSON list
/// of sentences; empty when it serves the document.
pub async fn web_check(plan: String, ca: Option<String>) -> anyhow::Result<String> {
    let plan: dsip_app::web::Plan = serde_json::from_str(&plan)?;
    let differs = runtime().spawn(async move { dsip_app::web::check(&plan, ca.as_deref().map(std::path::Path::new)).await }).await??;
    Ok(serde_json::to_string(&differs)?)
}

/// The servers `domain` lists at its `/.well-known/dsip` (`dsip_app::servers`), as the settings a new device runs
/// with: one relay and one mailbox picked at random from its pools, every hints node and STUN server, and the domain
/// (JSON `Settings`, its identity left empty for the first run to fill). `ca`: a PEM file to trust besides the web's.
pub async fn discover_servers(domain: String, ca: Option<String>) -> anyhow::Result<String> {
    let found = runtime()
        .spawn(async move {
            let pem = match &ca {
                Some(p) => Some(std::fs::read(p)?),
                None => None,
            };
            let list = dsip_app::servers::fetch(&domain, pem.as_deref()).await?;
            anyhow::Ok(list.settings(Default::default(), &domain, dsip_app::servers::random_pick()))
        })
        .await??;
    Ok(serde_json::to_string(&found)?)
}

/// Make the identity in `dir` the `did:web` of `plan` (once [`web_check`] finds nothing differs); its new DID. The app
/// is stopped first, and started again after.
pub fn web_move(dir: String, plan: String) -> anyhow::Result<String> {
    dsip_app::keys::use_system_store();
    let plan: dsip_app::web::Plan = serde_json::from_str(&plan)?;
    Ok(dsip_app::web::move_to(std::path::Path::new(&dir), &plan)?)
}

/// The system's microphones and speakers, as `dsip-app` lists them (`{"host", "devices": [{"id", "name", "kind",
/// "default"}]}`), without the app running: what the phone's own test checks Rust reaches (on Android, through the
/// JVM `MainActivity` hands over).
pub fn system_audio() -> anyhow::Result<String> {
    let audio = dsip_app::audio::Audio::new(dsip_app::HostKind::System).map_err(anyhow::Error::msg)?;
    Ok(serde_json::to_string(&audio.view())?)
}

/// Delete the identity in `dir` from this device: its keys, its messages and everything else in the folder. Only once
/// its account is stopped.
pub fn delete_identity(dir: String) -> anyhow::Result<()> {
    dsip_app::keys::use_system_store();
    Ok(dsip_app::keys::delete_identity(std::path::Path::new(&dir))?)
}

/// What the user calls account `account` and whether it is muted, changed while it runs: the system's call screen and
/// notifications say the new name, and a muted account makes no sound and shows no notification.
pub async fn label_account(account: String, label: String, muted: bool) -> anyhow::Result<()> {
    let all = current().ok_or_else(|| anyhow::anyhow!("the app is not running"))?;
    crate::system::label(&all, dsip_app::accounts::Label { id: account, label, colour: 0, muted }).await
}

/// Start every account of `settings` (the settings file, [`dsip_app::accounts::Install`] as JSON): each identity bound to
/// its relay, and to its mailbox when it has one. An error only when none starts; one that does not is said by
/// [`updates`]. Accounts running already are left running: on a phone, a push may have started them before the screen
/// did (`system.rs`).
pub async fn start(settings: String) -> anyhow::Result<()> {
    let settings = Install::parse(&settings)?;
    // the log says when a start began, and how it ended: what is asked for when the app "did not start"
    tracing::info!("starting");
    let began = std::time::Instant::now();
    let started = crate::system::start(settings).await;
    match &started {
        Ok(()) => tracing::info!("started in {} ms", began.elapsed().as_millis()),
        // the files open say whether a start failed for want of one (a name lookup needs a socket)
        Err(e) => tracing::warn!(
            "did not start after {} ms ({} files open): {e:#}",
            began.elapsed().as_millis(),
            std::fs::read_dir("/proc/self/fd").map(|d| d.count()).unwrap_or(0)
        ),
    }
    started
}

/// Do `command` ([`dsip_app::Command`] as JSON), as the account its `account` names (none: the first); the
/// [`dsip_app::Response`] as JSON.
pub async fn command(command: String) -> String {
    let response = match (current(), read_command(&command)) {
        (None, _) => Response::error("the app is not running"),
        (_, Err(e)) => Response::error(format!("not a command: {e}")),
        (Some(all), Ok((account, cmd))) => match app_of(&all, account.as_deref()) {
            None => Response::error("this account is not running"),
            Some(app) => match runtime().spawn(async move { app.command(cmd).await }).await {
                Ok(r) => r,
                Err(e) => Response::error(e.to_string()),
            },
        },
    };
    serde_json::to_string(&response).unwrap_or_default()
}

/// The account a command from Dart is for, and the command.
fn read_command(json: &str) -> serde_json::Result<(Option<String>, Command)> {
    #[derive(serde::Deserialize)]
    struct For {
        #[serde(default)]
        account: Option<String>,
    }
    Ok((serde_json::from_str::<For>(json)?.account, serde_json::from_str(json)?))
}

fn app_of(all: &Accounts, account: Option<&str>) -> Option<App> {
    account.map_or_else(|| all.first(), |id| all.get(id)).cloned()
}

/// One line from Dart for the app's log: what the screens did (a setting changed, the app asked to stop), which the
/// core cannot know, beside what the core did. Synchronous, so the line is written at the moment Dart says it,
/// whatever the core is doing.
#[flutter_rust_bridge::frb(sync)]
pub fn log_line(line: String) {
    tracing::info!("app: {line}");
}

/// Every change, until the accounts stop: one JSON object per change, `{"account": …, "state": …, "change": …}`, the
/// account's id and its whole [`dsip_app::State`] after the [`dsip_app::Change`] (so Dart never applies a change
/// itself), each account's first with no change. An account that did not start: `{"account": …, "failed": why}`.
pub fn updates(sink: StreamSink<String>) -> anyhow::Result<()> {
    let all = current().ok_or_else(|| anyhow::anyhow!("the app is not running"))?;
    let sink = std::sync::Arc::new(sink);
    // kept for an account that starts later; the stream ends when [`stop`] and the last account's task let go of it
    *SINK.lock().unwrap_or_else(|e| e.into_inner()) = Some(sink.clone());
    for (label, why) in all.failed() {
        let _ = sink.add(serde_json::json!({"account": label.id, "failed": why}).to_string());
    }
    for (label, app) in all.running() {
        send_updates(label.id.clone(), app.clone(), sink.clone());
    }
    Ok(())
}

/// Where [`updates`] go, while someone listens.
static SINK: Mutex<Option<std::sync::Arc<StreamSink<String>>>> = Mutex::new(None);

/// Send every change of account `id` until it stops.
fn send_updates(id: String, app: App, sink: std::sync::Arc<StreamSink<String>>) {
    runtime().spawn(async move {
        let mut changes = app.subscribe();
        let send = |change: Option<&dsip_app::Change>| {
            let update = serde_json::json!({"account": id, "state": app.state(), "change": change});
            sink.add(update.to_string()).is_ok()
        };
        if !send(None) {
            return;
        }
        loop {
            match changes.recv().await {
                Ok(c) => {
                    let stopped = matches!(c, dsip_app::Change::Stopped);
                    if !send(Some(&c)) || stopped {
                        return;
                    }
                }
                // too far behind: the state as it is now
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                    if !send(None) {
                        return;
                    }
                }
                Err(_) => return,
            }
        }
    });
}

/// Account `id` of `all`, which had not started, was tried again: who listens hears how it went.
pub(crate) fn tried_again(all: &Accounts, id: &str) {
    let Some(sink) = SINK.lock().unwrap_or_else(|e| e.into_inner()).clone() else { return };
    if let Some(app) = all.get(id) {
        send_updates(id.into(), app.clone(), sink);
    } else if let Some((_, why)) = all.failed().iter().find(|(l, _)| l.id == id) {
        let _ = sink.add(serde_json::json!({"account": id, "failed": why}).to_string());
    }
}

/// Try again the accounts that did not start, leaving the others as they are; [`updates`] says how it went.
pub async fn retry_accounts() -> anyhow::Result<()> {
    crate::system::retry().await
}

/// Stop every account: calls still up end, their relays and mailboxes are left.
pub async fn stop() {
    crate::system::stopped();
    *SINK.lock().unwrap_or_else(|e| e.into_inner()) = None;
    let all = running().lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(all) = all {
        tracing::info!("stopping");
        let began = std::time::Instant::now();
        let _ = runtime().spawn(async move { all.stop().await }).await;
        tracing::info!("stopped in {} ms", began.elapsed().as_millis());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_says_which_account_it_is_for() {
        let read = |json| read_command(json).unwrap();
        let (account, cmd) = read(r#"{"command": "answer", "call": 7, "account": "b2"}"#);
        assert!(account.as_deref() == Some("b2") && matches!(cmd, Command::Answer { call: Some(7) }));
        let (account, cmd) = read(r#"{"command": "reconnect"}"#);
        assert!(account.is_none() && matches!(cmd, Command::Reconnect));
    }
}
