//! `dsip-app` — the running DSIP client (app plan stage A2): one long-lived [`App`] that owns the identity and a
//! [`dsip_phone::Phone`], keeps the [`State`] a screen shows, publishes every change to it as one [`Change`], and
//! carries out [`Command`]s. A screen, the CLI (through the [`control`] socket) and a test drive the same `App`, so
//! they cannot behave differently.
//!
//! ```no_run
//! # async fn demo() -> Result<(), dsip_app::Error> {
//! use dsip_app::{App, Command, Config};
//!
//! let identity = dsip_phone::Identity::load(std::path::Path::new("alice"))?;
//! let app = App::start(Config::new(identity, "wss://relay.example:8443/dsip")).await?;
//! let mut changes = app.subscribe();
//! app.command(Command::Call { to: "did:dsip:…".into(), video: false }).await;
//! while let Ok(change) = changes.recv().await {
//!     println!("{change:?}");
//! }
//! # Ok(()) }
//! ```
//!
//! Every protocol decision stays in dsip-rs: the phone's endpoint core and call glue choose what is sent and when
//! media starts. This crate adds the state, the commands, the devices ([`audio`]) and the control socket.

#![deny(missing_docs)]

pub mod accounts;
pub mod audio;
pub mod backup;
mod blocked;
mod chat;
mod command;
pub mod holdmusic;
pub mod control;
mod devices;
mod early;
pub mod keys;
pub mod messaging;
pub mod pairing;
mod pixels;
pub mod profile;
pub mod servers;
pub mod video;
mod settings;
mod state;
#[cfg(windows)]
mod user_only;
pub mod wake;
pub mod web;

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{broadcast, mpsc};

pub use audio::HostKind;
pub use blocked::{Blocked, BLOCKED_FILE};
pub use command::{Command, Response};
pub use holdmusic::HoldMusic;
pub use messaging::MessagingConfig;
pub use settings::{init_identity, Mailbox, Settings};
pub use wake::WakeConfig;
pub use state::{
    Audio as AudioState, AudioDevice, CallEncryption, CallPictures, CallRecord, CallSound, CallState, CallView, Card, Change, ConversationView, DeviceView, Direction, FileWaits, Introduced, Me,
    MessageView, Messaging, PresenceState, PresenceView, Profile, Push, RecordingView, Registration, RequestView, State, Voice,
};

/// This build's version: the release's (a tag `vX.Y.Z` is this crate's version, `.github/workflows/release.yml`).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Where the identities followed are kept, in the identity directory beside the phone's `contacts.json`.
pub const FOLLOWING_FILE: &str = "following.json";

/// The names this device's user gave identities, kept in the identity directory: the app's own address book, never
/// sent anywhere.
pub const NAMES_FILE: &str = "names.json";

/// The call history ([`State::history`]), kept in the identity directory.
pub const HISTORY_FILE: &str = "calls.json";

/// Where recordings are made, in the identity's folder: each is moved to the media folder when sent, deleted when
/// dropped.
pub const RECORDINGS_DIR: &str = "recordings";

/// Calls kept in the history, the most recent.
pub const HISTORY_MAX: usize = 200;

/// The introductions sent ([`Messaging::introduced`]), kept in the identity directory.
pub const INTRODUCED_FILE: &str = "introductions.json";

/// The direct conversations deleted and not listed until a message comes or goes in them again, by group id, kept in
/// the identity directory.
pub const HIDDEN_FILE: &str = "hidden.json";

/// The longest name the user may give an identity, in characters.
pub const NAME_MAX: usize = 64;

/// How long after the last frame of theirs a video call is said to bring no picture ([`CallView::far_video`]): well
/// over the gap between two frames, short enough that a camera turned off is seen to be.
const FAR_VIDEO_GONE: Duration = Duration::from_millis(1500);

/// The presence states a device may publish (the `dsip-presence-state` registry, P§5).
pub const PRESENCE_STATES: &[&str] = &["available", "busy", "away", "dnd", "offline"];

/// The file in the identity's folder with the presence state its user chose; none while it is automatic.
pub const PRESENCE_FILE: &str = "presence";

/// The state in [`PRESENCE_FILE`].
fn kept_presence(dir: &std::path::Path) -> Option<String> {
    std::fs::read_to_string(dir.join(PRESENCE_FILE)).ok().map(|s| s.trim().to_string()).filter(|s| PRESENCE_STATES.contains(&s.as_str()))
}

/// Keep the state the user chose, so that an app started again, by a push too, does not show someone invisible as there.
fn keep_presence(dir: &std::path::Path, state: Option<&str>) {
    let path = dir.join(PRESENCE_FILE);
    let done = match state {
        Some(s) => std::fs::write(&path, s),
        None => std::fs::remove_file(&path).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) }),
    };
    if let Err(e) = done {
        tracing::warn!("presence: {}: {e}", path.display());
    }
}

/// Ended calls kept in [`State::calls`], the most recent.
pub const ENDED_KEPT: usize = 20;

/// Why the app could not start.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The phone: the identity, the relay, the binding.
    #[error(transparent)]
    Phone(#[from] dsip_phone::Error),
    /// The identity directory.
    #[error(transparent)]
    Identity(#[from] dsip_transport::Error),
    /// The audio devices.
    #[error("audio: {0}")]
    Audio(String),
    /// The settings: a value they hold, or a file they name.
    #[error("settings: {0}")]
    Settings(String),
    /// The messaging state, or its thread.
    #[error("messaging: {0}")]
    Messaging(String),
    /// Where the identity's keys are kept ([`keys`]).
    #[error("keys: {0}")]
    Keys(String),
}

/// How the app runs.
pub struct Config {
    /// Who it is.
    pub identity: dsip_phone::Identity,
    /// The relay it binds to (`wss://…/dsip`).
    pub relay: String,
    /// TLS for the relay; `None`: the platform's roots.
    pub tls: Option<Arc<rustls::ClientConfig>>,
    /// How it reaches the relay; `None`: over the network. Tests bind through `dsip-testkit`'s.
    pub dialer: Option<Arc<dyn dsip_phone::Dialer>>,
    /// Calls with sound (`Some`: through this host) or signalled only (`None`).
    pub audio: Option<HostKind>,
    /// Video calls through this host ([`video`]), on a platform that has video and with sound; `None`: audio only.
    pub video: Option<HostKind>,
    /// STUN servers for the calls' media.
    pub stun: Vec<String>,
    /// Where calls get TURN credentials, for when no direct path opens between the two sides (a phone on a mobile
    /// network): the relay's `/turn`. `None`: STUN only.
    pub turn: Option<dsip_transport::turn::TurnClient>,
    /// Messages through the identity's mailbox; `None`: calls only.
    pub messaging: Option<MessagingConfig>,
    /// The hints tier (§8.1): a `did:dsip` callee bound to another relay is called through it. Without messaging, the
    /// app publishes its own hint here, naming its relay (with messaging, the messaging thread does, with the mailbox).
    pub hints: Option<dsip_transport::hints::HintsClient>,
    /// How to reach other relays without `wss` (tests: `dsip-testkit`'s `Network::peers`).
    pub peer_dialer: Option<Arc<dyn dsip_transport::agent::PeerDialer>>,
    /// Seal this device's presence records (P§12): only the holders of its grants read them, never a relay. On by
    /// default.
    pub seal_presence: bool,
    /// The microphone and speaker to use (their [`AudioDevice::id`]s), `None` for the system's default of the kind.
    /// One no longer there is left for the default, with a warning.
    pub audio_devices: (Option<String>, Option<String>),
    /// Waking this device while it sleeps (A5d): the publisher's push gateway; `None`: never woken.
    pub wake: Option<WakeConfig>,
    /// Ring on the speaker for a call ringing here ([`audio::Audio::ring`]). On for a desktop; off for a phone, whose
    /// system rings for its calls (CallKit, Telecom).
    pub ring: bool,
    /// A call coming in makes no sound at all, neither the ring nor the beep of a call waiting: an account its user
    /// muted. It still shows, and can be answered.
    pub quiet: bool,
    /// Refuse a call from an identity this device has issued no live grant to, with `policy.first-contact-required`:
    /// it does not ring, and its caller is pointed at an introduction. Off here, as `dsip-phone` has it; the app's
    /// settings turn it on unless the user lets anyone call ([`Settings::calls_from_anyone`]).
    ///
    /// Spec: §19.4 "An `invite` from an identity holding no grant (and matching no other allow policy) is rejected".
    pub first_contact: bool,
    /// How long the grants this app issues last, and when it renews them ([`GrantPolicy`]).
    pub grants: GrantPolicy,
    /// The sound and camera shared with the other identities of this process; `None`: its own, by [`Config::audio`],
    /// [`Config::video`] and [`Config::audio_devices`], which are otherwise not read, but that `audio` without a host
    /// still means calls without sound.
    pub devices: Option<Devices>,
}

/// What the identities running in one process share: the microphone, speaker and camera, the numbers their calls go by,
/// and the one call they may be on together. Cheap to clone; clones are the same devices.
#[derive(Clone)]
pub struct Devices {
    audio: Option<Arc<audio::Audio>>,
    video: Option<Arc<video::Video>>,
    ids: Arc<AtomicU64>,
    apps: Arc<std::sync::Mutex<Vec<std::sync::Weak<Inner>>>>,
}

impl Devices {
    /// The devices of these hosts, `chosen` the microphone and speaker to use ([`Config::audio_devices`]).
    pub fn open(audio: Option<HostKind>, video: Option<HostKind>, chosen: &(Option<String>, Option<String>)) -> Result<Devices, Error> {
        let audio = audio.map(audio::Audio::new).transpose().map_err(Error::Audio)?;
        if let (Some(a), (input, output)) = (&audio, chosen) {
            if input.is_some() || output.is_some() {
                // Impl: a device chosen before and gone now (unplugged) is no reason not to start: the default serves
                if let Err(e) = a.choose(input.as_deref(), output.as_deref()) {
                    tracing::warn!("audio devices {input:?}, {output:?}: {e}; the system's defaults instead");
                }
            }
        }
        // video only with sound: it rides the call's media leg next to the audio
        let video = audio.as_ref().and(video).and_then(video::Video::new);
        Ok(Devices { audio: audio.map(Arc::new), video: video.map(Arc::new), ids: Arc::new(AtomicU64::new(1)), apps: Default::default() })
    }

    /// The apps running on these devices.
    fn apps(&self) -> Vec<App> {
        let mut apps = self.apps.lock().unwrap_or_else(|e| e.into_inner());
        apps.retain(|a| a.strong_count() > 0);
        apps.iter().filter_map(std::sync::Weak::upgrade).map(|inner| App { inner }).collect()
    }

    /// The calls any of them is on and does not hold, each with its app: one, but for the moment another is answered.
    fn active_calls(&self) -> Vec<(App, u64)> {
        self.apps().into_iter().flat_map(|a| a.active_calls().into_iter().map(move |id| (a.clone(), id))).collect()
    }
}

/// The lifetime of the grants the app issues when its user accepts a request, and their renewal.
///
/// Spec: §19.4 "Renewing a grant" (spec-gap 213): a grant is renewed by one that follows it and lasts longer, and
/// nothing is revoked. Impl: when to renew is the grantor's policy. A contact is kept until the user ends it
/// (`Command::RevokeGrants`), so a grant is renewed for as long as it is live; the renewal is made early enough to
/// reach, through its mailbox, a grantee that is away for days.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GrantPolicy {
    /// A grant, new or renewed, is valid this long (seconds).
    pub valid_s: i64,
    /// A grant with less than this left (seconds) is renewed.
    pub renew_s: i64,
    /// How often the grants are looked over (seconds); the first time shortly after the app starts.
    pub check_s: u64,
}

