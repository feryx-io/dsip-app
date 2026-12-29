//! The app's calls for the system's call screen, and the phone's push token, without Dart (app plan A5d-2 and A5d-3,
//! as Anvil's A2 and A3; the Wake Profile's W§5.4).
//!
//! A push starts the app in a process where Flutter may never run: the calls Android's Telecom and iOS's CallKit show
//! then come from here, as events native code reads one at a time ([`next_event`]), and what the user does there comes
//! back as a command ([`act`]). The push token is a file in the app's folder (`push.json`), written by native code
//! when the platform hands it a token and given to the app whenever it starts, whoever starts it.
//!
//! Android's native code reaches it through JNI (`android.rs`), iOS's through a C ABI (`ios.rs`). Kept to plain Rust
//! so the host's tests run it.
#![cfg_attr(not(any(target_os = "android", target_os = "ios")), allow(dead_code))]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::Duration;

use dsip_app::accounts::{self, Accounts};
use dsip_app::{App, CallState, CallView, Change, Command, Direction, State};
use serde::{Deserialize, Serialize};

use crate::api::app::{current, running, runtime};

/// What native code says of this install at its start: the app's folder (Dart's application support directory, where
/// `settings.json` is) and the publisher's push gateway, when the build has one.
struct Install {
    dir: PathBuf,
    gateway: Option<String>,
}

static INSTALL: OnceLock<Install> = OnceLock::new();

/// Native code's start: once per process.
pub(crate) fn install(dir: PathBuf, gateway: Option<String>) {
    let _ = INSTALL.set(Install { dir, gateway });
}

/// Where the platform wakes this install (the `Command::Push` it is given at every start): FCM's one token, or an
/// iPhone's two (A5d-4; the Wake Profile, spec-gap 178), PushKit's for calls and APNs' alert token for messages, which
/// the system hands over apart.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PushToken {
    /// `fcm` or `apns`.
    pub provider: String,
    /// The FCM project or PushKit's APNs topic; empty with no such token yet.
    #[serde(default)]
    pub app: String,
    /// The platform's token (FCM's, or PushKit's); empty: none yet.
    #[serde(default)]
    pub token: String,
    /// APNs only: `sandbox` for a build signed for development; none is `production` (W§3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub environment: Option<String>,
    /// APNs: the alert token's topic (the bundle ID).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_app: Option<String>,
    /// APNs: the alert token.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_token: Option<String>,
}

impl PushToken {
    /// The token as an account is given it. A `muted` one takes none for messages alone: the system itself would show
    /// what comes by it.
    fn command(&self, muted: bool) -> Command {
        let message_token = self.message_token.clone().filter(|_| !muted);
        let calls = !self.token.is_empty();
        Command::Push {
            provider: Some(self.provider.clone()),
            app: calls.then(|| self.app.clone()),
            token: calls.then(|| self.token.clone()),
            environment: self.environment.clone(),
            message_app: message_token.as_ref().and(self.message_app.clone()),
            message_token,
        }
    }

    /// No token at all.
    fn is_empty(&self) -> bool {
        self.token.is_empty() && self.message_token.is_none()
    }
}

/// The push token kept in the app's folder `dir`.
pub(crate) fn push_path(dir: &Path) -> PathBuf {
    dir.join("push.json")
}

/// The push token saved for this install, if there is one.
pub(crate) fn load_push(dir: &Path) -> Option<PushToken> {
    let text = std::fs::read_to_string(push_path(dir)).ok()?;
    match serde_json::from_str(&text) {
        Ok(token) => Some(token),
        Err(e) => {
            tracing::warn!(%e, "the saved push token is unreadable; starting without");
            None
        }
    }
}

/// Keep the push token for the next start, or forget it.
pub(crate) fn save_push(dir: &Path, token: Option<&PushToken>) -> anyhow::Result<()> {
    let path = push_path(dir);
    match token {
        Some(token) => {
            // The platform may hand over a token before the app has been set up, when its folder is not there yet.
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::write(path, serde_json::to_vec(token)?)?
        }
        None => match std::fs::remove_file(path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        },
    }
    Ok(())
}

/// The running accounts' names and whether they are muted, as they are now: the user may change them while they run.
static LABELS: Mutex<Vec<accounts::Label>> = Mutex::new(Vec::new());

/// What account `id` is called beside a caller's or a sender's name (none with one account, or while it has no name),
/// and whether it is muted.
fn label_of(id: &str) -> (Option<String>, bool) {
    let labels = LABELS.lock().unwrap_or_else(|e| e.into_inner());
    let Some(l) = labels.iter().find(|l| l.id == id) else { return (None, false) };
    ((labels.len() > 1 && !l.label.is_empty()).then(|| l.label.clone()), l.muted)
}