impl Default for GrantPolicy {
    /// 30 days, renewed in its last 10, looked over hourly.
    fn default() -> GrantPolicy {
        GrantPolicy { valid_s: messaging::GRANT_VALID_S, renew_s: 10 * 86_400, check_s: 3600 }
    }
}

impl Config {
    /// `identity` bound to `relay`, with the platform's audio devices and no STUN.
    pub fn new(identity: dsip_phone::Identity, relay: &str) -> Config {
        Config {
            identity,
            relay: relay.into(),
            tls: None,
            dialer: None,
            audio: Some(HostKind::System),
            video: Some(HostKind::System),
            stun: vec![],
            turn: None,
            messaging: None,
            hints: None,
            peer_dialer: None,
            seal_presence: true,
            audio_devices: (None, None),
            wake: None,
            ring: cfg!(not(any(target_os = "android", target_os = "ios"))),
            quiet: false,
            first_contact: false,
            grants: GrantPolicy::default(),
            devices: None,
        }
    }
}

/// How long a call placed waits for the callee's phone to say anything (§12.9 T-Establish, 5 to 60 s).
///
/// Impl: longer than the default of 15 s, since a phone that sleeps is woken by a push first, and one may take that long.
pub const REACH_WITHIN: Duration = Duration::from_secs(45);
/// How long a call placed says only that it is calling, before it says that it still waits ([`CallView::waiting`]).
pub const WAITING_AFTER: Duration = Duration::from_secs(3);

/// What a call's task is asked to do.
enum Action {
    Accept { video: bool },
    Decline,
    HangUp,
    AddVideo,
    Hold,
    Resume,
}

/// A call as its task holds it: one ringing here can still be answered, with this side's camera or without.
enum Held {
    Call(dsip_phone::Call),
    Ringing(dsip_phone::IncomingCall),
}

impl Held {
    fn accept(self, video: bool) -> Held {
        Held::Call(match self {
            Held::Ringing(c) if video => c.accept_with_video(),
            Held::Ringing(c) => c.accept(),
            Held::Call(c) => c, // answered already, or placed here: nothing to answer
        })
    }
}

impl std::ops::Deref for Held {
    type Target = dsip_phone::Call;

    fn deref(&self) -> &dsip_phone::Call {
        match self {
            Held::Call(c) => c,
            Held::Ringing(c) => &c.call,
        }
    }
}

impl std::ops::DerefMut for Held {
    fn deref_mut(&mut self) -> &mut dsip_phone::Call {
        match self {
            Held::Call(c) => c,
            Held::Ringing(c) => &mut c.call,
        }
    }
}

/// The app's hold on one call.
struct CallCtl {
    actions: mpsc::UnboundedSender<Action>,
    muted: Arc<AtomicBool>,
}

pub(crate) struct Inner {
    /// The lifetime and renewal of the grants issued ([`Config::grants`]).
    pub(crate) grants: GrantPolicy,
    pub(crate) phone: dsip_phone::Phone,
    pub(crate) state: std::sync::Mutex<State>,
    changes: broadcast::Sender<Change>,
    calls: std::sync::Mutex<HashMap<u64, CallCtl>>,
    /// The sound, camera and call numbers, shared with the other apps of this process ([`Config::devices`]).
    devices: Devices,
    /// The calls placed here asking for video, for the history (a call not answered never carried any).
    placed_video: std::sync::Mutex<std::collections::HashSet<u64>>,
    audio: Option<Arc<audio::Audio>>,
    /// Whether a call ringing here rings on the speaker ([`Config::ring`], then [`Command::Ring`]).
    ring: AtomicBool,
    /// Whether a call coming in makes no sound ([`Config::quiet`], then [`Command::Quiet`]).
    quiet: AtomicBool,
    /// The calls' video, where there is one ([`Config::video`]).
    video: Option<Arc<video::Video>>,
    messaging: std::sync::OnceLock<mpsc::UnboundedSender<messaging::Req>>,
    /// Whether the app was started with a mailbox ([`Config::messaging`]): [`Inner::messaging`] is set once it is up.
    messaging_wanted: bool,
    stopped: tokio::sync::watch::Sender<bool>,
    /// The identities followed, kept across restarts ([`FOLLOWING_FILE`] in the identity directory); held while
    /// writing it.
    following_file: std::sync::Mutex<std::path::PathBuf>,
    /// The names given identities ([`NAMES_FILE`] in the identity directory); held while writing it.
    names_file: std::sync::Mutex<std::path::PathBuf>,
    /// The identity's folder.
    identity_dir: std::path::PathBuf,
    /// The profile cards contacts sent ([`profile::CARDS_FILE`]); held while writing it.
    cards: std::sync::Mutex<std::collections::BTreeMap<String, profile::Kept>>,
    /// The direct conversations deleted ([`HIDDEN_FILE`]): not listed until a message comes or goes in one again.
    pub(crate) hidden: std::sync::Mutex<std::collections::BTreeSet<String>>,
    /// The direct conversations left on blocking someone ([`chat::FORMER_FILE`]).
    pub(crate) former: std::sync::Mutex<std::collections::BTreeMap<String, String>>,
    /// Held while the grants are looked up and shown ([`App::show_sharing`]).
    showing_sharing: tokio::sync::Mutex<()>,
    /// The waking task, when the app has a push gateway.
    wake: std::sync::OnceLock<mpsc::UnboundedSender<wake::Kick>>,
    /// What was last said of this device's presence ([`App::say_presence`]).
    said: std::sync::Mutex<Said>,
}

/// How long what is said of this device's presence may still wait to be sent: the phone leaves six seconds between two records
/// (P§8), and the one before may have waited too. Given up in that time, it was never sent, and what it replaced would stand.
const SAID_WAITS: Duration = Duration::from_secs(15);

/// What an app last said of its device's presence, and what that depends on besides the state.
#[derive(Debug, Default)]
struct Said {
    /// The state published (`None`: no record).
    state: Option<String>,
    /// When a state other than `available` and `reachable` was last said: see [`SAID_WAITS`].
    other: Option<std::time::Instant>,
    /// The state left with the relay to be shown while this device sleeps (P§13).
    asleep: Option<String>,
    /// The relay wakes this device for calls and keeps such a state.
    woken: bool,
    /// The user has the app in front ([`Command::InUse`]).
    in_use: bool,
}

/// The running client. Cheap to clone; clones are the same app.
#[derive(Clone)]
pub struct App {
    pub(crate) inner: Arc<Inner>,
}