/// Account `new.id` of `all` is called `new.label` from now on, and is muted or not.
pub(crate) async fn label(all: &Accounts, new: accounts::Label) -> anyhow::Result<()> {
    let app = all.get(&new.id).cloned().ok_or_else(|| anyhow::anyhow!("this account is not running"))?;
    let muted = new.muted;
    let was = {
        let mut labels = LABELS.lock().unwrap_or_else(|e| e.into_inner());
        let l = labels.iter_mut().find(|l| l.id == new.id).ok_or_else(|| anyhow::anyhow!("no such account"))?;
        std::mem::replace(l, new).muted
    };
    if was == muted {
        return Ok(());
    }
    let push = INSTALL.get().and_then(|i| load_push(&i.dir)).filter(|p| p.message_token.is_some());
    runtime()
        .spawn(async move {
            app.command(Command::Quiet { on: muted }).await;
            if let Some(push) = push {
                app.command(push.command(muted)).await;
            }
        })
        .await?;
    Ok(())
}

/// The system's call screen following the running accounts (Android, iOS), a task each.
static FOLLOWERS: Mutex<Vec<tokio::task::JoinHandle<()>>> = Mutex::new(Vec::new());

/// One start at a time: a push and the screen may both ask.
static STARTING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// The settings the accounts running were started from: what one that did not start is tried again with.
static STARTED: Mutex<Option<accounts::Install>> = Mutex::new(None);

/// Give account `label` the push token saved, when there is a gateway to enrol it at.
fn enrol(label: &accounts::Label, app: &App, settings: &accounts::Install) {
    let Some(push) = INSTALL.get().and_then(|i| load_push(&i.dir)).filter(|_| settings.first.push_gateway.is_some()) else { return };
    let (id, app, command) = (label.id.clone(), app.clone(), push.command(label.muted));
    runtime().spawn(async move {
        if let dsip_app::Response::Error { message } = app.command(command).await {
            tracing::warn!(%message, "account {id}: the push token was not taken");
        }
    });
}

/// Try again the accounts that did not start while others run: those that start now are followed like the others. The
/// others are not touched.
pub(crate) async fn retry() -> anyhow::Result<()> {
    let _one = STARTING.lock().await;
    let settings = STARTED.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let (Some(before), Some(settings)) = (current(), settings) else { return Ok(()) };
    let failed: Vec<_> = before.failed().iter().map(|(l, _)| l.id.clone()).collect();
    for id in failed {
        let Some((label, cfg)) = settings.configs().into_iter().find(|(l, _)| l.id == id) else { continue };
        let Some(all) = current() else { return Ok(()) };
        let all = runtime().spawn(async move { all.again(label, cfg).await }).await?;
        // stopped meanwhile: what started stops too
        let stopped = {
            let mut now = running().lock().unwrap_or_else(|e| e.into_inner());
            match now.is_some() {
                true => {
                    *now = Some(all.clone());
                    false
                }
                false => true,
            }
        };
        let app = all.running().iter().find(|(l, _)| l.id == id).cloned();
        if stopped {
            if let Some((_, app)) = app {
                runtime().spawn(async move { app.stop().await }).await?;
            }
            return Ok(());
        }
        if let Some((label, app)) = &app {
            enrol(label, app, &settings);
            if cfg!(any(target_os = "android", target_os = "ios")) {
                let _guard = runtime().enter();
                FOLLOWERS.lock().unwrap_or_else(|e| e.into_inner()).push(follow(all.clone(), id.clone()));
            }
        }
        crate::api::app::tried_again(&all, &id);
    }
    Ok(())
}

/// Start the accounts of `settings`, or leave those running (a push may have started them before the screen did, or the
/// other way round): the build's push gateway when the settings name none, the push token saved, and on a phone the
/// system's call screen following their calls. An error when none starts.
pub(crate) async fn start(mut settings: accounts::Install) -> anyhow::Result<()> {
    let _one = STARTING.lock().await;
    if current().is_some() {
        return Ok(());
    }
    // The keys in the system's store (A6a): an identity made before they were is moved in now.
    dsip_app::keys::use_system_store();
    let folders: Vec<_> = settings.each().into_iter().map(|a| a.settings.identity).collect();
    runtime().spawn_blocking(move || folders.iter().for_each(|f| dsip_app::keys::ready_identity(f))).await?;
    let install = INSTALL.get();
    if settings.first.push_gateway.is_none() {
        settings.first.push_gateway = install.and_then(|i| i.gateway.clone());
    }
    let all = runtime().spawn(Accounts::open(settings.configs())).await??;
    if all.running().is_empty() {
        // with one account, why is all there is to say
        let why: Vec<_> = all.failed().iter().map(|(_, why)| why.as_str()).collect();
        anyhow::bail!(why.join("; "));
    }
    *LABELS.lock().unwrap_or_else(|e| e.into_inner()) = settings.each().into_iter().map(|a| a.label).collect();
    if cfg!(any(target_os = "android", target_os = "ios")) {
        let _guard = runtime().enter();
        let tasks = all.running().iter().map(|(l, _)| follow(all.clone(), l.id.clone())).collect();
        *FOLLOWERS.lock().unwrap_or_else(|e| e.into_inner()) = tasks;
    }
    // each account has a wake key and handle of its own at the gateway, all for the one token
    for (label, app) in all.running() {
        enrol(label, app, &settings);
    }
    *STARTED.lock().unwrap_or_else(|e| e.into_inner()) = Some(settings);
    *running().lock().unwrap_or_else(|e| e.into_inner()) = Some(all);
    Ok(())
}

/// The accounts stopped: the system's call screen ends every call it was showing.
pub(crate) fn stopped() {
    let followers = std::mem::take(&mut *FOLLOWERS.lock().unwrap_or_else(|e| e.into_inner()));
    if !followers.is_empty() {
        followers.iter().for_each(|f| f.abort());
        say(vec![SystemEvent::Reset]);
    }
}

/// `command` done by every account running, at once: what went wrong at each that did not.
async fn tell_all(all: &Accounts, command: impl Fn(&str) -> Command) -> Vec<String> {
    let asked: Vec<_> = all.running().iter().map(|(l, app)| (app.clone(), command(&l.id))).collect();
    let asked: Vec<_> = asked.into_iter().map(|(app, c)| runtime().spawn(async move { app.command(c).await })).collect();
    let mut wrong = vec![];
    for a in asked {
        match a.await {
            Ok(dsip_app::Response::Error { message }) => wrong.push(message),
            Ok(_) => {}
            Err(e) => wrong.push(e.to_string()),
        }
    }
    wrong
}

/// Native code's way to the app, woken by a push: start the accounts from the settings saved, unless they run. Those
/// that run may have lost their connections while the system kept the network from them, and be waiting out a backoff:
/// they dial now (their bindings then come back by themselves, W§5.4).
///
/// Impl: a push says which session or message it is for and not which account, so every account wakes.
pub(crate) async fn wake() -> anyhow::Result<()> {
    if let Some(all) = current() {
        tracing::info!("woken while running: connections that were lost are dialled now");
        let _ = tell_all(&all, |_| Command::Reconnect).await;
        return retry().await;
    }
    let install = INSTALL.get().ok_or_else(|| anyhow::anyhow!("not installed"))?;
    let text = std::fs::read_to_string(install.dir.join("settings.json"))
        .map_err(|e| anyhow::anyhow!("no settings to start from: {e}"))?;
    start(accounts::Install::parse(&text)?).await
}

/// Which of an install's tokens native code gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tokens {
    /// FCM's one token, or PushKit's.
    Calls,
    /// APNs' alert token (spec-gap 178).
    Messages,
}

/// The tokens kept in `saved`, with `which` now `token` (empty: none) on `app`, and for APNs its `environment`. A
/// token from another provider replaces everything kept.
pub(crate) fn with_token(saved: Option<PushToken>, which: Tokens, provider: &str, app: &str, token: &str, environment: Option<&str>) -> Option<PushToken> {
    let mut t = saved.filter(|t| t.provider == provider).unwrap_or_else(|| PushToken { provider: provider.into(), ..Default::default() });
    t.environment = environment.filter(|e| !e.is_empty()).map(str::to_string);
    match which {
        Tokens::Calls => (t.app, t.token) = (app.into(), token.into()),
        Tokens::Messages => {
            let given = !token.is_empty();
            (t.message_app, t.message_token) = (given.then(|| app.to_string()), given.then(|| token.to_string()))
        }
    }
    (!t.is_empty()).then_some(t)
}

/// Native code's way to the app: one of the platform's push tokens (empty: none), and for APNs its `environment`,
/// kept for every start and given to the app now if it runs.
pub(crate) async fn set_push(which: Tokens, provider: &str, app: &str, token: &str, environment: Option<&str>) -> anyhow::Result<()> {
    let install = INSTALL.get().ok_or_else(|| anyhow::anyhow!("not installed"))?;
    let token = with_token(load_push(&install.dir), which, provider, app, token, environment);
    save_push(&install.dir, token.as_ref())?;
    if let Some(all) = current() {
        let none = Command::Push { provider: None, app: None, token: None, environment: None, message_app: None, message_token: None };
        let wrong = tell_all(&all, |id| token.as_ref().map(|t| t.command(label_of(id).1)).unwrap_or(none.clone())).await;
        anyhow::ensure!(wrong.is_empty(), wrong.join("; "));
    }
    Ok(())
}