impl App {
    /// Bind `cfg.identity` to its relay and start: incoming calls ring, commands are taken.
    pub async fn start(cfg: Config) -> Result<App, Error> {
        let devices = match cfg.devices {
            Some(d) => d,
            None => Devices::open(cfg.audio, cfg.video, &cfg.audio_devices)?,
        };
        let audio = devices.audio.clone().filter(|_| cfg.audio.is_some());
        let me = Me {
            identity: cfg.identity.meta.identity.clone(),
            device: cfg.identity.meta.device.clone(),
            display_name: cfg.identity.meta.display_name.clone(),
            holds_key: cfg.identity.controller.is_some(),
        };
        let identity_dir = cfg.identity.dir.clone();
        owners_alone(&identity_dir);
        // the relay-only hint, when no messaging thread publishes one with the mailbox
        let relay_hint = match (&cfg.hints, cfg.messaging.is_none()) {
            (Some(h), true) if cfg.identity.meta.identity.starts_with(dsip_core::did::DID_DSIP) => Some((h.clone(), cfg.identity.device.clone())),
            _ => None,
        };
        let mut b = dsip_phone::Phone::builder().identity(cfg.identity).relay(&cfg.relay).answer(dsip_phone::AnswerPolicy::Ring)
            // Impl: for the time apps before 0.12.0 are in use. Their delegations last a year (§7.4 "Lifetime"), and they
            // refuse an invite that presents a grant (W§5.1 "Whose call"): the phone names its grant by id only.
            .delegation_lifetime(dsip_phone::DelegationLifetime::Optional)
            .grant_claims(dsip_phone::GrantClaims::Omitted)
            // video the far end adds is shown without a question, as before; this side's camera stays off
            .added_media(dsip_phone::AddedMedia::Receive)
            .establish_timeout(REACH_WITHIN);
        if let Some(t) = cfg.tls {
            b = b.tls(t);
        }
        if let Some(d) = cfg.dialer {
            b = b.dialer(d);
        }
        let video = devices.video.clone().filter(|_| audio.is_some() && cfg.video.is_some());
        if let Some(a) = &audio {
            let mut media = a.media(cfg.stun);
            media.video = video.as_ref().map(|v| v.media());
            // B§7.1: with a peer that does the same, a call's media keys also take a secret each side sealed to the
            // other (X-Wing), so a recorded call does not open once the DTLS key exchange falls; with any other peer
            // the call is keyed by DTLS alone, as before
            b = b.media(dsip_phone::Media::Native(media)).post_quantum_media();
        }
        if let Some(h) = &cfg.hints {
            b = b.hints(h.clone());
        }
        if let Some(t) = cfg.turn {
            b = b.turn(t);
        }
        // one closure: the builder keeps the last `configure` given
        let (peer_dialer, first_contact) = (cfg.peer_dialer, cfg.first_contact);
        b = b.configure(move |c| {
            if let Some(p) = peer_dialer {
                c.peer_dialer = Some(p);
            }
            // §19.4: an invite from an identity holding no grant of ours is rejected, policy.first-contact-required
            c.first_contact_required = first_contact;
        });
        if cfg.seal_presence {
            b = b.seal_presence();
        }

        let phone = b.build().await?;
        let relay = cfg.relay.clone();
        let saved = |file: &str| std::fs::read(identity_dir.join(file)).ok();
        let cards = profile::load_cards(&identity_dir);
        let state = State {
            devices: vec![],
            profile: profile::load_profile(&identity_dir),
            cards: profile::views(&identity_dir, &cards, dsip_transport::now_s()),
            blocked: blocked::load(&identity_dir),
            me,
            messaging: Messaging {
                introduced: saved(INTRODUCED_FILE).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default(),
                ..Messaging::default()
            },
            history: saved(HISTORY_FILE).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default(),
            presence: PresenceState::default(),
            push: None,
            names: std::fs::read(identity_dir.join(NAMES_FILE)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default(),
            relay: cfg.relay,
            calls: Default::default(),
            audio: audio.as_ref().map(|a| a.view()).unwrap_or_else(|| AudioState { host: "none".into(), ..Default::default() }),
            video: video.is_some(),
            voice: Default::default(),
            hold_music: holdmusic::load(&identity_dir),
        };
        let (changes, _) = broadcast::channel(256);
        let app = App {
            inner: Arc::new(Inner {
                phone,
                state: std::sync::Mutex::new(state),
                changes,
                calls: Default::default(),
                devices,
                placed_video: Default::default(),
                audio,
                ring: AtomicBool::new(cfg.ring),
                quiet: AtomicBool::new(cfg.quiet),
                grants: cfg.grants,
                video,
                messaging: std::sync::OnceLock::new(),
                messaging_wanted: cfg.messaging.is_some(),
                stopped: tokio::sync::watch::channel(false).0,
                following_file: std::sync::Mutex::new(identity_dir.join(FOLLOWING_FILE)),
                names_file: std::sync::Mutex::new(identity_dir.join(NAMES_FILE)),
                hidden: std::sync::Mutex::new(saved(HIDDEN_FILE).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()),
                former: std::sync::Mutex::new({
                    let mut former: std::collections::BTreeMap<String, String> =
                        saved(chat::FORMER_FILE).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
                    // those left before they were noted here
                    former.extend(blocked::load(&identity_dir).into_iter().flat_map(|b| b.conversations.into_iter().map(move |g| (g, b.identity.clone()))));
                    former
                }),
                identity_dir: identity_dir.clone(),
                cards: std::sync::Mutex::new(cards),
                showing_sharing: Default::default(),
                wake: std::sync::OnceLock::new(),
                said: std::sync::Mutex::default(),
            }),
        };
        app.inner.devices.apps.lock().unwrap_or_else(|e| e.into_inner()).push(Arc::downgrade(&app.inner));
        app.set_hold_music(app.state().hold_music);
        if app.state().me.holds_key {
            app.devices_changed();
        }
        if let Some(m) = cfg.messaging {
            let tx = messaging::spawn(app.clone(), m, identity_dir.clone(), relay.clone()).map_err(Error::Messaging)?;
            let _ = app.inner.messaging.set(tx);
        }
        if let Some(w) = cfg.wake {
            let _ = app.inner.wake.set(wake::spawn(app.clone(), w, &identity_dir));
        }
        if let Some((hints, device)) = relay_hint {
            let (identity, mut stopped) = (app.state().me.identity, app.inner.stopped.subscribe());
            let (phone, schedule_dir) = (app.clone(), identity_dir.clone());
            tokio::spawn(async move {
                let phone = &phone.inner.phone;
                // §7.3, §7.4: what the hint's credential bundle says is the phone's, as it is now
                let (mut delegations, mut keys) = (phone.delegation(), phone.key_agreement());
                loop {
                    let now = dsip_transport::now_s();
                    let delegation = delegations.borrow_and_update().clone();
                    let key_agreement = keys.borrow_and_update().as_ref().map(|k| k.delegation.clone());
                    let endpoints = dsip_transport::hints::endpoints(Some(&relay), None);
                    // with the identity's key agreement delegation: senders seal to its key (§7.3, spec-gap 179)
                    // and the revocations this device made (§7.4 "Presented alongside")
                    let revoked = devices::revocations(&schedule_dir);
                    let hint = dsip_transport::hints::reachability_presenting(&identity, &device, &delegation, &endpoints, now, messaging::HINT_TTL_S,
                                                                               key_agreement.as_ref(), &[], &revoked);
                    for (node, r) in hints.publish(&hint).await {
                        tracing::info!("hint {now} → {node}: {r:?}");
                    }
                    // W§4.5: with no mailbox to leave them with, the hints of the days to come are left with the relay,
                    // for while this device sleeps: once a day, and at once when what they would say has changed
                    if phone.relay_keeps_schedules() {
                        let says = messaging::schedule_says(&identity, &device.did(), &delegation, key_agreement.as_ref(), &serde_json::json!(endpoints));
                        if messaging::schedule_due(&schedule_dir, &says, now) {
                            let until = [Some(&delegation), key_agreement.as_ref()].into_iter().flatten().filter_map(messaging::expires_at).min().unwrap_or(now);
                            // the credential bundle the hints name goes to the relay with them (DHT Hints Profile §2.1)
                            let credentials = dsip_transport::hints::credentials_presenting(&identity, &device, &delegation, key_agreement.as_ref(), &revoked);
                            let ahead = dsip_transport::hints::schedule(&identity, &device, &credentials, &endpoints, now, messaging::SCHEDULE_HINTS, until, &[]);
                            match phone.hint_schedule(&ahead, Some(&credentials)).await {
                                Ok(dsip_transport::wake::Answer::Accepted { .. }) => {
                                    tracing::info!("hint schedule: {} hints left with the relay", ahead.len());
                                    messaging::schedule_sent(&schedule_dir, &says, now);
                                }
                                Ok(other) => tracing::warn!("hint schedule: the relay refused it: {other:?}"),
                                Err(e) => tracing::warn!("hint schedule: {e}"),
                            }
                        }
                    }
                    let changed = tokio::select! {
                        _ = tokio::time::sleep(Duration::from_secs(messaging::HINT_REFRESH_S)) => false,
                        Ok(()) = delegations.changed() => true,
                        Ok(()) = keys.changed() => true,
                        _ = stopped.wait_for(|s| *s) => return,
                    };
                    if changed {
                        // a hint that replaces another is issued later: `seq` is its `issued_at`, in seconds
                        tokio::time::sleep(Duration::from_secs(1)).await;
                    }
                }
            });
        }
        // §7.3: the key agreement key, when the phone replaces it or takes another device's, kept where the keys are
        let (mut keys, mut stopped, dir) = (app.inner.phone.key_agreement(), app.inner.stopped.subscribe(), identity_dir.clone());
        tokio::spawn(async move {
            keys.mark_unchanged();
            loop {
                tokio::select! {
                    changed = keys.changed() => if changed.is_err() { return },
                    _ = stopped.wait_for(|s| *s) => return,
                }
                let now = keys.borrow_and_update().clone();
                if let Some(Err(e)) = now.map(|ka| keys::keep_key_agreement(&dir, ka)) {
                    tracing::warn!("keys: the new key agreement key stays in its file: {e}");
                }
            }
        });
        // the presence the user chose before the app was closed
        if let Some(state) = kept_presence(&app.inner.identity_dir) {
            app.publish(Change::MyPresence { state: Some(state) });
            app.say_presence();
        }
        // the followed identities' presence, as the phone shows it, into the state
        let (a, mut shown, mut stopped) = (app.clone(), app.inner.phone.presence(), app.inner.stopped.subscribe());
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    changed = shown.changed() => if changed.is_err() { return },
                    _ = stopped.wait_for(|s| *s) => return,
                }
                let now = shown.borrow_and_update().clone();
                a.show_presence(&now);
                a.show_sharing().await;
            }
        });
        // P§12.5: a grant the phone issued with new presence keys, deposited at the grantee's mailbox as the first was
        let a = app.clone();
        tokio::spawn(async move {
            while let Some(g) = a.inner.phone.issued_grant().await {
                // one issued as the app starts (keys that rotated while it was closed) comes before messaging is up:
                // it waits for it, since it is made once
                let mut waited = 0;
                while a.inner.messaging.get().is_none() && a.inner.messaging_wanted && waited < 120 {
                    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                    waited += 1;
                }
                match a.inner.messaging.get() {
                    Some(m) => {
                        let _ = m.send(messaging::Req::Deliver { to: g.to, grant: g.grant });
                    }
                    None => tracing::warn!("the grant with new presence keys for {} is not delivered: no mailbox to deposit it through", g.to),
                }
            }
        });
        // a block cut short, or made before the relay was reached, is carried out now
        let a = app.clone();
        tokio::spawn(async move { a.uphold_blocks().await });
        // §19.4: a grantor ended our share early (their grant revoked): the card that grant carried is shown no more
        let a = app.clone();
        tokio::spawn(async move {
            while let Some(ended) = a.inner.phone.share_ended().await {
                tracing::info!("{} ended what their grant shared: their card is no longer shown", ended.identity);
                a.drop_granted_card(&ended.identity);
            }
        });
        // follow again what was followed when the app last ran (the grants that admit us are the phone's, kept too)
        let a = app.clone();
        tokio::spawn(async move {
            for identity in a.saved_following() {
                if !a.blocks(&identity) {
                    a.follow(&identity).await;
                }
            }
        });
        let a = app.clone();
        tokio::spawn(async move {
            while let Some(inc) = a.inner.phone.incoming().await {
                // §19.4, §12.4 "Policy: auto-reject → send reject → ENDED", no alerting: the phone hands over every
                // invite, the one its engine refused as a stranger's too, already ended. That one is not a call
                // here: not shown, not rung for, not kept in the history, or a stranger would fill it at will.
                // Impl: told apart as the engine tells it, by the live grants this identity issued (the app issues
                // none without `dsip.invite`, and gives its phone no other allow list).
                if first_contact && !a.inner.phone.granted().await.unwrap_or_default().contains(&inc.from) {
                    tracing::info!("a call from {} is refused: no grant of ours admits it (policy.first-contact-required)", inc.from);
                    // a push may have had the system ring for it already
                    a.publish(Change::CallRefused { session: inc.call.session().to_string() });
                    continue;
                }
                if a.blocks(&inc.from) {
                    // only where anyone may call, or a grant of another device's: ours were withdrawn. Not a call here
                    // either. Impl: core §15 lets a client say `user.declined` for `user.blocked`, and this one does
                    tracing::info!("a call from {}, who is blocked, is declined", inc.from);
                    a.publish(Change::CallRefused { session: inc.call.session().to_string() });
                    inc.decline();
                    continue;
                }
                tracing::info!("incoming call from {}", inc.from);
                let (video, from, name) = (inc.video(), inc.from.clone(), inc.display_name.clone());
                let id = a.track(Held::Ringing(inc), Direction::Incoming, from, name);
                if video {
                    a.update(id, |v| v.video_offered = true);
                }
            }
        });
        Ok(app)
    }

    /// The state now.
    pub fn state(&self) -> State {
        self.inner.state.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Every change from now on. A subscriber that falls more than 256 changes behind is told it lagged
    /// ([`broadcast::error::RecvError::Lagged`]) and should read the [`State`] again.
    pub fn subscribe(&self) -> broadcast::Receiver<Change> {
        self.inner.changes.subscribe()
    }

    /// Hold the key records of identities (§7.2, unpadded base64url) that reached this device some other way than their
    /// hints or an introduction: what is sent to them can be sealed from then on (§10.4). A record counts only for the
    /// DID it hashes to, whoever gave it.
    pub fn hold_key_records(&self, records: Vec<String>) {
        self.inner.phone.hold_key_records(records);
    }

    /// Hold an identity's key agreement delegation (its envelope as JSON) that reached this device some other way than
    /// its hint: what is sealed to the identity then opens on each of its devices, not only on the one with its
    /// identity key (§7.3, §10.4 rule 3). It is held when it verifies as the identity's own, its key record held first.
    pub fn hold_key_agreement(&self, credential: serde_json::Value) {
        self.inner.phone.hold_key_agreement(credential);
    }

    /// With the tone host ([`HostKind::Tone`]): how many frames reached the speaker, and their peak level (0–1).
    pub fn tone_heard(&self) -> Option<(u64, f32)> {
        self.inner.audio.as_ref().and_then(|a| a.tone_heard())
    }

    /// The tiles calls' pictures are drawn on, for the app's textures (Android and Windows).
    #[cfg(any(target_os = "android", windows))]
    pub fn video_tiles(&self) -> Option<anvil_video::Tiles> {
        self.inner.video.as_ref().and_then(|v| v.tiles())
    }

    /// The video frames the call holding the video has sent and received, where the app has video.
    pub fn video_frames(&self) -> Option<(u64, u64)> {
        self.inner.video.as_ref().map(|v| v.frames())
    }

    /// Carry out `cmd`.
    pub async fn command(&self, cmd: Command) -> Response {
        if let Some(refused) = self.refuses(&cmd) {
            return refused;
        }
        match cmd {
            Command::Block { identity, name } => self.block(identity, name).await,
            Command::Unblock { identity } => self.unblock(&identity),
            Command::State => Response::State { state: Box::new(self.state()) },
            Command::Call { .. } | Command::CallInClear { .. } if !self.inner.devices.active_calls().is_empty() => {
                Response::error("a call is up: hold or end it first")
            }
            Command::Call { to, video } => {
                let video = video && self.inner.video.is_some();
                let placed = if video { self.inner.phone.video_call(&to).await } else { self.inner.phone.call(&to).await };
                self.placed(placed, to, video)
            }
            Command::CallInClear { to, video } => {
                let video = video && self.inner.video.is_some();
                let placed = self.inner.phone.call_in_clear(&to, video).await;
                self.placed(placed, to, video)
            }
            Command::Camera { call, on } => self.camera(call, on),
            Command::AddVideo { call } => self.add_video(call),
            Command::Answer { call } => self.answer(call, false),
            Command::AnswerVideo { call } => {
                let video = self.inner.video.is_some();
                self.answer(call, video)
            }
            Command::Decline { call } => self.act(call, Pick::Ringing, Action::Decline),
            Command::Hangup { call } => self.act(call, Pick::Latest, Action::HangUp),
            Command::Hold { call } => self.hold(call),
            Command::Resume { call } => self.resume(call),
            Command::HoldMusic { on, path } => self.hold_music(on, path).await,
            Command::HoldAndAnswer { call, video } => self.hold_and_answer(call, video && self.inner.video.is_some()),
            Command::Mute { call } => self.mute(call, true),
            Command::Unmute { call } => self.mute(call, false),
            Command::Introduce { to, purpose, name } => {
                let name = name.as_deref().map(str::trim).filter(|n| !n.is_empty()).map(String::from);
                if let Some(e) = name.as_deref().and_then(name_error) {
                    return Response::error(e);
                }
                let r = self.ask(|reply| messaging::Req::Introduce { to: to.clone(), purpose: purpose.clone(), reply }).await;
                if r == Response::Ok {
                    self.record_introduced(to, name, purpose);
                }
                r
            }
            Command::Admit { code } => {
                let code = code.trim().to_string();
                if code.is_empty() {
                    return Response::error("no admission code");
                }
                self.ask(|reply| messaging::Req::Admit { code, reply }).await
            }
            Command::ForgetIntroduction { to } => {
                let mut introduced = self.state().messaging.introduced;
                let before = introduced.len();
                introduced.retain(|i| i.to != to);
                if introduced.len() == before {
                    return Response::error(format!("no introduction to {to}"));
                }
                self.set_introduced(introduced);
                Response::Ok
            }
            Command::AcceptRequest { id } => {
                let from = self.state().messaging.requests.into_iter().find(|r| r.id == id);
                let r = self.ask(|reply| messaging::Req::AcceptRequest { id, reply }).await;
                if let (Response::Ok, Some(req)) = (&r, from) {
                    self.add_contact(&req.from, req.name.as_deref());
                }
                self.show_sharing().await;
                r
            }
            Command::DeleteMessage { conversation, id } => {
                self.ask(|reply| messaging::Req::Forget { conversation, id: Some(id), reply }).await
            }
            Command::DeleteConversation { conversation } => {
                self.ask(|reply| messaging::Req::Forget { conversation, id: None, reply }).await
            }
            Command::ForgetCall { session } => {
                let mut history = self.state().history;
                let before = history.len();
                history.retain(|c| c.session != session);
                if history.len() == before {
                    return Response::error(format!("no call {session} in the history"));
                }
                self.set_history(history);
                Response::Ok
            }
            Command::ClearHistory => {
                self.set_history(vec![]);
                Response::Ok
            }
            Command::DeclineRequest { id } => self.ask(|reply| messaging::Req::DeclineRequest { id, reply }).await,
            Command::Message { to, text } => self.ask(|reply| messaging::Req::Message { to, text, reply }).await,
            Command::ShareContact { to, identity, name } => {
                // the name it goes by here, when none is given: what the user sees it as is what they mean to pass on
                let name = name.or_else(|| self.state().names.get(&identity).cloned());
                self.ask(|reply| messaging::Req::ShareContact { to, identity, name, reply }).await
            }
            Command::SendFile { to, path, name } => self.ask(|reply| messaging::Req::SendFile { to, path, name, reply }).await,
            Command::Record { max_s } => self.record(max_s).await,
            Command::StopRecording => {
                let Some(a) = &self.inner.audio else { return Response::error("no sound (audio none)") };
                let taken = a.stop_recording().await;
                self.set_voice(|v| v.recording = None);
                match taken {
                    Some((path, duration_ms)) => Response::Recorded { path: path.to_string_lossy().into_owned(), duration_ms },
                    None => Response::error("not recording"),
                }
            }
            Command::CancelRecording => {
                if let Some((path, _)) = match &self.inner.audio {
                    Some(a) => a.stop_recording().await,
                    None => None,
                } {
                    let _ = std::fs::remove_file(path);
                }
                self.set_voice(|v| v.recording = None);
                Response::Ok
            }
            Command::SendAudio { to, path, purpose, session } => {
                // M§8.2's token; `voice` is what earlier versions said
                let purpose = match purpose.as_deref() {
                    None | Some("voice") => "voice-message".to_string(),
                    Some(p) => p.to_string(),
                };
                self.ask(|reply| messaging::Req::SendAudio { to, path, purpose, session, reply }).await
            }
            Command::Play { path } => {
                let Some(a) = &self.inner.audio else { return Response::error("no sound (audio none)") };
                let app = self.clone();
                let played = path.clone();
                let ended = move || app.set_voice(|v| if v.playing.as_deref() == Some(played.as_str()) { v.playing = None });
                match a.play(std::path::Path::new(&path), ended) {
                    Ok(()) => {
                        self.set_voice(|v| v.playing = Some(path));
                        Response::Ok
                    }
                    Err(e) => Response::error(e),
                }
            }
            Command::StopPlaying => {
                if let Some(a) = &self.inner.audio {
                    a.stop_playing();
                }
                self.set_voice(|v| v.playing = None);
                Response::Ok
            }
            Command::VoicemailOffer { to, reason } => self.ask(|reply| messaging::Req::VoicemailOffer { to, reason, reply }).await,
            Command::FetchFile { conversation, id } => self.ask(|reply| messaging::Req::FetchFile { conversation, id, reply }).await,
            Command::Thread { conversation } => self.ask(|reply| messaging::Req::Thread { conversation, reply }).await,
            Command::Read { conversation, through } => self.ask(|reply| messaging::Req::Read { conversation, through, reply }).await,
            Command::DeviceAdded => {
                self.devices_changed();
                if let Some(m) = self.inner.messaging.get() {
                    let _ = m.send(messaging::Req::Devices { revocation: None });
                }
                Response::Ok
            }
            Command::RemoveDevice { device, reason } => {
                if !devices::is_known(&self.inner.identity_dir, &device) {
                    return Response::error("not one of this identity's other devices");
                }
                let revocation = match self.inner.phone.revoke_device(&device, &reason).await {
                    Ok(r) => r,
                    Err(e) => return Response::error(e.to_string()),
                };
                if let Err(e) = devices::removed(&self.inner.identity_dir, &device, &revocation) {
                    return Response::error(e.to_string());
                }
                self.devices_changed();
                if let Some(m) = self.inner.messaging.get() {
                    let _ = m.send(messaging::Req::Devices { revocation: Some(Box::new(revocation)) });
                }
                Response::Ok
            }
            Command::CreateGroup { members } => self.ask(|reply| messaging::Req::CreateGroup { members, reply }).await,
            Command::AddMember { conversation, identity } => {
                self.ask(|reply| messaging::Req::AddMember { conversation, identity, reply }).await
            }
            Command::RemoveMember { conversation, identity } => {
                self.ask(|reply| messaging::Req::RemoveMember { conversation, identity, reply }).await
            }
            Command::Leave { conversation } => self.ask(|reply| messaging::Req::Leave { conversation, reply }).await,
            Command::SetPresence { state } => {
                if let Some(s) = state.as_deref().filter(|s| !PRESENCE_STATES.contains(s)) {
                    return Response::error(format!("{s}: one of {}", PRESENCE_STATES.join(", ")));
                }
                keep_presence(&self.inner.identity_dir, state.as_deref());
                self.publish(Change::MyPresence { state });
                self.say_presence();
                Response::Ok
            }
            Command::InUse { on } => {
                self.inner.said.lock().unwrap_or_else(|e| e.into_inner()).in_use = on;
                self.say_presence();
                Response::Ok
            }
            Command::WatchPresence { identity } => {
                self.follow(&identity).await;
                Response::Ok
            }
            Command::SetName { identity, name } => {
                let name = name.as_deref().map(str::trim).filter(|n| !n.is_empty());
                if let Some(e) = name.and_then(name_error) {
                    return Response::error(e);
                }
                if identity.trim().is_empty() {
                    return Response::error("no identity");
                }
                let mut names = self.state().names;
                match name {
                    Some(n) => names.insert(identity, n.to_string()),
                    None => names.remove(&identity),
                };
                self.publish(Change::Names { names });
                self.save_names();
                Response::Ok
            }
            Command::SetPicture { path } => match self.set_picture(path.as_deref()) {
                Ok(()) => Response::Ok,
                Err(e) => Response::error(e),
            },
            Command::ShareProfile { introductions, grants } => {
                self.share_profile(introductions, grants);
                Response::Ok
            }
            Command::UnwatchPresence { identity } => {
                self.inner.phone.unwatch(&identity);
                self.publish(Change::Unfollowed { identity });
                self.save_following();
                Response::Ok
            }
            Command::RevokeGrants { identity } => {
                let r = self.inner.phone.revoke_grants_to(&identity).await;
                // What was shared with them is withdrawn, and so is the standing yes an introduction of ours to
                // them stood for: a request of theirs is the user's to accept from now on, not the app's.
                self.forget_introduced(&identity);
                // and one still waiting for their mailbox is not deposited any more
                if let Some(m) = self.inner.messaging.get() {
                    let _ = m.send(messaging::Req::Withdraw { identity });
                }
                self.show_sharing().await;
                match r {
                    Ok(count) => Response::Revoked { count },
                    Err(e) => Response::error(e.to_string()),
                }
            }
            Command::ShareAgain { identity } => {
                let r = self.ask(|reply| messaging::Req::ShareAgain { identity, reply }).await;
                self.show_sharing().await;
                r
            }
            Command::ChooseAudio { input, output } => {
                let Some(a) = &self.inner.audio else { return Response::error("calls have no sound (audio none)") };
                let r = a.choose(input.as_deref(), output.as_deref());
                self.publish(Change::Audio { audio: a.view() });
                match r {
                    Ok(()) => Response::Ok,
                    Err(e) => Response::error(e),
                }
            }
            Command::Reconnect => {
                self.inner.phone.reconnect_now();
                if let Some(m) = self.inner.messaging.get() {
                    let _ = m.send(messaging::Req::Reconnect);
                }
                Response::Ok
            }
            Command::Ring { on } => {
                self.inner.ring.store(on, Ordering::Relaxed);
                // a call ringing now goes quiet with it; turned on, the next call rings
                if !on {
                    self.stop_rings();
                }
                Response::Ok
            }
            Command::Quiet { on } => {
                self.inner.quiet.store(on, Ordering::Relaxed);
                if on {
                    self.stop_rings();
                }
                Response::Ok
            }
            Command::AudioDevices => {
                let Some(a) = &self.inner.audio else { return Response::error("calls have no sound (audio none)") };
                self.publish(Change::Audio { audio: a.view() });
                Response::Ok
            }
            Command::Push { provider, app, token, environment, message_app, message_token } => {
                let Some(w) = self.inner.wake.get() else { return Response::error("no push gateway: set one in the settings") };
                let given = |app: Option<String>, token: Option<String>| match (token, &provider, app) {
                    (None, ..) => Ok(None),
                    (Some(token), Some(provider), Some(app)) => {
                        Ok(Some(wake::Token { provider: provider.clone(), app, token, environment: environment.clone() }))
                    }
                    _ => Err(Response::error("a token needs its provider and app")),
                };
                let (calls, messages) = match (given(app, token), given(message_app, message_token)) {
                    (Ok(calls), Ok(messages)) => (calls, messages),
                    (Err(e), _) | (_, Err(e)) => return e,
                };
                let _ = w.send(wake::Kick::Tokens(calls, messages));
                Response::Ok
            }
            Command::OpenWake { data } => match wake::open(&self.inner.identity_dir, &data) {
                Ok(r) => r,
                Err(e) => Response::error(e),
            },
            Command::Subscribe => Response::error("subscribe is for the control socket"),
            Command::Quit => {
                self.stop().await;
                Response::Ok
            }
        }
    }

    /// Ask the messaging thread to register this device with its mailbox to be woken ([`wake::MailboxAsk`]), or with
    /// `None` to end that registration: the registration's view, and what to keep of it.
    pub(crate) async fn mailbox_wake(&self, ask: Option<wake::MailboxAsk>) -> (Registration, Option<wake::Registered>) {
        let Some(m) = self.inner.messaging.get() else { return (Registration::status("not-offered"), None) };
        let (reply, answer) = tokio::sync::oneshot::channel();
        if m.send(messaging::Req::Wake { ask, reply }).is_err() {
            return (Registration::failed("messaging has stopped"), None);
        }
        answer.await.unwrap_or_else(|_| (Registration::failed("messaging has stopped"), None))
    }

    /// Unbind and stop: calls still up end. Resolves [`App::stopped`].
    pub async fn stop(&self) {
        if let Some(m) = self.inner.messaging.get() {
            let _ = m.send(messaging::Req::Stop);
        }
        let _ = self.inner.phone.close().await;
        let _ = self.inner.changes.send(Change::Stopped);
        self.inner.stopped.send_replace(true);
    }

    /// Wait until the app is stopped ([`Command::Quit`], [`App::stop`]).
    pub async fn stopped(&self) {
        let mut rx = self.inner.stopped.subscribe();
        let _ = rx.wait_for(|s| *s).await;
    }

    /// Follow `identity`'s presence (again: a renewed grant may admit us now).
    pub(crate) async fn follow(&self, identity: &str) {
        self.inner.phone.watch(identity).await;
        let known = self.inner.state.lock().unwrap_or_else(|e| e.into_inner()).presence.following.iter().any(|p| p.identity == identity);
        if !known {
            self.publish(Change::Presence { presence: PresenceView { identity: identity.into(), state: None, token: None, source: None, unreadable: 0 } });
            self.save_following();
        }
    }

    /// The identities followed when the app last ran.
    fn saved_following(&self) -> Vec<String> {
        let path = self.inner.following_file.lock().unwrap_or_else(|e| e.into_inner());
        std::fs::read(&*path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    /// Keep the identities followed now, for the next start.
    fn save_following(&self) {
        let path = self.inner.following_file.lock().unwrap_or_else(|e| e.into_inner());
        let ids: Vec<String> = self.state().presence.following.into_iter().map(|p| p.identity).collect();
        let tmp = path.with_extension("json.tmp");
        let r = serde_json::to_vec(&ids).map_err(std::io::Error::other)
            .and_then(|b| std::fs::write(&tmp, b))
            .and_then(|()| std::fs::rename(&tmp, &*path));
        if let Err(e) = r {
            tracing::warn!("saving {}: {e}", path.display());
        }
    }

    /// Keep the names given identities, for the next start.
    fn save_names(&self) {
        let path = self.inner.names_file.lock().unwrap_or_else(|e| e.into_inner());
        save_json(&path, &self.state().names);
    }

    /// Whether `did` is one of the user's contacts: they have a name here.
    pub(crate) fn knows(&self, did: &str) -> bool {
        self.inner.state.lock().unwrap_or_else(|e| e.into_inner()).names.contains_key(did)
    }

    /// Make `did` a contact, named `offered` (else its DID, shortened), unless it has a name already; the shortened DID
    /// a contact was given for want of a name gives way to one offered later.
    pub(crate) fn add_contact(&self, did: &str, offered: Option<&str>) {
        let mut names = self.state().names;
        let offered = offered.map(str::trim).filter(|n| name_error(n).is_none() && !n.is_empty());
        let placeholder = names.get(did).is_some_and(|n| *n == short_did(did));
        if (names.contains_key(did) && !(placeholder && offered.is_some())) || did.trim().is_empty() {
            return;
        }
        names.insert(did.to_string(), offered.map_or_else(|| short_did(did), String::from));
        self.publish(Change::Names { names });
        self.save_names();
    }

    /// `by` accepted our introduction: it is marked accepted, and `by` becomes a contact under the name given when
    /// introducing it.
    pub(crate) fn introduction_accepted(&self, by: &str) {
        let mut introduced = self.state().messaging.introduced;
        let name = introduced.iter().find(|i| i.to == by).and_then(|i| i.name.clone());
        let mut changed = false;
        for i in introduced.iter_mut().filter(|i| i.to == by && !i.accepted) {
            i.accepted = true;
            changed = true;
        }
        if changed {
            self.set_introduced(introduced);
        }
        self.add_contact(by, name.as_deref());
    }

    /// Add an introduction sent to `to` to the list, in place of one sent before.
    pub(crate) fn record_introduced(&self, to: String, name: Option<String>, purpose: String) {
        let mut introduced = self.state().messaging.introduced;
        introduced.retain(|i| i.to != to);
        introduced.push(Introduced { to, name, purpose, sent_at: dsip_transport::now_s(), accepted: false });
        self.set_introduced(introduced);
    }

    /// Forget the introduction sent to `to`, if one is listed.
    fn forget_introduced(&self, to: &str) {
        let mut introduced = self.state().messaging.introduced;
        let before = introduced.len();
        introduced.retain(|i| i.to != to);
        if introduced.len() != before {
            self.set_introduced(introduced);
        }
    }

    fn set_introduced(&self, introduced: Vec<Introduced>) {
        save_json(&self.inner.identity_dir.join(INTRODUCED_FILE), &introduced);
        self.publish(Change::Introduced { introduced });
    }

    /// This identity's calls ringing here go quiet: another's may ring on.
    fn stop_rings(&self) {
        if let Some(a) = &self.inner.audio {
            for id in self.state().calls.keys() {
                a.stop_ring(*id);
            }
        }
    }

    fn set_history(&self, history: Vec<CallRecord>) {
        save_json(&self.inner.identity_dir.join(HISTORY_FILE), &history);
        self.publish(Change::History { history });
    }

    /// Whether the direct conversation `group` was deleted and is not listed.
    pub(crate) fn hidden(&self, group: &str) -> bool {
        self.inner.hidden.lock().unwrap_or_else(|e| e.into_inner()).contains(group)
    }

    /// List the conversation `group` again (`false`), or no longer (`true`); whether that changed anything.
    pub(crate) fn hide(&self, group: &str, hide: bool) -> bool {
        let mut hidden = self.inner.hidden.lock().unwrap_or_else(|e| e.into_inner());
        let changed = if hide { hidden.insert(group.to_string()) } else { hidden.remove(group) };
        if changed {
            save_json(&self.inner.identity_dir.join(HIDDEN_FILE), &*hidden);
        }
        changed
    }
    /// Say this device's presence as it is now, if that has changed: the state the user chose; else `busy` on a call; else
    /// automatic, which is
    ///
    /// - on a device nobody wakes, no record (its relay says available while it is bound), or `available` once another
    ///   state has been said: a record outlives what it said by up to its lifetime, and publishing nothing left it standing;
    /// - on one that is woken for calls, `available` while the app is in use, since its relay no longer takes its binding for that.
    ///   Out of use nothing more is said, or `reachable` where another state was said until just now, such as a call
    ///   going on: the `available` that followed it may not have been sent ([`SAID_WAITS`]).
    ///
    /// Such a device also leaves what is shown of it while it sleeps: `reachable`, or the state the user chose.
    ///
    /// Spec: P§3, P§5, P§8; P§13.3 (2.0, spec-gap 275). Impl: out of use, `available` is left to lapse and not taken back at once, so that
    /// a look at another app is not told to everyone.
    pub(crate) fn say_presence(&self) {
        let (mine, on_call) = {
            let st = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
            (st.presence.mine.clone(), st.calls.values().any(|c| matches!(c.state, CallState::Answered { .. })))
        };
        let mut said = self.inner.said.lock().unwrap_or_else(|e| e.into_inner());
        let now = match &mine {
            Some(state) => Some(state.as_str()),
            None if on_call => Some("busy"),
            None if said.woken && said.in_use => Some("available"),
            None if said.woken => {
                let recent = said.other.is_some_and(|at| at.elapsed() < SAID_WAITS);
                said.state.as_deref().filter(|s| *s != "available" || recent).map(|_| "reachable")
            }
            None => said.state.as_ref().map(|_| "available"),
        };
        if said.state.as_deref() != now {
            self.inner.phone.set_presence(now);
            // the one given up, too: it was said until now
            if [said.state.as_deref(), now].into_iter().flatten().any(|s| !matches!(s, "available" | "reachable")) {
                said.other = Some(std::time::Instant::now());
            }
            said.state = now.map(String::from);
        }
        let asleep = said.woken.then(|| mine.as_deref().filter(|s| *s != "available").unwrap_or("reachable"));
        if said.asleep.as_deref() != asleep {
            self.inner.phone.set_resting(asleep);
            said.asleep = asleep.map(String::from);
        }
    }

    /// Whether our relay wakes this device for calls, and so keeps what is shown of it while it sleeps; `again`: it was
    /// registered anew, and what was left before is left again. Spec: P§13.2.
    pub(crate) fn woken_for_calls(&self, woken: bool, again: bool) {
        {
            let mut said = self.inner.said.lock().unwrap_or_else(|e| e.into_inner());
            said.woken = woken && self.inner.phone.relay_keeps_resting();
            if again {
                said.asleep = None;
            }
        }
        self.say_presence();
    }

    /// Start recording to a new file in [`RECORDINGS_DIR`]; a recording not taken before is dropped.
    async fn record(&self, max_s: Option<u32>) -> Response {
        let Some(a) = &self.inner.audio else { return Response::error("no sound (audio none)") };
        let dir = self.inner.identity_dir.join(RECORDINGS_DIR);
        if let Err(e) = std::fs::create_dir_all(&dir) {
            return Response::error(format!("{}: {e}", dir.display()));
        }
        if let Some((old, _)) = a.stop_recording().await {
            let _ = std::fs::remove_file(old);
        }
        let now = dsip_transport::now_s();
        let path = dir.join(format!("{now}-{}.ogg", self.inner.devices.ids.fetch_add(1, Ordering::Relaxed)));
        let max_ms = max_s.map(|s| u64::from(s) * 1000);
        let app = self.clone();
        // stopped by itself (its limit, a call): shown as waiting to be sent or dropped
        let ended = move |ms| {
            app.set_voice(|v| {
                if let Some(r) = v.recording.as_mut().filter(|r| r.running) {
                    r.running = false;
                    r.duration_ms = Some(ms);
                }
            })
        };
        match a.record(&path, max_ms, ended) {
            Ok(()) => {
                self.set_voice(|v| v.recording = Some(RecordingView { running: true, started_at: now, max_ms, duration_ms: None }));
                Response::Ok
            }
            Err(e) => Response::error(e),
        }
    }

    /// Change the recording and playing, and say so.
    fn set_voice(&self, f: impl FnOnce(&mut Voice)) {
        let mut voice = self.state().voice;
        let before = voice.clone();
        f(&mut voice);
        if voice != before {
            self.publish(Change::Voice { voice });
        }
    }

    /// Publish who holds a live grant of ours, and who can be given one again, when it is not what the state says.
    async fn show_sharing(&self) {
        // one at a time: a look begun before a grant was withdrawn is not shown after one begun later
        let _one = self.inner.showing_sharing.lock().await;
        let Ok(identities) = self.inner.phone.granted().await else { return };
        let Ok(again) = self.inner.phone.revoked().await else { return };
        let shown = self.inner.state.lock().unwrap_or_else(|e| e.into_inner()).presence.clone();
        if shown.sharing != identities || shown.again != again {
            self.publish(Change::Sharing { identities, again });
        }
    }

    /// Publish each followed identity whose presence differs from what the phone shows now.
    fn show_presence(&self, shown: &std::collections::BTreeMap<String, dsip_phone::Presence>) {
        let following: Vec<PresenceView> = self.inner.state.lock().unwrap_or_else(|e| e.into_inner()).presence.following.clone();
        for old in following {
            let p = shown.get(&old.identity);
            let view = PresenceView {
                identity: old.identity.clone(),
                state: p.map(|p| p.state.clone()),
                token: p.filter(|p| p.token != p.state).map(|p| p.token.clone()),
                source: p.map(|p| p.source.clone()),
                unreadable: p.map_or(0, |p| p.unreadable),
            };
            if view != old {
                self.publish(Change::Presence { presence: view });
            }
        }
    }

    /// Hand a request to the messaging thread and wait for its answer.
    async fn ask(&self, req: impl FnOnce(tokio::sync::oneshot::Sender<Response>) -> messaging::Req) -> Response {
        let Some(m) = self.inner.messaging.get() else { return Response::error("messaging is off: run with a mailbox") };
        let (reply, answer) = tokio::sync::oneshot::channel();
        if m.send(req(reply)).is_err() {
            return Response::error("messaging has stopped");
        }
        answer.await.unwrap_or_else(|_| Response::error("messaging has stopped"))
    }

    /// The identity's other devices as they are now, into the state.
    pub(crate) fn devices_changed(&self) {
        self.publish(Change::Devices { devices: devices::views(&self.inner.identity_dir) });
    }

    /// Change the messaging state with `f` and publish it.
    pub(crate) fn set_messaging(&self, f: impl FnOnce(&mut Messaging)) {
        let (mailbox, connected, admission, device_expires, device_removed) = {
            let mut s = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
            f(&mut s.messaging);
            (s.messaging.mailbox.clone(), s.messaging.connected, s.messaging.admission.clone(), s.messaging.device_expires, s.messaging.device_removed)
        };
        let _ = self.inner.changes.send(Change::Messaging { mailbox, connected, admission, device_expires, device_removed });
    }

    /// Answer the call ringing here, and end any other this side is on, whichever of its identities is on it.
    ///
    /// Impl: one call at a time. The calls share the microphone's one stream, and the first to have it keeps it: with
    /// two up, the first caller would go on hearing what is said to the second, who would hear nothing. The app has no
    /// hold, so the call left is ended.
    fn answer(&self, call: Option<u64>, video: bool) -> Response {
        let Some(id) = call.or_else(|| self.pick(Pick::Ringing)) else { return Response::error("no call is ringing here") };
        if !self.inner.calls.lock().unwrap_or_else(|e| e.into_inner()).contains_key(&id) {
            return Response::error(format!("no call {id}"));
        }
        for (app, other) in self.inner.devices.active_calls().into_iter().filter(|(_, o)| *o != id) {
            tracing::info!("call {other} ends: call {id} is answered");
            app.act(Some(other), Pick::Latest, Action::HangUp);
        }
        self.act(Some(id), Pick::Ringing, Action::Accept { video })
    }

    /// Hold call `call` (the one with the devices, without). Its view says so at once, so that the next command finds the
    /// devices free; the call's task tells the other side.
    fn hold(&self, call: Option<u64>) -> Response {
        let Some(id) = call.or_else(|| self.pick(Pick::Latest)) else { return Response::error("no call is up") };
        match self.state().calls.get(&id) {
            None => return Response::error(format!("no call {id}")),
            Some(c) if !matches!(c.state, CallState::Answered { .. }) => return Response::error(format!("call {id} is not answered: it cannot be held")),
            Some(c) if c.held => return Response::Call { call: id },
            Some(_) => {}
        }
        let r = self.act(Some(id), Pick::Latest, Action::Hold);
        if matches!(r, Response::Call { .. }) {
            self.update(id, |v| v.held = true);
        }
        r
    }

    /// Choose the hold music, and keep the choice.
    async fn hold_music(&self, on: bool, path: Option<String>) -> Response {
        let dir = self.inner.identity_dir.clone();
        let music = match path {
            _ if !on => HoldMusic::None,
            None => HoldMusic::Own,
            Some(p) => {
                let into = dir.clone();
                match tokio::task::spawn_blocking(move || holdmusic::choose(&into, std::path::Path::new(&p))).await {
                    Ok(Ok(music)) => music,
                    Ok(Err(e)) => return Response::error(e),
                    Err(_) => return Response::error("this file cannot be read"),
                }
            }
        };
        save_json(&dir.join(holdmusic::CHOICE_FILE), &music);
        self.publish(Change::HoldMusic { music: music.clone() });
        self.set_hold_music(music);
        Response::Ok
    }

    /// Have the calls held from now on play `music`, once its file is there.
    fn set_hold_music(&self, music: HoldMusic) {
        let (app, dir) = (self.clone(), self.inner.identity_dir.clone());
        tokio::spawn(async move {
            let chosen = music.clone();
            let file = tokio::task::spawn_blocking(move || holdmusic::file(&dir, &music)).await.unwrap_or_else(|e| Err(e.to_string()));
            // chosen again while the file was made: that choice sets its own
            if app.state().hold_music != chosen {
                return;
            }
            app.inner.phone.set_hold_audio(match file {
                Ok(file) => file.map_or(dsip_media::Source::None, dsip_media::Source::File),
                Err(e) => {
                    tracing::warn!("no hold music: {e}");
                    dsip_media::Source::None
                }
            });
        });
    }

    /// Hold every other call the user is on, whichever account's, for call `id` to have the devices.
    fn hold_others(&self, id: u64) -> Result<(), Response> {
        let others: Vec<_> = self.inner.devices.active_calls().into_iter().filter(|(_, o)| *o != id).collect();
        // none is held unless all can be
        if let Some((_, o)) = others.iter().find(|(a, o)| !a.state().calls.get(o).is_some_and(|c| matches!(c.state, CallState::Answered { .. }))) {
            return Err(Response::error(format!("call {o} is not answered: it cannot be held")));
        }
        for (app, other) in others {
            app.hold(Some(other));
        }
        Ok(())
    }

    /// Go on with held call `call` (the latest held, without), holding the others.
    fn resume(&self, call: Option<u64>) -> Response {
        let latest = || self.state().calls.values().rfind(|c| c.held && !c.state.ended()).map(|c| c.id);
        let Some(id) = call.or_else(latest) else { return Response::error("no call is held") };
        match self.state().calls.get(&id) {
            None => return Response::error(format!("no call {id}")),
            Some(c) if !c.held => return Response::error(format!("call {id} is not held")),
            Some(_) => {}
        }
        match self.hold_others(id) {
            Ok(()) => self.act(Some(id), Pick::Latest, Action::Resume),
            Err(e) => e,
        }
    }

    /// Answer `call` (the one ringing longest, without), holding the others.
    fn hold_and_answer(&self, call: Option<u64>, video: bool) -> Response {
        let Some(id) = call.or_else(|| self.pick(Pick::Ringing)) else { return Response::error("no call is ringing here") };
        match self.state().calls.get(&id) {
            None => return Response::error(format!("no call {id}")),
            Some(c) if c.direction != Direction::Incoming || c.state != CallState::Ringing => return Response::error(format!("call {id} is not ringing here")),
            Some(_) => {}
        }
        match self.hold_others(id) {
            Ok(()) => self.act(Some(id), Pick::Ringing, Action::Accept { video }),
            Err(e) => e,
        }
    }

    /// The calls this side is on and does not hold.
    fn active_calls(&self) -> Vec<u64> {
        let state = self.state();
        self.on_calls().into_iter().filter(|id| state.calls.get(id).is_some_and(|c| !c.held)).collect()
    }

    /// The calls this side is on: placed here or answered here, and not over.
    fn on_calls(&self) -> Vec<u64> {
        let state = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
        let on = |c: &&CallView| !c.state.ended() && !(c.direction == Direction::Incoming && c.state == CallState::Ringing);
        state.calls.values().filter(on).map(|c| c.id).collect()
    }

    fn act(&self, call: Option<u64>, pick: Pick, action: Action) -> Response {
        let Some(id) = call.or_else(|| self.pick(pick)) else {
            return Response::error(match pick {
                Pick::Ringing => "no call is ringing here",
                Pick::Latest => "no call is up",
            });
        };
        let calls = self.inner.calls.lock().unwrap_or_else(|e| e.into_inner());
        match calls.get(&id) {
            Some(c) if c.actions.send(action).is_ok() => Response::Call { call: id },
            _ => Response::error(format!("no call {id}")),
        }
    }

    fn mute(&self, call: Option<u64>, muted: bool) -> Response {
        let Some(id) = call.or_else(|| self.pick(Pick::Latest)) else { return Response::error("no call is up") };
        let Some(flag) = self.inner.calls.lock().unwrap_or_else(|e| e.into_inner()).get(&id).map(|c| c.muted.clone()) else {
            return Response::error(format!("no call {id}"));
        };
        flag.store(muted, Ordering::Relaxed);
        self.update(id, |v| v.muted = muted);
        Response::Call { call: id }
    }

    /// The call a command without an id is for: the incoming call ringing longest, or the latest call not ended, one
    /// held here only when there is no other.
    fn pick(&self, pick: Pick) -> Option<u64> {
        let state = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
        let mut live = state.calls.values().filter(|c| !c.state.ended());
        match pick {
            Pick::Ringing => live.find(|c| c.direction == Direction::Incoming && c.state == CallState::Ringing).map(|c| c.id),
            Pick::Latest => live.max_by_key(|c| (!c.held, c.id)).map(|c| c.id),
        }
    }

    /// What placing a call to `to` came to.
    fn placed(&self, placed: dsip_phone::Result<dsip_phone::Call>, to: String, video: bool) -> Response {
        match placed {
            Ok(call) => {
                let id = self.track(Held::Call(call), Direction::Outgoing, to, None);
                if video {
                    self.inner.placed_video.lock().unwrap_or_else(|e| e.into_inner()).insert(id);
                }
                Response::Call { call: id }
            }
            Err(dsip_phone::Error::KeyNotFound(to)) => Response::KeyNotFound { to },
            Err(e) => Response::error(e.to_string()),
        }
    }

    /// Follow `call`: add it to the state, then publish its every change until it ends. Returns its id.
    fn track(&self, mut call: Held, direction: Direction, peer: String, peer_name: Option<String>) -> u64 {
        let id = self.inner.devices.ids.fetch_add(1, Ordering::Relaxed);
        let (actions, mut rx) = mpsc::unbounded_channel();
        let muted = Arc::new(AtomicBool::new(false));
        self.inner.calls.lock().unwrap_or_else(|e| e.into_inner()).insert(id, CallCtl { actions, muted: muted.clone() });
        let view = CallView {
            id,
            session: call.session().to_string(),
            peer,
            peer_name,
            direction,
            state: view_state(call.state()),
            muted: false,
            held: false,
            held_by_them: false,
            media: false,
            pq_media: false,
            encryption: None,
            via: call.via().map(String::from),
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
        };
        self.publish(Change::CallAdded { call: view });
        let app = self.clone();
        tokio::spawn(async move {
            let mut poll = tokio::time::interval(Duration::from_millis(250));
            // §10.4 "Who seals": whether what went out for it was sealed
            let bodies = call.bodies_sealed();
            // §12.8 "Hold": who holds it, and whether the other side does, for the microphone
            let mut hold = call.hold_state();
            let on_hold = Arc::new(AtomicBool::new(false));
            let mut ticks: u64 = 0;
            // the sound's last counts, a second apart, and whether they were the call's (not the ringback's); the stage stalled
            let mut counted: (bool, std::collections::VecDeque<CallSound>) = (false, std::collections::VecDeque::new());
            let mut stalled: Option<String> = None;
            // the same for its pictures, while it has video
            let mut seen: std::collections::VecDeque<CallPictures> = std::collections::VecDeque::new();
            let mut pictures_stalled: Option<String> = None;
            // how many frames of theirs had come when last looked, and when one last came
            let mut far: (u64, Option<std::time::Instant>) = (0, None);
            let mut has_audio = false;
            let mut has_video = false;
            let mut was_answered = false;
            // placed here, with nothing from the callee's phone yet: until when that is not worth saying
            let mut quiet_until = (direction == Direction::Outgoing).then(|| tokio::time::Instant::now() + WAITING_AFTER);
            // when it was answered, for how long it was up
            let mut answered_at: Option<std::time::Instant> = None;
            // whether the camera was turned on for the video this side chose
            let mut camera_begun = false;
            // a call ringing here rings on the speaker, where the system does not ring for it, until it is answered,
            // declined or gone
            // while another call is up, a beep in its ear says that this one waits, on a phone too
            let rings = |state: &CallState| direction == Direction::Incoming && *state == CallState::Ringing;
            let aloud = || app.inner.ring.load(Ordering::Relaxed);
            let quiet = || app.inner.quiet.load(Ordering::Relaxed);
            if let Some(a) = app.inner.audio.as_ref().filter(|_| rings(&view_state(call.state())) && !quiet()) {
                if let Err(e) = a.ring(id, aloud()) {
                    tracing::warn!("call {id}: no ring: {e}");
                }
            }
            loop {
                tokio::select! {
                    changed = call.changed() => {
                        let state = changed.map(view_state).unwrap_or(CallState::Ended { reason: "transport.closed".into() });
                        let answered = matches!(state, CallState::Answered { .. });
                        was_answered |= answered;
                        if answered && answered_at.is_none() {
                            answered_at = Some(std::time::Instant::now());
                        }
                        let ringing_there = direction == Direction::Outgoing && state == CallState::Ringing;
                        let ended = state.ended();
                        let ringing_here = rings(&state);
                        let err = call.error();
                        let calling = state == CallState::Calling;
                        if !calling {
                            quiet_until = None;
                        }
                        app.update(id, |v| { v.waiting &= calling; v.state = state; v.error = err; });
                        app.say_presence();
                        // the caller hears it ring (§12.4: the callee's `ringing` progress), until the answer or the end
                        if let Some(a) = &app.inner.audio {
                            if ringing_there && !a.ringing_back(id) {
                                if let Err(e) = a.ringback(id) {
                                    tracing::warn!("call {id}: no ringback: {e}");
                                }
                            } else if !ringing_there && !calling && !answered {
                                // answered, it goes on until the other side is heard ([`audio::Audio::start`])
                                a.stop_ringback(id);
                            }
                            if ringing_here && !quiet() && !a.ringing(id) {
                                if let Err(e) = a.ring(id, aloud()) {
                                    tracing::warn!("call {id}: no ring: {e}");
                                }
                            } else if !ringing_here {
                                a.stop_ring(id);
                            }
                        }
                        if answered && !has_audio && !hold.borrow().ours {
                            if let Some(a) = &app.inner.audio {
                                match a.start(id, muted.clone(), on_hold.clone(), call.connected()) {
                                    Ok(()) => has_audio = true,
                                    Err(e) => tracing::warn!("call {id}: no audio devices: {e}"),
                                }
                            }
                        }
                        // on hold already, or without devices: nothing else ends the ringback
                        if let Some(a) = app.inner.audio.as_ref().filter(|_| answered && !has_audio) {
                            a.stop_ringback(id);
                        }
                        if ended {
                            if let Some(a) = &app.inner.audio {
                                a.stop(id);
                            }
                            if let Some(v) = &app.inner.video {
                                v.stop(id);
                            }
                            app.remember(id, was_answered, answered_at.map(|at| at.elapsed().as_secs()));
                            app.inner.calls.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
                            app.forget_ended();
                            return;
                        }
                    }
                    Ok(()) = hold.changed() => {
                        let now = *hold.borrow_and_update();
                        on_hold.store(now.theirs, Ordering::Relaxed);
                        if now.ours {
                            // the devices leave it: the speaker and the picture too, for the call that takes them
                            if let Some(a) = &app.inner.audio {
                                a.stop(id);
                            }
                            if let Some(v) = &app.inner.video {
                                v.stop(id);
                            }
                            (has_audio, has_video) = (false, false);
                        } else if was_answered && !has_audio {
                            if let Some(a) = &app.inner.audio {
                                match a.start(id, muted.clone(), on_hold.clone(), call.connected()) {
                                    Ok(()) => has_audio = true,
                                    Err(e) => tracing::warn!("call {id}: no audio devices: {e}"),
                                }
                            }
                        }
                        if now.ours || now.theirs {
                            // rule 3: a camera comes back by its user's choice
                            if let Some(v) = app.inner.video.as_ref().filter(|_| has_video) {
                                v.stop_sending();
                            }
                            camera_begun = false;
                        }
                        // nothing stalls that a hold stops: the counts start over
                        counted.1.clear();
                        seen.clear();
                        (stalled, pictures_stalled) = (None, None);
                        app.update(id, |v| {
                            (v.held, v.held_by_them) = (now.ours, now.theirs);
                            if now.ours {
                                (v.camera, v.far_video, v.sound, v.pictures) = (false, false, None, None);
                            }
                        });
                    }
                    action = rx.recv() => match action {
                        Some(Action::Accept { video }) => call = call.accept(video),
                        Some(Action::Decline) => call.command(dsip_endpoint::CallCommand::Decline { session: call.session().to_string() }),
                        Some(Action::HangUp) | None => call.hang_up(),
                        Some(Action::Hold) => call.hold(),
                        Some(Action::Resume) => call.resume(),
                        Some(Action::AddVideo) => {
                            call.add_video();
                            app.update(id, |v| { v.video_asked = true; v.video_refused = false; });
                        }
                    },
                    _ = poll.tick() => {
                        let (media, err) = (call.media_received(), call.error());
                        let pq_media = call.post_quantum_media();
                        // B§7: what the media stacks negotiated, once the path's keys are in
                        let encryption = call.media_security().map(|s| CallEncryption {
                            srtp_profile: s.srtp_profile,
                            dtls_version: s.dtls_version,
                            dtls_cipher: s.dtls_cipher,
                        });
                        // a video call's camera and picture, once it has the devices (what the answer accepted is known
                        // only then, B§2.1)
                        let video = call.video();
                        // the camera goes on with video this side chose, and stays off with video it only receives
                        let camera_wanted = video && call.sends_video();
                        let in_clear = *bodies.borrow() == Some(false);
                        if let Some(v) = &app.inner.video {
                            if has_audio && video && !has_video {
                                has_video = true;
                                if let Err(e) = v.show(id) {
                                    tracing::warn!("call {id}: its video not shown: {e}");
                                }
                            }
                            if has_video && camera_wanted && !camera_begun && !hold.borrow().theirs {
                                camera_begun = true;
                                if let Err(e) = v.send(id) {
                                    tracing::warn!("call {id}: no camera: {e}");
                                }
                            }
                        }
                        if quiet_until.is_some_and(|t| t <= tokio::time::Instant::now()) {
                            quiet_until = None;
                            app.update(id, |v| v.waiting = true);
                            if let Some(Err(e)) = app.inner.audio.as_ref().map(|a| a.waiting(id)) {
                                tracing::warn!("call {id}: no waiting tone: {e}");
                            }
                        }
                        // where this side's asking for video is (§12.8): waiting on the far end, or not taken
                        let ask = call.video_ask();
                        let (video_asked, video_refused) = (ask == dsip_phone::VideoAsk::Asked, ask == dsip_phone::VideoAsk::Refused && !video);
                        // the sound's counters about once a second, while it rings back or has the devices
                        ticks += 1;
                        let mut sound = match &app.inner.audio {
                            Some(a) if ticks.is_multiple_of(4) && (has_audio || a.ringing_back(id)) => Some(a.sound()),
                            _ => None,
                        };
                        // a stage stalled: counting no more over the last two seconds, the call's or the ringback's
                        if let Some(now) = &mut sound {
                            if counted.0 != has_audio {
                                counted = (has_audio, std::collections::VecDeque::new());
                                stalled = None;
                            }
                            if counted.1.len() == 2 {
                                // held by the other side, nothing is sent and nothing need come
                                stalled = counted.1.pop_front().filter(|_| !hold.borrow().theirs).and_then(|b| now.stall(&b, has_audio, media))
                                    // what is said before the call is connected is kept, not sent: that is no stall
                                    .filter(|stage| *stage != "sent" || *call.connected().borrow()).map(String::from);
                            }
                            counted.1.push_back(now.clone());
                            now.stalled = stalled.clone();
                        }
                        // the camera back where it stopped (a phone takes it from an app off the screen), every two seconds
                        if has_video && ticks.is_multiple_of(8) {
                            if let Some(v) = &app.inner.video {
                                v.heal(id);
                            }
                        }
                        let camera = app.inner.video.as_ref().is_some_and(|v| v.sending_to(id));
                        // their pictures come in: one came within FAR_VIDEO_GONE (a camera turned off sends none)
                        let far_video = match &app.inner.video {
                            Some(v) if has_video && v.showing() == Some(id) => {
                                let received = v.frames().1;
                                if received != far.0 {
                                    far = (received, (received > 0).then(std::time::Instant::now));
                                }
                                far.1.is_some_and(|at| at.elapsed() < FAR_VIDEO_GONE)
                            }
                            _ => false,
                        };
                        // the pictures' counters about once a second, and the stage that stalled over the last two
                        let pictures = match &app.inner.video {
                            Some(v) if has_video && ticks.is_multiple_of(4) => {
                                let mut now = v.pictures(id);
                                if seen.len() == 2 {
                                    pictures_stalled = seen.pop_front().and_then(|b| now.stall(&b, camera)).map(String::from);
                                }
                                seen.push_back(now.clone());
                                now.stalled = pictures_stalled.clone();
                                if now.stalled.as_deref() == Some("shown") {
                                    now.report = Some(v.report(id));
                                }
                                Some(now)
                            }
                            _ => None,
                        };
                        let differs = app.inner.state.lock().unwrap_or_else(|e| e.into_inner()).calls.get(&id)
                            .is_some_and(|v| v.media != media || v.pq_media != pq_media || v.encryption != encryption || v.error != err || v.video != video || v.camera != camera || v.far_video != far_video
                                || v.in_clear != in_clear || v.camera_wanted != camera_wanted || v.video_asked != video_asked || v.video_refused != video_refused
                                || sound.as_ref().is_some_and(|s| v.sound.as_ref() != Some(s))
                                || pictures.as_ref().is_some_and(|p| v.pictures.as_ref() != Some(p)));
                        if differs {
                            app.update(id, |v| {
                                v.media = media;
                                v.pq_media = pq_media;
                                v.encryption = encryption;
                                v.video = video;
                                v.camera = camera;
                                v.far_video = far_video;
                                v.in_clear = in_clear;
                                v.camera_wanted = camera_wanted;
                                v.video_asked = video_asked;
                                v.video_refused = video_refused;
                                v.error = err;
                                if sound.is_some() {
                                    v.sound = sound;
                                }
                                if pictures.is_some() {
                                    v.pictures = pictures;
                                }
                            });
                        }
                    }
                }
            }
        });
        id
    }

    /// Add video to answered audio call `call` (the latest, without): the call's task asks the far end (§12.8).
    fn add_video(&self, call: Option<u64>) -> Response {
        if self.inner.video.is_none() {
            return Response::error("this app has no video");
        }
        let Some(id) = call.or_else(|| self.pick(Pick::Latest)) else { return Response::error("no call is up") };
        match self.state().calls.get(&id) {
            None => return Response::error(format!("no call {id}")),
            Some(c) if !matches!(c.state, CallState::Answered { .. }) => return Response::error(format!("call {id} is not answered")),
            Some(c) if c.video => return Response::error(format!("call {id} has video")),
            Some(c) if c.video_asked => return Response::error(format!("call {id}: video is asked for")),
            Some(c) if c.held || c.held_by_them => return Response::error(format!("call {id} is on hold")),
            Some(_) => {}
        }
        self.act(Some(id), Pick::Latest, Action::AddVideo)
    }

    /// The camera on or off in video call `call` (the one shown, without).
    fn camera(&self, call: Option<u64>, on: bool) -> Response {
        let Some(v) = &self.inner.video else { return Response::error("this app has no video") };
        let Some(id) = call.or_else(|| v.showing()) else { return Response::error("no video call") };
        match self.state().calls.get(&id) {
            Some(c) if !c.video => return Response::error(format!("call {id} is not a video call")),
            None => return Response::error(format!("no call {id}")),
            Some(c) if on && (c.held || c.held_by_them) => return Response::error(format!("call {id} is on hold")),
            // video this side only receives so far: the far end is asked to take ours (§12.8), and the camera goes on
            // once it has
            Some(c) if on && !c.camera_wanted => {
                if c.video_asked {
                    return Response::Ok; // asked already, not answered yet
                }
                return match self.act(Some(id), Pick::Latest, Action::AddVideo) {
                    Response::Call { .. } => Response::Ok,
                    other => other,
                };
            }
            Some(_) => {}
        }
        let r = if on { v.send(id) } else { v.stop_sending(); Ok(()) };
        match r {
            Ok(()) => {
                self.update(id, |c| c.camera = on);
                Response::Ok
            }
            Err(e) => Response::error(format!("camera: {e}")),
        }
    }

    /// Change call `id`'s view with `f` and publish it.
    fn update(&self, id: u64, f: impl FnOnce(&mut CallView)) {
        let view = {
            let mut state = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
            let Some(v) = state.calls.get_mut(&id) else { return };
            f(v);
            v.clone()
        };
        let _ = self.inner.changes.send(Change::CallChanged { call: view });
    }

    pub(crate) fn publish(&self, change: Change) {
        self.inner.state.lock().unwrap_or_else(|e| e.into_inner()).apply(&change);
        let _ = self.inner.changes.send(change);
    }

    /// Add call `id`, ended, to the history; `duration_s` is how long it was up, if it was answered.
    fn remember(&self, id: u64, answered: bool, duration_s: Option<u64>) {
        let Some(c) = self.state().calls.get(&id).cloned() else { return };
        let reason = match &c.state {
            CallState::Ended { reason } => reason.clone(),
            _ => return,
        };
        let placed_video = self.inner.placed_video.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
        let mut history = self.state().history;
        history.push(CallRecord {
            video: c.video || placed_video,
            session: c.session,
            peer: c.peer,
            peer_name: c.peer_name,
            direction: c.direction,
            answered,
            reason,
            ended_at: dsip_transport::now_s(),
            duration_s,
        });
        let over = history.len().saturating_sub(HISTORY_MAX);
        history.drain(..over);
        self.set_history(history);
    }

    /// Keep the [`ENDED_KEPT`] most recent ended calls.
    fn forget_ended(&self) {
        let mut state = self.inner.state.lock().unwrap_or_else(|e| e.into_inner());
        let ended: Vec<u64> = state.calls.values().filter(|c| c.state.ended()).map(|c| c.id).collect();
        for id in ended.iter().take(ended.len().saturating_sub(ENDED_KEPT)) {
            state.calls.remove(id);
        }
    }
}

/// Why `name` cannot be a name given an identity, if it cannot.
fn name_error(name: &str) -> Option<String> {
    if name.chars().count() > NAME_MAX {
        return Some(format!("a name is at most {NAME_MAX} characters"));
    }
    if name.chars().any(char::is_control) {
        return Some("a name has no control characters".into());
    }
    None
}

/// A DID short enough for a name: its method, and the start and end of its key (the screens' `shortDid`).
pub(crate) fn short_did(did: &str) -> String {
    let (method, key) = did.rsplit_once(':').map_or(("", did), |(m, k)| (m, k));
    let chars: Vec<char> = key.chars().collect();
    if chars.len() <= 14 {
        return did.to_string();
    }
    let (head, tail): (String, String) = (chars[..8].iter().collect(), chars[chars.len() - 4..].iter().collect());
    format!("{method}:{head}…{tail}")
}

/// Make the folder `dir` and what is in it its owner's alone: contacts, messages and their keys are kept there, and an
/// install from before this version made it readable to everyone on the machine. Links are left as they are.
///
/// Impl: Unix; elsewhere the user's own folders are theirs by the system's rules. A file made in it later is under the
/// folder's protection, whatever its own mode.
pub(crate) fn owners_alone(dir: &std::path::Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let set = |path: &std::path::Path, mode| {
            if let Err(e) = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)) {
                tracing::warn!("{} stays readable to others: {e}", path.display());
            }
        };
        set(dir, 0o700);
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            match entry.file_type() {
                Ok(t) if t.is_dir() => owners_alone(&entry.path()),
                Ok(t) if t.is_file() => set(&entry.path(), 0o600),
                _ => {}
            }
        }
    }
    #[cfg(not(unix))]
    let _ = dir;
}