/// What the system's call screen is told.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum SystemEvent {
    /// A call ringing in, and its session: what a wake named it (W§5.2).
    Incoming {
        /// The app's call id.
        id: u64,
        /// Who calls, as a person reads it.
        name: String,
        /// The caller's DID.
        address: String,
        /// The DSIP session id.
        session: String,
    },
    /// A call placed, or one already up when the screen first hears of it.
    Outgoing {
        /// The app's call id.
        id: u64,
        /// Who is called.
        name: String,
        /// Their DID.
        address: String,
    },
    /// Answered.
    Connected {
        /// The app's call id.
        id: u64,
    },
    /// Held here, or resumed: the system may hold it too, for a call of another app's.
    Held {
        /// The app's call id.
        id: u64,
        /// Held from now on, or not.
        on: bool,
    },
    /// Over.
    Ended {
        /// The app's call id.
        id: u64,
    },
    /// A call was refused before it was the app's: one a push had the system ring for rings no more.
    Refused {
        /// The DSIP session id.
        session: String,
    },
    /// The app stopped: every call it had is over.
    Reset,
    /// A message from someone else arrived: for the system to tell of while no screen of the app is there to (a
    /// phone woken by a push runs the core alone; found on a real device: the message synced and nothing said so).
    Message {
        /// The conversation, as [`Accounts::conversation_name`] names it: opaque to the system.
        conversation: String,
        /// The message's id.
        message: String,
        /// Who sent it, as a person reads it: the name the user gave them, or the DID shortened.
        name: String,
        /// Its text, for a text message.
        #[serde(skip_serializing_if = "Option::is_none")]
        text: Option<String>,
        /// What it is when it has no text: `audio`, `image`, `file`, …
        what: String,
    },
}

/// What the system is told of a message that arrived, if it is someone else's; `account`: what the account it is for is
/// called.
pub(crate) fn message_event(message: &dsip_app::MessageView, state: &State, account: Option<&str>) -> Option<SystemEvent> {
    if message.mine {
        return None;
    }
    let name = state.names.get(&message.from).filter(|n| !n.is_empty()).cloned().unwrap_or_else(|| short_did(&message.from));
    let name = with_account(name, account);
    Some(SystemEvent::Message { conversation: message.conversation.clone(), message: message.id.clone(), name, text: message.text.clone(), what: message.kind.clone() })
}

/// The calls as the system's call screen has them, kept in step with the app's: whether each was told answered, and held.
#[derive(Default)]
pub(crate) struct SystemCalls {
    told: BTreeMap<u64, (bool, bool)>,
    /// The calls of a muted account that ring in the app alone, not told of unless they are answered.
    unheard: std::collections::BTreeSet<u64>,
}

fn answered(call: &CallView) -> bool {
    matches!(call.state, CallState::Answered { .. })
}

fn ended(call: &CallView) -> bool {
    matches!(call.state, CallState::Ended { .. })
}

impl SystemCalls {
    /// What the screen needs to hear to show the app's calls as `state` has them (as Dart's `SystemCalls.sync`).
    /// `account`: what the account is called, said beside who calls. A `muted` account's call does not ring there: one
    /// a push has ringing stops, and the app shows it.
    pub(crate) fn sync(&mut self, state: &State, account: Option<&str>, muted: bool) -> Vec<SystemEvent> {
        let mut said = Vec::new();
        self.unheard.retain(|id| state.calls.get(id).is_some_and(|c| !ended(c)));
        let live: Vec<&CallView> = state.calls.values().filter(|c| !ended(c)).collect();
        for call in &live {
            let up = answered(call);
            match self.told.get_mut(&call.id) {
                None => {
                    let ringing_in = call.direction == Direction::Incoming && call.state == CallState::Ringing;
                    if muted && ringing_in {
                        if self.unheard.insert(call.id) {
                            said.push(SystemEvent::Refused { session: call.session.clone() });
                        }
                        continue;
                    }
                    // one the user let ring in the app alone goes on there when the account is no longer muted
                    if ringing_in && self.unheard.contains(&call.id) {
                        continue;
                    }
                    let (id, name, address) = (call.id, with_account(name_for(call), account), call.peer.clone());
                    if call.direction == Direction::Incoming && call.state == CallState::Ringing {
                        said.push(SystemEvent::Incoming { id, name, address, session: call.session.clone() });
                    } else {
                        said.push(SystemEvent::Outgoing { id, name, address });
                        if up {
                            said.push(SystemEvent::Connected { id });
                        }
                    }
                    if call.held {
                        said.push(SystemEvent::Held { id, on: true });
                    }
                    self.told.insert(call.id, (up, call.held));
                }
                Some(told) => {
                    if up && !told.0 {
                        said.push(SystemEvent::Connected { id: call.id });
                    }
                    if call.held != told.1 {
                        said.push(SystemEvent::Held { id: call.id, on: call.held });
                    }
                    *told = (up, call.held);
                }
            }
        }
        let gone: Vec<u64> = self.told.keys().filter(|id| !live.iter().any(|c| c.id == **id)).copied().collect();
        for id in gone {
            self.told.remove(&id);
            said.push(SystemEvent::Ended { id });
        }
        said
    }
}

/// `name`, and which account of several it is for.
fn with_account(name: String, account: Option<&str>) -> String {
    match account {
        Some(a) => format!("{name} · {a}"),
        None => name,
    }
}

/// Who a call is with, as a person reads it: the name it came with (a claim), or the DID shortened as the app shows it.
fn name_for(call: &CallView) -> String {
    call.peer_name.clone().filter(|n| !n.is_empty()).unwrap_or_else(|| short_did(&call.peer))
}

/// `did:key:z6MkhaXgBZDvotDkL5257faiztiGiC2QtKLGpbnnEGta2doK` → `did:key:z6MkhaXg…2doK` (Dart's `shortDid`).
fn short_did(did: &str) -> String {
    let (method, key) = match did.rfind(':') {
        Some(i) => did.split_at(i + 1),
        None => ("", did),
    };
    let chars: Vec<char> = key.chars().collect();
    if chars.len() <= 14 {
        return did.to_string();
    }
    let head: String = chars[..8].iter().collect();
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{method}{head}…{tail}")
}

/// The events not yet read, one JSON object each.
fn queue() -> &'static (mpsc::Sender<String>, Mutex<mpsc::Receiver<String>>) {
    static QUEUE: OnceLock<(mpsc::Sender<String>, Mutex<mpsc::Receiver<String>>)> = OnceLock::new();
    QUEUE.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        (tx, Mutex::new(rx))
    })
}

fn say(events: Vec<SystemEvent>) {
    for event in events {
        match serde_json::to_string(&event) {
            Ok(json) => {
                let _ = queue().0.send(json);
            }
            Err(e) => tracing::warn!(%e, "a call event did not serialize"),
        }
    }
}

/// The next event for the system's call screen, waiting up to `within`.
pub(crate) fn next_event(within: Duration) -> Option<String> {
    queue().1.lock().unwrap_or_else(|e| e.into_inner()).recv_timeout(within).ok()
}

/// Follow the calls and messages of account `id` for the system until aborted.
fn follow(all: Accounts, id: String) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let Some(app) = all.get(&id) else { return };
        let mut changes = app.subscribe();
        let mut calls = SystemCalls::default();
        let (name, muted) = label_of(&id);
        say(calls.sync(&app.state(), name.as_deref(), muted));
        loop {
            let change = changes.recv().await;
            let (account, muted) = label_of(&id);
            match change {
                Ok(Change::Stopped) | Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
                Ok(Change::CallRefused { session }) => say(vec![SystemEvent::Refused { session }]),
                Ok(Change::Message { mut message }) => {
                    message.conversation = all.conversation_name(&id, &message.conversation);
                    let told = message_event(&message, &app.state(), account.as_deref()).filter(|_| !muted);
                    say(told.into_iter().collect());
                }
                Ok(_) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => say(calls.sync(&app.state(), account.as_deref(), muted)),
            }
        }
    })
}

/// What the user did at the system's call screen.
#[derive(Debug, Deserialize)]
pub(crate) struct Action {
    action: String,
    id: u64,
    #[serde(default)]
    on: Option<bool>,
    #[serde(default)]
    reason: Option<String>,
}

/// The command for `action` on the app as `state` has it, if any (as Dart's `SystemCalls._act`): ending a call ringing
/// in declines it; Do Not Disturb or a blocked caller at the system declines a call it would not let ring. Answered there, a
/// call holds the one the user is on: nothing there says that it would end.
pub(crate) fn command_for(action: &Action, state: &State) -> Option<Command> {
    let call = state.calls.get(&action.id).filter(|c| !ended(c))?;
    let ringing_in = call.direction == Direction::Incoming && call.state == CallState::Ringing;
    let id = Some(action.id);
    Some(match action.action.as_str() {
        "answer" if ringing_in => Command::HoldAndAnswer { call: id, video: false },
        "hold" => match action.on.unwrap_or(true) {
            true if answered(call) && !call.held => Command::Hold { call: id },
            false if call.held => Command::Resume { call: id },
            _ => return None,
        },
        "end" if ringing_in => Command::Decline { call: id },
        "end" => Command::Hangup { call: id },
        "failed" if ringing_in && action.reason.as_deref() == Some("filtered") => Command::Decline { call: id },
        "mute" => match action.on.unwrap_or(true) {
            true if !call.muted => Command::Mute { call: id },
            false if call.muted => Command::Unmute { call: id },
            _ => return None,
        },
        _ => return None,
    })
}

/// What the user did at a message's notification.
#[derive(Debug, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub(crate) enum MessageAction {
    /// Mark the conversation read, through the message told of.
    Read { conversation: String, message: String },
    /// Answer with `text`, having read the message told of.
    Reply { conversation: String, message: String, text: String },
}

impl MessageAction {
    fn conversation(&self) -> &str {
        match self {
            MessageAction::Read { conversation, .. } | MessageAction::Reply { conversation, .. } => conversation,
        }
    }

    /// The account it is for, and it with the group id that account knows its conversation by.
    fn of(mut self, all: &Accounts) -> anyhow::Result<(App, MessageAction)> {
        let (account, group) = all.conversation_of(self.conversation());
        let app = all.get(account).cloned().ok_or_else(|| anyhow::anyhow!("this account is not running"))?;
        let group = group.to_string();
        match &mut self {
            MessageAction::Read { conversation, .. } | MessageAction::Reply { conversation, .. } => *conversation = group,
        }
        Ok((app, self))
    }