/// Write `value` to `path` whole, then rename it over the file, so a crash leaves the old one or the new one.
fn save_json(path: &std::path::Path, value: &impl serde::Serialize) {
    let tmp = path.with_extension("json.tmp");
    let r = serde_json::to_vec_pretty(value).map_err(std::io::Error::other)
        .and_then(|b| std::fs::write(&tmp, b))
        .and_then(|()| std::fs::rename(&tmp, path));
    if let Err(e) = r {
        tracing::warn!("saving {}: {e}", path.display());
    }
}

#[derive(Clone, Copy)]
enum Pick {
    Ringing,
    Latest,
}

fn view_state(s: dsip_phone::CallState) -> CallState {
    match s {
        dsip_phone::CallState::Calling => CallState::Calling,
        dsip_phone::CallState::Ringing => CallState::Ringing,
        dsip_phone::CallState::Answered { answered_by } => CallState::Answered { answered_by },
        dsip_phone::CallState::Ended { reason } => CallState::Ended { reason },
        _ => CallState::Calling,
    }
}

#[cfg(test)]
mod tests {
    use super::short_did;

    #[cfg(unix)]
    #[test]
    fn a_folder_open_to_others_is_closed() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        let dir = std::env::temp_dir().join(format!("dsip-app-owners-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (inside, outside) = (dir.join("identity"), dir.join("outside"));
        std::fs::create_dir_all(inside.join("media")).unwrap();
        for f in [inside.join("names.json"), inside.join("media/a.ogg"), outside.clone()] {
            std::fs::write(&f, "x").unwrap();
            std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o644)).unwrap();
        }
        symlink(&outside, inside.join("link")).unwrap();
        super::owners_alone(&inside);
        let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&inside), mode(&inside.join("media"))), (0o700, 0o700));
        assert_eq!((mode(&inside.join("names.json")), mode(&inside.join("media/a.ogg"))), (0o600, 0o600));
        assert_eq!(mode(&outside), 0o644, "what a link points to is not ours to change");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_contact_named_by_its_did_is_named_short() {
        assert_eq!(short_did("did:key:z6MkmDofjNWY2jwMsssxw3pkEUgHQqEQEX3ZPAm3eM7ghLKk"), "did:key:z6MkmDof…hLKk");
        assert_eq!(short_did("did:web:example.com"), "did:web:example.com");
        // cut on characters, not bytes
        assert_eq!(short_did("did:key:z6Mkåäöåäöåäöåäöåäö"), "did:key:z6Mkåäöå…öåäö");
    }
}