    /// The commands it is, in order.
    pub(crate) fn commands(self) -> Vec<Command> {
        let read = |conversation, message| Command::Read { conversation, through: Some(message) };
        match self {
            MessageAction::Read { conversation, message } => vec![read(conversation, message)],
            MessageAction::Reply { conversation, message, text } => {
                vec![Command::Message { to: conversation.clone(), text }, read(conversation, message)]
            }
        }
    }
}

/// How long what was done at a notification may wait to leave this device before the system may stop the process.
const SENDING: Duration = Duration::from_secs(5);

/// Carry out what the user did at a message's notification (`json` a [`MessageAction`]), starting the app when the
/// system has stopped it since. A reply is kept before this returns, so one that did not go in time goes at the next
/// start.
pub(crate) async fn act_on_message(json: &str) -> anyhow::Result<()> {
    let action: MessageAction = serde_json::from_str(json)?;
    if current().is_none() {
        wake().await?;
    }
    let (app, action) = action.of(&current().ok_or_else(|| anyhow::anyhow!("the app is not running"))?)?;
    runtime()
        .spawn(async move {
            let conversation = action.conversation().to_string();
            for command in action.commands() {
                if let dsip_app::Response::Error { message } = app.command(command).await {
                    anyhow::bail!(message);
                }
            }
            let waiting = |s: &State| s.messaging.conversations.iter().any(|c| c.group == conversation && c.pending > 0);
            let until = tokio::time::Instant::now() + SENDING;
            while waiting(&app.state()) && tokio::time::Instant::now() < until {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            Ok(())
        })
        .await?
}

/// Carry out what the user did at the system's call screen (`json` an [`Action`]).
pub(crate) async fn act(json: &str) -> anyhow::Result<()> {
    let action: Action = serde_json::from_str(json)?;
    let all = current().ok_or_else(|| anyhow::anyhow!("the app is not running"))?;
    // a call that is gone: nothing to do, as when it has ended
    let Some(app) = all.of_call(action.id).cloned() else { return Ok(()) };
    if let Some(command) = command_for(&action, &app.state()) {
        let done = runtime().spawn(async move {
            match (app.command(command.clone()).await, command) {
                // a call placed here that nobody answered yet cannot be held: it ends for the one answered
                (dsip_app::Response::Error { .. }, Command::HoldAndAnswer { call, .. }) => app.command(Command::Answer { call }).await,
                (done, _) => done,
            }
        });
        if let dsip_app::Response::Error { message } = done.await? {
            anyhow::bail!(message);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANN: &str = "did:key:z6MkhaXgBZDvotDkL5257faiztiGiC2QtKLGpbnnEGta2doK";

    fn call(id: u64, direction: Direction, state: CallState) -> CallView {
        CallView {
            id,
            session: format!("01K8S0E8M3000000000INVITE0{id}"),
            peer: ANN.into(),
            peer_name: Some("Ann".into()),
            direction,
            state,
            muted: false,
            held: false,
            held_by_them: false,
            media: false,
            pq_media: false,
            encryption: None,
            via: None,
            error: None,
            sound: None,
            video: false,
            camera: false,
            far_video: false,
            video_offered: false,
            in_clear: false,
            waiting: false,
            camera_wanted: false,
            video_asked: false,
            video_refused: false,
            pictures: None,
        }
    }

    fn state(calls: Vec<CallView>) -> State {
        State { calls: calls.into_iter().map(|c| (c.id, c)).collect(), ..Default::default() }
    }

    fn up() -> CallState {
        CallState::Answered { answered_by: "user".into() }
    }

    #[test]
    fn a_call_is_told_as_it_goes() {
        let mut calls = SystemCalls::default();
        let mut c = call(7, Direction::Incoming, CallState::Ringing);
        assert_eq!(
            calls.sync(&state(vec![c.clone()]), None, false),
            vec![SystemEvent::Incoming {
                id: 7,
                name: "Ann".into(),
                address: ANN.into(),
                session: "01K8S0E8M3000000000INVITE07".into()
            }]
        );
        assert!(calls.sync(&state(vec![c.clone()]), None, false).is_empty(), "told once");
        c.state = up();
        assert_eq!(calls.sync(&state(vec![c.clone()]), None, false), vec![SystemEvent::Connected { id: 7 }]);
        c.held = true;
        assert_eq!(calls.sync(&state(vec![c.clone()]), None, false), vec![SystemEvent::Held { id: 7, on: true }]);
        assert!(calls.sync(&state(vec![c.clone()]), None, false).is_empty(), "told once");
        c.held = false;
        assert_eq!(calls.sync(&state(vec![c.clone()]), None, false), vec![SystemEvent::Held { id: 7, on: false }]);
        c.state = CallState::Ended { reason: "user.hangup".into() };
        assert_eq!(calls.sync(&state(vec![c]), None, false), vec![SystemEvent::Ended { id: 7 }], "an ended call is over");
        assert!(calls.sync(&state(vec![]), None, false).is_empty());
    }

    #[test]
    fn a_call_and_a_message_say_which_account_of_several_they_are_for() {
        let ringing = state(vec![call(7, Direction::Incoming, CallState::Ringing)]);
        let said = SystemCalls::default().sync(&ringing, Some("Work"), false);
        assert!(matches!(&said[..], [SystemEvent::Incoming { name, .. }] if name == "Ann · Work"), "{said:?}");

        // muted: a push that has it ringing is told to stop, once, and nothing rings; answered in the app, it is a call
        // like any other
        let mut calls = SystemCalls::default();
        let said = calls.sync(&ringing, Some("Work"), true);
        assert!(matches!(&said[..], [SystemEvent::Refused { session }] if session.ends_with('7')), "{said:?}");
        assert!(calls.sync(&ringing, Some("Work"), true).is_empty());
        assert!(calls.sync(&ringing, Some("Work"), false).is_empty(), "no longer muted: it rings on in the app");
        let answered = state(vec![call(7, Direction::Incoming, up())]);
        let said = calls.sync(&answered, Some("Work"), true);
        assert!(matches!(&said[..], [SystemEvent::Outgoing { id: 7, .. }, SystemEvent::Connected { id: 7 }]), "{said:?}");

        // and no alert token of its own: the system would show a message that came by it
        let token = PushToken { provider: "apns".into(), app: "v".into(), token: "t".into(), message_app: Some("a".into()), message_token: Some("m".into()), ..Default::default() };
        assert!(matches!(token.command(true), Command::Push { token: Some(_), message_app: None, message_token: None, .. }));
    }

    #[test]
    fn a_call_already_up_is_told_as_placed_and_connected() {
        let mut calls = SystemCalls::default();
        let mut c = call(3, Direction::Incoming, up());
        c.peer_name = None;
        assert_eq!(
            calls.sync(&state(vec![c]), None, false),
            vec![
                SystemEvent::Outgoing { id: 3, name: "did:key:z6MkhaXg…2doK".into(), address: ANN.into() },
                SystemEvent::Connected { id: 3 },
            ]
        );
    }

    fn action(json: &str) -> Action {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn what_the_user_does_there_is_a_command() {
        let ringing = state(vec![call(7, Direction::Incoming, CallState::Ringing)]);
        let for_ringing = |json| command_for(&action(json), &ringing);
        assert!(matches!(for_ringing(r#"{"action":"answer","id":7}"#), Some(Command::HoldAndAnswer { call: Some(7), video: false })));
        assert!(for_ringing(r#"{"action":"hold","id":7,"on":true}"#).is_none(), "not up");
        assert!(matches!(for_ringing(r#"{"action":"end","id":7}"#), Some(Command::Decline { call: Some(7) })));
        assert!(matches!(
            for_ringing(r#"{"action":"failed","id":7,"reason":"filtered"}"#),
            Some(Command::Decline { call: Some(7) })
        ));
        assert!(for_ringing(r#"{"action":"failed","id":7,"reason":"busy"}"#).is_none(), "rings on in the app");
        assert!(for_ringing(r#"{"action":"answer","id":8}"#).is_none(), "no such call");

        let mut on = call(7, Direction::Outgoing, up());
        let talking = state(vec![on.clone()]);
        let for_talking = |json| command_for(&action(json), &talking);
        assert!(matches!(for_talking(r#"{"action":"end","id":7}"#), Some(Command::Hangup { call: Some(7) })));
        assert!(for_talking(r#"{"action":"answer","id":7}"#).is_none());
        assert!(matches!(for_talking(r#"{"action":"mute","id":7,"on":true}"#), Some(Command::Mute { call: Some(7) })));
        assert!(for_talking(r#"{"action":"mute","id":7,"on":false}"#).is_none(), "not muted");
        assert!(matches!(for_talking(r#"{"action":"hold","id":7,"on":true}"#), Some(Command::Hold { call: Some(7) })));
        assert!(for_talking(r#"{"action":"hold","id":7,"on":false}"#).is_none(), "not held");
        let mut held = on.clone();
        held.held = true;
        let held = state(vec![held]);
        assert!(matches!(command_for(&action(r#"{"action":"hold","id":7,"on":false}"#), &held), Some(Command::Resume { call: Some(7) })));
        assert!(command_for(&action(r#"{"action":"hold","id":7,"on":true}"#), &held).is_none(), "held already");
        on.muted = true;
        let muted = state(vec![on]);
        assert!(matches!(
            command_for(&action(r#"{"action":"mute","id":7,"on":false}"#), &muted),
            Some(Command::Unmute { call: Some(7) })
        ));
    }

    #[test]
    fn the_push_token_is_kept_in_the_apps_folder() {
        // A folder not made yet: the platform may give a token before the app is set up.
        let dir = std::env::temp_dir().join(format!("dsip-app-push-{}", std::process::id())).join("support");
        assert_eq!(load_push(&dir), None);
        let token = PushToken { provider: "fcm".into(), app: "dsip-test".into(), token: "token-1".into(), ..Default::default() };
        save_push(&dir, Some(&token)).unwrap();
        assert_eq!(load_push(&dir), Some(token.clone()));
        assert!(matches!(token.command(false), Command::Push { token: Some(t), .. } if t == "token-1"));
        save_push(&dir, None).unwrap();
        save_push(&dir, None).unwrap();
        assert_eq!(load_push(&dir), None);
        std::fs::remove_dir_all(dir.parent().unwrap()).unwrap();

        // kept before APNs' environment was: read as production
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(push_path(&dir), r#"{"provider":"apns","app":"com.feryx.dsip.voip","token":"ab12"}"#).unwrap();
        assert!(matches!(load_push(&dir).unwrap().command(false), Command::Push { environment: None, .. }));
        std::fs::remove_dir_all(dir.parent().unwrap()).unwrap();
    }

    #[test]
    fn an_iphones_two_tokens_are_kept_together_as_they_come() {
        let voip = |saved, token| with_token(saved, Tokens::Calls, "apns", "com.feryx.dsip.voip", token, Some("sandbox"));
        let alert = |saved, token| with_token(saved, Tokens::Messages, "apns", "com.feryx.dsip", token, Some("sandbox"));

        // the alert token may come first: messages alone
        let t = alert(None, "alert-1").unwrap();
        let Command::Push { token, message_app, message_token, .. } = t.command(false) else { panic!() };
        assert_eq!((token, message_app.as_deref(), message_token.as_deref()), (None, Some("com.feryx.dsip"), Some("alert-1")));

        // then PushKit's: both, in one command
        let t = voip(Some(t), "voip-1").unwrap();
        let Command::Push { app, token, environment, message_token, .. } = t.command(false) else { panic!() };
        assert_eq!((app.as_deref(), token.as_deref(), environment.as_deref(), message_token.as_deref()),
                   (Some("com.feryx.dsip.voip"), Some("voip-1"), Some("sandbox"), Some("alert-1")));

        // a token gone leaves the other; both gone, nothing
        let t = alert(Some(t), "").unwrap();
        assert!(matches!(t.command(false), Command::Push { token: Some(_), message_token: None, message_app: None, .. }));
        assert_eq!(voip(Some(t), ""), None);

        // another provider's token replaces what was kept
        let kept = alert(None, "alert-1");
        let fcm = with_token(kept, Tokens::Calls, "fcm", "dsip-test", "fcm-1", None).unwrap();
        assert_eq!(fcm.message_token, None);
    }

    #[test]
    fn a_message_from_someone_else_is_told_with_the_name_the_user_gave() {
        let message: dsip_app::MessageView = serde_json::from_value(serde_json::json!({
            "conversation": "G1", "id": "M1", "from": "did:key:z6MkhaXgBZDvotDkL5257faiztiGiC2QtKLGpbnnEGta2doK", "mine": false,
            "kind": "text", "text": "are you there?", "sent_at": 1_790_000_000,
        }))
        .unwrap();
        let mut s = state(vec![]);
        let told = message_event(&message, &s, None).unwrap();
        assert_eq!(
            serde_json::to_value(&told).unwrap(),
            serde_json::json!({"kind": "message", "conversation": "G1", "message": "M1", "name": "did:key:z6MkhaXg…2doK", "text": "are you there?", "what": "text"})
        );
        s.names.insert(message.from.clone(), "Carol".into());
        assert!(matches!(message_event(&message, &s, None), Some(SystemEvent::Message { name, .. }) if name == "Carol"));
        // one's own, synced from another device, is not told
        let mine = dsip_app::MessageView { mine: true, ..message };
        assert_eq!(message_event(&mine, &s, None), None);
    }

    #[test]
    fn what_the_user_does_at_a_messages_notification_is_commands() {
        let commands = |json| serde_json::from_str::<MessageAction>(json).unwrap().commands();
        let is_read = |c: &Command| matches!(c, Command::Read { conversation, through: Some(m) } if conversation == "G1" && m == "M1");
        let read = commands(r#"{"action":"read","conversation":"G1","message":"M1"}"#);
        assert!(read.len() == 1 && is_read(&read[0]), "{read:?}");
        let reply = commands(r#"{"action":"reply","conversation":"G1","message":"M1","text":"on my way"}"#);
        assert!(matches!(&reply[0], Command::Message { to, text } if to == "G1" && text == "on my way"), "{reply:?}");
        assert!(reply.len() == 2 && is_read(&reply[1]), "answered is read: {reply:?}");
    }

    #[test]
    fn a_did_is_shortened_as_the_app_shows_it() {
        assert_eq!(short_did(ANN), "did:key:z6MkhaXg…2doK");
        assert_eq!(short_did("did:web:example.com"), "did:web:example.com");
    }
}
