//! Messages: the app's [`dsip_messenger::Messenger`], bound to the identity's mailbox, on a thread of its own (a
//! messenger's host is driven on one task, and its store is a SQLite connection). Commands reach it as requests on a channel; what it
//! hears becomes [`Change`]s of the app's state.
//!
//! On every binding it uploads fresh KeyPackages, syncs live, and publishes the device's reachability hint naming its
//! relay and its mailbox, as the browser client does (M§4.2, DHT Hints Profile §10): that is how a `did:dsip` identity's
//! mailbox is found. Another identity's mailbox is found in §8.1's order, its document first, then its hint
//! (`dsip_messenger::Messenger::discover_mailbox`).
//!
//! A conversation starts with first contact (M§14.1): `introduce` asks an identity for permission to message, it
//! answers with `accept_request`, and the grant it sends lets `message` create the direct conversation (M§7.2,
//! M§14.2). A group conversation (M§7.3) is made with identities that granted us, each one's KeyPackages fetched
//! from its mailbox with that grant; any member adds or removes another, and this identity leaves one. Every protocol
//! decision is the messenger's, or the phone's.
//!
//! The grant is the phone's: one §19.4 grant lets the requester call, message and follow presence ([`GRANT_SCOPE`],
//! P§6), issued by the phone's engine so it can be withdrawn later, and deposited at the requester's mailbox. The
//! requester's app hands the grant it reads there to its phone, which presents it to follow the granter's presence,
//! and follows it. A grant the phone issues later, carrying new presence keys when a grant was withdrawn (P§12.5),
//! is deposited at its grantee's mailbox the same way: there it is an unsolicited grant (M§14.1).
//!
//! Impl: the hint is re-signed every [`HINT_REFRESH_S`], two thirds of its life, and at once when the delegation or the
//! key agreement key it carries changes.

use std::path::PathBuf;
use std::time::Duration;

use serde_json::{json, Value};
use tokio::sync::{mpsc, oneshot};

use dsip_core::delegation::DelegationLifetime;
use dsip_messaging_device::{Event, Ui};
use dsip_messenger::{Engine, Host, Messenger, Output};
use dsip_mls::sqlite::SqliteProvider;

use crate::chat::{self, direct_with, gone_from};
use crate::state::{ConversationView, MessageView, RequestView};
use crate::{App, Change, Response};

/// The hint's life, seconds: the profile's maximum (§12.9).
pub const HINT_TTL_S: i64 = dsip_core::HINT_MAX_VALIDITY_S;
/// Seconds between re-signing the hint.
pub const HINT_REFRESH_S: u64 = (HINT_TTL_S as u64) * 2 / 3;
/// How many hints this device leaves with its mailbox for while it sleeps (Wake Profile W§4.5): 7 days of them,
/// [`dsip_transport::hints::SCHEDULE_STEP_S`] apart, within the 256 a waker keeps for a device. With no mailbox,
/// they are left with the relay.
pub const SCHEDULE_HINTS: usize = 252;
/// How old a schedule may get before it is left again: a day, so that at least six days are always ahead (W§4.5:
/// renewed when less than half is left, at the latest).
pub const SCHEDULE_RENEW_S: i64 = 86_400;
/// The file, in the state folder, that says when the schedule was last left and what it said.
const SCHEDULE_FILE: &str = "hint-schedule.json";

/// What a schedule says, as a digest: the identity, the device, the delegations it is signed under and the endpoints.
/// A schedule left for other values is replaced at once (W§4.5).
pub(crate) fn schedule_says(identity: &str, device: &str, delegation: &dsip_core::envelope::Envelope, key_agreement: Option<&dsip_core::envelope::Envelope>,
                            endpoints: &serde_json::Value) -> String {
    let text = serde_json::json!([identity, device, delegation.frame(), key_agreement.map(|k| k.frame()), endpoints]).to_string();
    dsip_core::b64::encode(&<sha2::Sha256 as sha2::Digest>::digest(text.as_bytes()))
}

/// Whether the schedule is to be left now: never left, left more than [`SCHEDULE_RENEW_S`] ago, or for other values.
pub(crate) fn schedule_due(state: &std::path::Path, says: &str, now: i64) -> bool {
    let held: Option<serde_json::Value> = std::fs::read(state.join(SCHEDULE_FILE)).ok().and_then(|b| serde_json::from_slice(&b).ok());
    !held.is_some_and(|h| h["says"] == says && h["at"].as_i64().is_some_and(|at| at <= now && now - at < SCHEDULE_RENEW_S))
}

pub(crate) fn schedule_sent(state: &std::path::Path, says: &str, now: i64) {
    if let Err(e) = std::fs::write(state.join(SCHEDULE_FILE), serde_json::json!({"says": says, "at": now}).to_string()) {
        tracing::warn!("hint schedule: {}: {e}", state.join(SCHEDULE_FILE).display());
    }
}

/// When a delegation was issued, read from its payload; 0 when it does not say.
pub(crate) fn issued_at(delegation: &dsip_core::envelope::Envelope) -> i64 {
    dsip_core::delegation::times(delegation).map_or(0, |(issued, _)| issued)
}

/// When a delegation ends (§7.4), read from its payload.
pub(crate) fn expires_at(delegation: &dsip_core::envelope::Envelope) -> Option<i64> {
    let p: serde_json::Value = serde_json::from_slice(&dsip_core::b64::decode(&delegation.payload)?).ok()?;
    p["expires_at"].as_i64()
}
/// What accepting a request grants: calls (§19.4), messages (M§14.2) and presence (P§6), as the browser client's
/// grant does.
pub const GRANT_SCOPE: &[&str] = &["dsip.invite", "dsip.message", "dsip.subscribe"];
/// How long a grant lasts: 30 days, as the messenger's own.
pub const GRANT_VALID_S: i64 = 30 * 86_400;
/// What the introduction sent back on accepting one says (the app takes accepting to mean both ways).
pub const INTRODUCED_BACK: &str = "Accepted your introduction";

/// Why a message to someone unblocked does not go yet: the conversation left is one with them until their device has
/// taken note, and there is no other meanwhile (M§7.2, M§7.3 "Leaving").
const NOT_CLOSED: &str = "the conversation you left is not closed yet: it is once their app has been online. Try again then";

/// KeyPackages uploaded on every binding, and after each conversation joined (M§5.5).
pub const KEY_PACKAGES_PER_BIND: usize = 2;

/// Where the identity's messages go.
#[derive(Debug, Clone)]
pub struct MessagingConfig {
    /// The identity's mailbox, `(DID, wss URI)`: one that serves it (an operator's, which enrols identities that bind,
    /// spec-gap 115).
    pub mailbox: (String, String),
    /// Hints nodes (`https://host:port`): where this device publishes its hint and looks up others'.
    pub hints_nodes: Vec<String>,
    /// A PEM certificate to trust for mailboxes and hints nodes, besides the platform's roots.
    pub ca: Option<PathBuf>,
    /// Where the device's messaging state lives (`device.sqlite`, fetched media).
    pub state_dir: PathBuf,
    /// Fetch `did:web` documents to find those identities' mailboxes (§7.2).
    pub fetch_did_web: bool,
    /// Tell the other members of a conversation how far the user has read it; without it, only this identity's own
    /// devices are told (M§10.5).
    pub read_receipts: bool,
}

/// A request to the messaging thread.
pub(crate) enum Req {
    /// The network is back: a redial that is waiting dials now.
    Reconnect,
    Introduce { to: String, purpose: String, reply: oneshot::Sender<Response> },
    AcceptRequest { id: String, reply: oneshot::Sender<Response> },
    DeclineRequest { id: String, reply: oneshot::Sender<Response> },
    Message { to: String, text: String, reply: oneshot::Sender<Response> },
    ShareContact { to: String, identity: String, name: Option<String>, reply: oneshot::Sender<Response> },
    SendFile { to: String, path: String, name: Option<String>, reply: oneshot::Sender<Response> },
    SendAudio { to: String, path: String, purpose: String, session: Option<String>, reply: oneshot::Sender<Response> },
    VoicemailOffer { to: String, reason: String, reply: oneshot::Sender<Response> },
    Thread { conversation: String, reply: oneshot::Sender<Response> },
    /// The user read the conversation through message `through`, or all of it.
    /// The identity's other devices changed: one was added, or removed with `revocation`.
    Devices { revocation: Option<Box<dsip_core::envelope::Envelope>> },
    Read { conversation: String, through: Option<String>, reply: oneshot::Sender<Response> },
    /// Fetch the attachment of message `id`, which waits for the user.
    FetchFile { conversation: String, id: String, reply: oneshot::Sender<Response> },
    CreateGroup { members: Vec<String>, reply: oneshot::Sender<Response> },
    AddMember { conversation: String, identity: String, reply: oneshot::Sender<Response> },
    RemoveMember { conversation: String, identity: String, reply: oneshot::Sender<Response> },
    Leave { conversation: String, reply: oneshot::Sender<Response> },
    /// Delete message `id` of a conversation on this device, or with no `id`, the conversation (its messages; a group
    /// is left, a direct one hidden).
    Forget { conversation: String, id: Option<String>, reply: oneshot::Sender<Response> },
    /// Deposit a grant the phone issued at its grantee's mailbox.
    Deliver { to: String, grant: String },
    /// Every grant to `identity` was revoked: none waiting for its mailbox goes any more.
    Withdraw { identity: String },
    /// Someone was blocked or unblocked ([`crate::Command::Block`]): carry out the list as it is now.
    Blocks,
    /// Send this identity's card, changed, to those it granted ([`send_cards`]).
    SendCards,
    /// Grant again an identity whose grant was withdrawn ([`share_again`]).
    ShareAgain { identity: String, reply: oneshot::Sender<Response> },
    /// Register with the mailbox to be woken (A5d), or end the registration (`None`).
    Wake { ask: Option<crate::wake::MailboxAsk>, reply: oneshot::Sender<(crate::Registration, Option<crate::wake::Registered>)> },
    /// Present an admission code to the mailbox (M§4.1, spec-gap 185).
    Admit { code: String, reply: oneshot::Sender<Response> },
    Stop,
}

/// The messenger's host: what it hears goes to the app's state.
pub(crate) struct AppHost {
    app: App,
    me: String,
    /// A binding happened: sync live and publish the hint (the messenger's own redial syncs once, not live).
    bound: bool,
    /// Requests accepted by themselves ([`auto_accept`]), tried once each.
    auto_tried: std::collections::BTreeSet<String>,
    /// Where attachments are kept, fetched or sent (the messenger's `media_dir`).
    media: PathBuf,
    /// The hints nodes: another identity's mailbox entry, for its voicemail (M§13.2).
    hints: dsip_transport::hints::HintsClient,
    /// The device's key and the mailbox's DID, for the `mailbox-config` that presents an admission code (M§5.7).
    device: dsip_core::keys::KeyPair,
    mailbox: String,
    /// Identities a grant could not be delivered to before it ended ([`reissue`]).
    undelivered: Vec<String>,
    /// The attachments not fetched before the user asks (M§8.4), by conversation and content id; kept across restarts.
    waits: std::collections::BTreeMap<String, Waits>,
    /// Those the user asked for, until they are here or given up.
    asked: std::collections::BTreeMap<String, Waits>,
    /// Something of a blocked identity's is here to be dropped or left ([`uphold_blocks`]).
    blocks_due: bool,
    /// The messages of blocked identities that came in direct conversations, by group and content id, to be deleted.
    unwanted: Vec<(String, String)>,
    /// The direct conversations the other one left, each with the grant of theirs held then: they are added back only
    /// with one given since ([`conversation_for`]). Kept across restarts.
    left: std::collections::BTreeMap<String, String>,
    /// The conversations this device is leaving: there until another member's device commits it (M§7.3 "Leaving").
    closing: std::collections::BTreeSet<String>,
    /// A conversation was joined, with one of this device's KeyPackages: fresh ones are due ([`upload_key_packages`]).
    keys_due: bool,
}

/// Whether a server refused this device because its identity revoked it (§7.4): the verdict's name, in the refusal.
fn says_removed(error: &str) -> bool {
    error.contains("delegation-revoked")
}

/// An attachment the messenger did not fetch by itself, with what fetching it takes ([`Messenger::fetch_blob`]).
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct Waits {
    group: String,
    sender: String,
    object: Value,
    blobs: Value,
    host: String,
    size: u64,
}

impl AppHost {
    /// The identity's other devices changed in the file the app keeps them in.
    pub(crate) fn devices_changed(&self) {
        self.app.devices_changed();
    }

    /// Where an attachment is listed in [`AppHost::waits`].
    fn place(group: &str, id: &str) -> String {
        format!("{group} {id}")
    }

    /// `m` with its attachment's place and size, when it waits for the user.
    fn with_waits(&self, mut m: MessageView) -> MessageView {
        m.waits = self.waits.get(&Self::place(&m.conversation, &m.id)).map(|w| crate::state::FileWaits { host: w.host.clone(), size: w.size });
        m
    }
}

impl Host<SqliteProvider> for AppHost {
    async fn output(&mut self, engine: &Engine<SqliteProvider>, out: Output) {
        match out {
            Output::Event(Event::Ui(Ui::Message { group, object, .. })) => {
                let mut message = MessageView::of(&group, &object, &self.me, &self.media);
                // M§14.3: nothing of a blocked identity's is shown. In a group the screen says that there was a message
                if self.app.blocks(&message.from) && !is_group(engine, &group) {
                    tracing::info!("a message from {}, who is blocked, is not shown", message.from);
                    self.unwanted.push((message.conversation, message.id));
                    self.blocks_due = true;
                    return;
                }
                message.status = statuses(engine, &group, &self.me).remove(&message.id);
                // a deleted direct conversation is listed again when a message comes in it
                self.app.hide(&message.conversation, false);
                message.conversation = chat::listed_as(engine, &self.app, &group);
                self.app.publish(Change::Message { message });
            }
            Output::Event(Event::Ui(Ui::Dropped { why })) => tracing::warn!("messaging: dropped: {why}"),
            // nothing to show for it, and it does not come again: the log is where it can be found
            Output::Event(Event::Ui(Ui::Unprocessable { class, why, .. })) => tracing::warn!("messaging: a {class} could not be used: {why}"),
            Output::Event(Event::Ui(Ui::Granted { by, profile, .. })) => {
                if self.app.blocks(&by) {
                    return;
                }
                // §19.4: anyone may sign a grant and leave it here. It says what they allow us, not that we know them:
                // only one from an identity we asked, granted, or have as a contact becomes a contact's
                let ours = self.app.inner.phone.granted().await.unwrap_or_default().contains(&by);
                if !ours && !self.app.knows(&by) && !self.app.state().messaging.introduced.iter().any(|i| i.to == by) {
                    tracing::info!("a grant from {by}, whom we did not ask: nothing is made of it");
                    return;
                }
                // §19.4 "Keeping it": the grantor's card replaces the one held; a grant without one leaves it
                let until = engine.grant_held(&by).and_then(crate::profile::grant_until);
                match (&profile, until) {
                    (Some(card), _) => self.app.keep_card(&by, card, until),
                    // a renewal without a card: the one held stays for as long as the grant now lasts (spec-gap 213)
                    (None, Some(until)) => self.app.extend_card(&by, until),
                    (None, None) => {}
                }
                // the phone holds it too, to present when following their presence (P§6)
                if let Some(g) = engine.grant_held(&by) {
                    match self.app.inner.phone.hold_grant(g).await {
                        Ok(true) => self.app.follow(&by).await,
                        Ok(false) => tracing::info!("the grant from {by} does not admit presence here"),
                        Err(e) => tracing::warn!("holding the grant from {by}: {e}"),
                    }
                }
                // a grant that follows the one held (new presence keys, P§12.5; a changed card, §19.4) accepts nothing
                // anew: the contact is there already, and the user is told of no acceptance. They are there already when
                // they accepted our introduction before, or when it was we who accepted theirs (we hold a grant we issued
                // them: what they send after that answers nothing we asked)
                let known = ours || self.app.state().messaging.introduced.iter().any(|i| i.to == by && i.accepted);
                self.app.introduction_accepted(&by);
                if !known {
                    self.app.publish(Change::Granted { by });
                }
            }
            // M§9.2: the hub accepted one of ours, or a receipt came: how far each of ours has got
            Output::Event(Event::Ui(Ui::Sent { group, .. } | Ui::Receipt { group, .. })) => {
                let statuses = statuses(engine, &group, &self.me);
                if !statuses.is_empty() {
                    self.app.publish(Change::MessageStatus { conversation: chat::listed_as(engine, &self.app, &group), statuses });
                }
            }
            Output::Event(Event::Ui(Ui::Card { by, .. })) if self.app.blocks(&by) => {}
            Output::Event(Event::Ui(Ui::Card { by, card, .. })) => {
                // M§8.6: their card as it is now, sent in our conversation; kept as the card of the grant held from
                // them (§19.4 "Keeping it"), and nothing is accepted by it
                self.app.keep_card(&by, &card, engine.grant_held(&by).and_then(crate::profile::grant_until));
            }
            // M§7.3 "Leaving": the other one of a direct conversation leaves it, by this device's commit...
            Output::Event(Event::Ui(Ui::LeaveCommitting { ref group, ref identity, .. })) => {
                if engine.conversations(dsip_transport::now_s() as f64).iter().any(|c| c.group == *group && c.kind == "direct") {
                    self.left.insert(group.clone(), engine.grant_held(identity).unwrap_or_default().to_string());
                }
            }
            // ... or by another device's
            Output::Event(Event::Ui(Ui::Epoch { ref group, .. })) => {
                let c = engine.conversations(dsip_transport::now_s() as f64).into_iter().find(|c| c.group == *group);
                match c.and_then(|c| gone_from(&c)) {
                    Some(peer) => {
                        self.left.entry(group.clone()).or_insert_with(|| engine.grant_held(&peer).unwrap_or_default().to_string());
                    }
                    None => {
                        self.left.remove(group);
                    }
                }
            }
            Output::Event(Event::Ui(Ui::Removed { group, left: true, .. })) => {
                self.closing.remove(&group);
            }
            Output::Event(Event::Ui(Ui::Joined { ref kind, .. })) if kind != "personal" => self.keys_due = true,
            Output::Event(Event::Ui(Ui::Removed { group, by, left: false, .. })) => {
                self.app.publish(Change::Removed { conversation: group, by });
            }
            // M§12.3 "After": another device of the identity renewed this one's delegation: the phone presents it too
            Output::Event(Event::Ui(Ui::DelegationRenewed { .. })) => {
                self.app.set_messaging(|m| m.device_expires = None);
                if let Err(e) = self.app.inner.phone.adopt_delegation(engine.delegation().clone()).await {
                    tracing::warn!("messaging: the renewal of this device's delegation: {e}");
                }
            }
            Output::Event(Event::Ui(Ui::DelegationExpiring { expires_at })) => {
                self.app.set_messaging(|m| m.device_expires = Some(expires_at));
            }
            Output::Event(Event::Ui(Ui::DelegationRenewalSent { device, .. })) => {
                tracing::info!("messaging: this device renewed {device}");
            }
            // M§12.4: another device passed on the identity's key agreement key
            Output::Event(Event::Ui(Ui::KeyAgreementKey { .. })) => {
                if let Some(ka) = engine.key_agreement().cloned() {
                    if let Err(e) = self.app.inner.phone.adopt_key_agreement(ka).await {
                        tracing::warn!("messaging: the key agreement key passed on: {e}");
                    }
                }
            }
            Output::GrantDelivered { to, grant } => {
                tracing::info!("the grant for {to} is at its mailbox");
                self.app.inner.phone.grant_delivered(&grant);
            }
            Output::GrantUndelivered { to, error, .. } => {
                tracing::warn!("the grant for {to} was not delivered: {error}");
                self.undelivered.push(to);
            }
            // M§8.4: an attachment not fetched by itself: the message says where it is and how large
            Output::BlobWaits { group, sender, object, blobs, host, size } => {
                let id = object["id"].as_str().unwrap_or("").to_string();
                self.waits.insert(Self::place(&group, &id), Waits { group: group.clone(), sender, object, blobs, host: host.clone(), size });
                self.app.publish(Change::FileWaits { conversation: chat::listed_as(engine, &self.app, &group), id, waits: crate::state::FileWaits { host, size } });
            }
            Output::BlobGaveUp { id, why } => {
                tracing::info!("messaging: attachment {id} not fetched: {why}");
                // one the user asked for can be asked for again
                let again: Vec<String> = self.asked.iter().filter(|(_, w)| w.object["id"] == id).map(|(k, _)| k.clone()).collect();
                for k in again {
                    let Some(w) = self.asked.remove(&k) else { continue };
                    let waits = crate::state::FileWaits { host: w.host.clone(), size: w.size };
                    let id = w.object["id"].as_str().unwrap_or("").to_string();
                    self.app.publish(Change::FileWaits { conversation: chat::listed_as(engine, &self.app, &w.group), id, waits });
                    self.waits.insert(k, w);
                }
            }
            Output::Blob { object, path, .. } => {
                // an attachment fetched and decrypted (M§8.4 rule 7): its conversation's group, for the screen
                let now = dsip_transport::now_s() as f64;
                let group = engine.conversations(now).into_iter().find(|c| object["conversation"] == c.conversation.as_str()).map(|c| c.group);
                if let Some(conversation) = group {
                    let id = object["id"].as_str().unwrap_or("").to_string();
                    self.asked.remove(&Self::place(&conversation, &id));
                    self.waits.remove(&Self::place(&conversation, &id));
                    let conversation = chat::listed_as(engine, &self.app, &conversation);
                    self.app.publish(Change::MessageFile { conversation, id, showable: crate::pixels::showable(&path), path: path.to_string_lossy().into_owned() });
                }
            }
            Output::Connected { mailbox, .. } => {
                tracing::info!("messaging: bound to mailbox {mailbox}");
                self.bound = true;
                self.app.set_messaging(|m| (m.connected, m.device_removed) = (true, false));
            }
            Output::Disconnected => self.app.set_messaging(|m| m.connected = false),
            Output::ConnectionError(error) => self.app.set_messaging(|m| (m.connected, m.device_removed) = (false, m.device_removed || says_removed(&error))),
            Output::ReconnectFailed { error, wait_s } => {
                tracing::info!("messaging: redial failed ({error}); again in {wait_s} s");
                if says_removed(&error.to_string()) {
                    self.app.set_messaging(|m| m.device_removed = true);
                }
            }
            Output::Error(e) => tracing::warn!("messaging: {e}"),
            _ => {}
        }
        self.blocks_due |= refresh(self, engine);
    }

    fn saved(&self) -> Value {
        // one asked for and not here yet waits again after a restart
        let waits: std::collections::BTreeMap<_, _> = self.waits.iter().chain(&self.asked).collect();
        json!({"waits": waits, "left": self.left})
    }

    fn knows(&self, identity: &str) -> bool {
        self.app.knows(identity) && !self.app.blocks(identity)
    }
}

/// Publish the conversations and requests if they changed.
/// How far each message this identity (`me`) sent in `group` has got, by its id ([`MessageView::status`]).
///
/// Spec: M§9.2 (the sender's states), M§10.1 (`accepted` is the service's claim: `sent`, never delivery), M§10.2
/// (`delivered`: a receipt from another identity; one of our own devices' says nothing of the others), M§10.3 (`read`:
/// another identity's watermark at or past the message).
fn statuses(engine: &Engine<SqliteProvider>, group: &str, me: &str) -> std::collections::BTreeMap<String, String> {
    let thread = engine.thread(group);
    let marks = engine.read_marks(group);
    // the furthest place in the thread another member has said they read through
    let read_through = marks
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(who, _)| who.as_str() != me)
        .filter_map(|(_, id)| thread.iter().position(|m| m["object"]["id"] == *id))
        .max();
    thread
        .iter()
        .enumerate()
        .filter(|(_, m)| m["mine"] == true)
        .filter_map(|(i, m)| {
            let delivered = m["delivered"].as_object().is_some_and(|by| by.keys().any(|who| who != me));
            let status = match () {
                () if m["seq"].is_null() => "pending",
                () if read_through.is_some_and(|r| i <= r) => "read",
                () if delivered => "delivered",
                () => "sent",
            };
            Some((m["object"]["id"].as_str()?.to_string(), status.to_string()))
        })
        .collect()
}

/// Whether `gid` is a group conversation this identity is in.
fn is_group(engine: &Engine<SqliteProvider>, gid: &str) -> bool {
    engine.conversations(dsip_transport::now_s() as f64).iter().any(|c| c.group == gid && c.kind == "group")
}

/// Whether `peer` left a direct conversation of `convs` and gave no permission since: nothing can be sent to them.
///
/// Each one they left counts: blocked, accepted anew and blocked again, they left the first before the permission held
/// now, and the last with it.
fn left_for_good(engine: &Engine<SqliteProvider>, host: &AppHost, convs: &[dsip_messaging_device::Conversation], peer: &str) -> bool {
    let held = engine.grant_held(peer).unwrap_or_default();
    convs.iter().filter(|c| gone_from(c).as_deref() == Some(peer)).any(|c| host.left.get(&c.group).is_some_and(|then| then == held))
}

/// The other identity of the direct conversation `c`, when it is one of `blocked`.
fn blocked_peer(c: &dsip_messaging_device::Conversation, blocked: &std::collections::BTreeSet<String>) -> Option<String> {
    (c.kind == "direct").then(|| c.peer.iter().chain(&c.members).find(|m| blocked.contains(*m)).cloned())?
}

/// How many messages in the group `gid` came after what `me` has read (M§10.3), those of `blocked` left out.
///
/// Impl: as the engine counts them: what this identity wrote it wrote having seen what came before.
fn unread(engine: &Engine<SqliteProvider>, gid: &str, me: &str, blocked: &std::collections::BTreeSet<String>) -> usize {
    if blocked.is_empty() {
        return engine.unread(gid);
    }
    let thread: Vec<Value> = engine.thread(gid).into_iter().filter(|m| m["group"] == gid && m["seq"].is_i64()).collect();
    let mark = engine.read_marks(gid)[me].clone();
    let seen = thread.iter().rposition(|m| m["mine"] == true || (mark.is_string() && m["object"]["id"] == mark)).map_or(0, |i| i + 1);
    thread[seen..].iter().filter(|m| m["object"]["object"] == "content" && !m["object"]["sender"].as_str().is_some_and(|s| blocked.contains(s))).count()
}

/// Whether something of a blocked identity's was left out: a request to forget, or a direct conversation to leave
/// ([`uphold_blocks`]).
fn refresh(host: &AppHost, engine: &Engine<SqliteProvider>) -> bool {
    let app = &host.app;
    let now = dsip_transport::now_s() as f64;
    let (me, blocked) = (app.state().me.identity, app.blocked());
    let mut due = false;
    let convs = engine.conversations(now);
    // a sender whose clock is ahead does not keep its conversation first
    let last_at = |groups: &std::collections::BTreeSet<String>| {
        groups.iter().flat_map(|g| engine.thread(g)).filter(|m| !m["object"]["sender"].as_str().is_some_and(|s| blocked.contains(s)))
            .filter_map(|m| m["object"]["sent_at"].as_i64()).max().map(|t| t.min(now as i64))
    };
    let mut conversations: Vec<ConversationView> = vec![];
    let mut listed = std::collections::BTreeSet::new();
    for c in convs.iter().filter(|c| c.kind != "personal") {
        if blocked_peer(c, &blocked).is_some() {
            due = true;
            continue;
        }
        // one chat per person, where the first of their conversations is
        let (c, groups) = match c.peer.as_deref().filter(|_| c.kind == "direct") {
            Some(peer) if !listed.insert(peer.to_string()) => continue,
            Some(peer) => (direct_with(&convs, peer).unwrap_or(c), chat::parts_with(app, &convs, peer)),
            None => (c, [c.group.clone()].into()),
        };
        let theirs: Vec<_> = convs.iter().filter(|x| groups.contains(&x.group)).collect();
        if theirs.iter().all(|x| app.hidden(&x.group)) {
            continue;
        }
        conversations.push(ConversationView {
            unread: theirs.iter().map(|x| unread(engine, &x.group, &me, &blocked)).sum(),
            last_at: last_at(&groups),
            group: c.group.clone(),
            conversation: c.conversation.clone(),
            kind: c.kind.clone(),
            peer: c.peer.clone(),
            members: c.members.clone(),
            pending: theirs.iter().map(|x| x.pending).sum(),
            closed: gone_from(c).is_some_and(|peer| left_for_good(engine, host, &convs, &peer)),
        });
    }
    // someone unblocked and not written to since: what was said before is here, and a message begins anew
    for peer in app.former().into_values().collect::<std::collections::BTreeSet<_>>() {
        if blocked.contains(&peer) || listed.contains(&peer) {
            continue;
        }
        let groups = chat::parts_with(app, &convs, &peer);
        let Some(group) = chat::listed_with(engine, app, &convs, &peer).filter(|_| groups.iter().any(|g| !engine.thread(g).is_empty())) else { continue };
        conversations.push(ConversationView {
            last_at: last_at(&groups),
            conversation: group.clone(),
            group,
            kind: "direct".into(),
            peer: Some(peer),
            members: vec![me.clone()],
            pending: 0,
            unread: 0,
            closed: false,
        });
    }
    let requests: Vec<RequestView> = engine
        .requests()
        .iter()
        .filter(|(_, p)| {
            let theirs = p["from"].as_str().is_some_and(|f| blocked.contains(f));
            due |= theirs;
            !theirs
        })
        .map(|(id, p)| RequestView {
            id: id.clone(),
            from: p["from"].as_str().unwrap_or("").to_string(),
            name: p["identity"]["display_name"].as_str().map(String::from),
            purpose: p["purpose"].as_str().map(String::from),
            card: p.get("profile").filter(|c| c.is_object()).map(|c| crate::profile::view(&app.inner.identity_dir, c)),
        })
        .collect();
    app.expire_cards();
    let (convs_changed, reqs_changed) = {
        let s = app.inner.state.lock().unwrap_or_else(|e| e.into_inner());
        (s.messaging.conversations != conversations, s.messaging.requests != requests)
    };
    if convs_changed {
        app.publish(Change::Conversations { conversations });
    }
    if reqs_changed {
        app.publish(Change::Requests { requests });
    }
    due
}

/// The messaging thread's stack. Everything the messenger does for one frame is one future driven here, group
/// cryptography included, and the 2 MiB a thread gets by default were not enough for it in a debug build. It is address
/// space: only what is used takes memory.
const STACK: usize = 16 * 1024 * 1024;

/// Start the messaging thread for the identity in `identity_dir`, whose relay is `relay`.
pub(crate) fn spawn(app: App, cfg: MessagingConfig, identity_dir: PathBuf, relay: String) -> Result<mpsc::UnboundedSender<Req>, String> {
    let id = crate::keys::load_identity(&identity_dir).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&cfg.state_dir).map_err(|e| format!("{}: {e}", cfg.state_dir.display()))?;
    crate::owners_alone(&cfg.state_dir);
    let (tx, rx) = mpsc::unbounded_channel();
    // the store is a SQLite connection, which stays on the thread that opened it: opened there, its failure sent back
    let (opened, open_result) = std::sync::mpsc::channel::<Result<(), String>>();
    std::thread::Builder::new()
        .name("dsip-app messaging".into())
        .stack_size(STACK)
        .spawn(move || {
            let store = match SqliteProvider::open(&cfg.state_dir.join("device.sqlite")) {
                Ok(s) => s,
                Err(e) => return drop(opened.send(Err(format!("messaging state: {e:?}")))),
            };
            let rt = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
                Ok(rt) => rt,
                Err(e) => return drop(opened.send(Err(format!("messaging: no runtime: {e}")))),
            };
            let _ = opened.send(Ok(()));
            let local = tokio::task::LocalSet::new();
            if let Err(e) = local.block_on(&rt, run(app, cfg, id, relay, store, rx)) {
                tracing::warn!("messaging stopped: {e}");
            }
        })
        .map_err(|e| e.to_string())?;
    open_result.recv().map_err(|_| "messaging thread ended".to_string())??;
    Ok(tx)
}

/// Seconds between tries at learning a mailbox's DID ([`mailbox_now`]).
const MAILBOX_ASK_S: u64 = 5;
/// How soon what is still to do for the identity's other devices is tried again, the first time; then each time twice as
/// long after, up to [`DEVICES_CHECK_S`]. A device just added puts its KeyPackages at the mailbox once it starts.
const DEVICES_AGAIN_S: u64 = 5;
/// How often it is looked over when all is done: a conversation a contact began while a device was away.
const DEVICES_CHECK_S: u64 = 3600;

/// The DID the mailbox at `cfg`'s address has now, from the `hello` it answers this device's with (M§4.3): asked
/// until it answers.
///
/// Spec: none (infrastructure). Impl: for settings kept from DSIP 1.0 only, whose mailbox is named by a `did:key`.
/// DSIP 2.0 has no such DID (§7.2), so the name cannot be any 2.0 mailbox's and the binding would be refused for good
/// (`WrongMailbox`), with no hint published. The mailbox at the same address is taken for the one the user chose, by
/// the DID it proves in its `hello` over TLS to that address, as the relay's is. A mailbox named by any other DID is
/// never renamed: a different DID at its address stays a refusal.
async fn mailbox_now(cfg: &MessagingConfig, id: &dsip_phone::Identity) -> Result<String, String> {
    let tls = dsip_transport::tls::client_config(cfg.ca.as_deref()).map_err(|e| e.to_string())?;
    loop {
        let params = dsip_transport::conn::ConnectParams {
            url: cfg.mailbox.1.clone(),
            tls: tls.clone(),
            device: &id.device,
            on_behalf_of: Some(id.meta.identity.clone()),
            delegations: vec![id.delegation.clone()],
            revocations: vec![],
            supported: dsip_core::version::Supported::all_known(),
        };
        let asked = dsip_transport::conn::Connection::connect(&params, &dsip_core::did::StaticResolver::default(), &mut Default::default()).await;
        match asked {
            Ok(conn) => return Ok(conn.relay.did.clone()),
            Err(e) => tracing::warn!("messaging: mailbox {} does not say who it is: {e}; asking again", cfg.mailbox.1),
        }
        tokio::time::sleep(Duration::from_secs(MAILBOX_ASK_S)).await;
    }
}

async fn run(app: App, mut cfg: MessagingConfig, id: dsip_phone::Identity, relay: String, store: SqliteProvider,
             mut rx: mpsc::UnboundedReceiver<Req>) -> Result<(), String> {
    let identity = id.meta.identity.clone();
    if cfg.mailbox.0.starts_with("did:key:") {
        // settings from DSIP 1.0: the mailbox at this address has a 2.0 DID now (see `mailbox_now`)
        let now = mailbox_now(&cfg, &id).await?;
        tracing::info!("messaging: the mailbox at {} was {} in DSIP 1.0 and is {now}", cfg.mailbox.1, cfg.mailbox.0);
        cfg.mailbox.0 = now;
    }
    let now = dsip_transport::now_s();
    let err = |e: &dyn std::fmt::Display| e.to_string();
    let mut saved = dsip_messaging_device::Store::get(&store, "messenger").map_err(|e| format!("{e:?}"))?.unwrap_or(Value::Null);
    if let (Some(resume), true) = (dsip_messaging_device::Store::get(&store, "resume").map_err(|e| format!("{e:?}"))?, saved.is_object()) {
        saved["resume"] = resume; // spec-gap 44: the item transactions keep the delivery state under its own key
    }
    // the identity's key agreement key opens sealed introductions first (§7.3, spec-gap 179)
    let engine_identity = dsip_messenger::engine_identity_with(&identity, &id.device, id.controller.as_ref(), &id.delegation, &id.meta.display_name, id.key_agreement.as_ref());
    let mut engine = Engine::open(&engine_identity, &cfg.mailbox.0, &cfg.mailbox.1, store, &saved, now as f64).map_err(|e| err(&e.0))?;
    // Impl: for the time apps before 0.12.0 are in use, whose delegations last a year (§7.4 "Lifetime")
    engine.set_delegation_lifetime(DelegationLifetime::Optional);
    engine.set_read_disclosed(cfg.read_receipts, now as f64);
    let kept = saved["dsip-app"].clone();
    let mcfg = dsip_messenger::Config {
        identity: identity.clone(),
        device: id.device.clone(),
        delegation: id.delegation.clone(),
        mailbox: cfg.mailbox.clone(),
        resolver_files: vec![],
        ca: cfg.ca.clone(),
        media_dir: cfg.state_dir.join("media"),
        host_key: "dsip-app".into(),
    };
    let pem = match &cfg.ca {
        Some(p) => Some(std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?),
        None => None,
    };
    let hints = dsip_transport::hints::HintsClient::new(cfg.hints_nodes.clone(), pem.as_deref()).map_err(|e| err(&e))?
        .with_delegation_lifetime(DelegationLifetime::Optional);
    let mut mx = Messenger::new(engine, mcfg, kept["pending_blobs"].as_array().cloned().unwrap_or_default()).map_err(|e| err(&e))?.with_hints(hints.clone());
    if cfg.fetch_did_web {
        if let Some(web) = dsip_transport::resolver::web_documents(true, dsip_transport::DidWebResolver::TTL_S, cfg.ca.as_deref(), dsip_transport::outbound::Addresses::Any).map_err(|e| err(&e))? {
            mx = mx.with_did_web(web);
        }
    }
    let mut host = AppHost { app: app.clone(), me: identity.clone(), bound: false, auto_tried: Default::default(),
                             media: cfg.state_dir.join("media"), hints: hints.clone(), device: id.device.clone(),
                             mailbox: cfg.mailbox.0.clone(), undelivered: vec![],
                             waits: serde_json::from_value(kept["waits"].clone()).unwrap_or_default(), asked: Default::default(), blocks_due: true, unwanted: vec![],
                             left: serde_json::from_value(kept["left"].clone()).unwrap_or_default(),
                             closing: Default::default(), keys_due: false };
    // M§12.3, M§12.4: what another device of the identity passed on while the phone was not told, and what the phone
    // changed while the messenger was not running
    let phone = &app.inner.phone;
    let (mut delegations, mut keys, mut held) = (phone.delegation(), phone.key_agreement(), phone.held_grants());
    let mut withdrawn = phone.revoked_grants();
    if phone.adopt_delegation(mx.engine().delegation().clone()).await.is_err() {
        let own = delegations.borrow().clone();
        mx.set_delegation(own).map_err(|e| err(&e))?;
    }
    if let Some(ka) = mx.engine().key_agreement().cloned() {
        if let Err(e) = phone.adopt_key_agreement(ka).await {
            tracing::warn!("messaging: the key agreement key held here: {e}");
        }
    }
    mx.engine_mut().note_grants(&held.borrow_and_update().clone());
    mx.engine_mut().note_revoked_grants(&withdrawn.borrow_and_update().clone());
    // M§5.7 (spec-gap 240): the contacts from before the messenger kept whom the user deals with
    let blocked = app.blocked();
    let contacts: Vec<String> = app.state().names.into_keys().filter(|did| !blocked.contains(did)).collect();
    mx.engine_mut().dealt_with(&contacts);
    app.set_messaging(|m| m.mailbox = Some(cfg.mailbox.0.clone()));
    // §7.4: every `hello` presents them, so that the mailbox ends what they revoke
    mx.engine_mut().set_revocations(crate::devices::revocations(&id.dir));
    let holds_key = id.controller.is_some();
    let (mut devices_due, mut devices_again) = (tokio::time::Instant::now(), DEVICES_AGAIN_S);
    if let Err(e) = mx.connect(&mut host).await {
        tracing::warn!("messaging: mailbox {}: {e}; redialling", cfg.mailbox.1);
        mx.lost_connection();
    }
    refresh(&host, mx.engine());
    let mut clock = tokio::time::interval(Duration::from_secs(1));
    let mut hint_due = tokio::time::Instant::now();
    // the hints of the coming days on their way to the mailbox, and what they say ([`schedule_sent`])
    let mut leaving = None;
    // the grants are looked over shortly after the start, when the mailbox is bound, then at the policy's pace
    let mut renew_due = tokio::time::Instant::now() + Duration::from_secs(app.inner.grants.check_s.min(20));
    hand_over(&mut mx, &mut host, &cfg.state_dir).await;
    loop {
        if host.bound {
            host.bound = false;
            on_bind(&mut mx, &mut host).await;
            // a mailbox that was not bound when waking was looked at gets its registration now (W§4.3)
            if let Some(w) = host.app.inner.wake.get() {
                let _ = w.send(crate::wake::Kick::Check);
            }
            hint_due = tokio::time::Instant::now();
            devices_due = hint_due;
        }
        if holds_key && tokio::time::Instant::now() >= devices_due && mx.connection().is_some() {
            // a device just added has its KeyPackages at the mailbox once it has started; one that is away stays so
            let done = crate::devices::tend(&mut mx, &mut host, &id.dir).await.unwrap_or_else(|e| {
                tracing::warn!("devices: {e}");
                false
            });
            devices_due = tokio::time::Instant::now() + Duration::from_secs(if done { DEVICES_CHECK_S } else { devices_again });
            devices_again = if done { DEVICES_AGAIN_S } else { (devices_again * 2).min(DEVICES_CHECK_S) };
        }
        // §8.1 rule 6: a hint is for an identity without a document; a `did:web`'s names its relay and its mailbox
        if tokio::time::Instant::now() >= hint_due && mx.connection().is_some() && !cfg.hints_nodes.is_empty()
            && identity.starts_with(dsip_core::did::DID_DSIP)
        {
            // §7.3, §7.4: what the hint's credential bundle says is the phone's, as it is now
            let delegation = delegations.borrow_and_update().clone();
            let ka = keys.borrow_and_update().as_ref().map(|k| k.delegation.clone());
            let ka = ka.as_ref();
            let issued = dsip_transport::now_s();
            let mut endpoints = dsip_transport::hints::endpoints(Some(&relay), Some((&cfg.mailbox.0, &cfg.mailbox.1)));
            // M§4.2: this identity takes voicemail (M§13), up to VOICEMAIL_MAX_S
            for e in endpoints.iter_mut().filter(|e| e.extra.get("service") == Some(&serde_json::json!("DSIPMailbox"))) {
                e.extra.insert("voicemail".into(), serde_json::json!({"max_duration_s": VOICEMAIL_MAX_S}));
            }
            // §19.4 (spec-gap 189): the hint says this identity takes profile cards, whether or not it sends its own
            // §7.4 "Presented alongside": and the revocations this device made
            let revoked = crate::devices::revocations(&id.dir);
            let hint = dsip_transport::hints::reachability_presenting(&identity, &id.device, &delegation, &endpoints, issued, HINT_TTL_S, ka,
                                                                       &[dsip_core::profile_card::PROFILE_CARD_EXT], &revoked);
            for (node, r) in hints.publish(&hint).await {
                tracing::info!("hint {issued} → {node}: {r:?}");
            }
            hint_due = tokio::time::Instant::now() + Duration::from_secs(HINT_REFRESH_S);
            // W§4.5: the hints of the days to come, left with the mailbox for while this device sleeps. Once a day,
            // and at once when what they would say has changed (W§4.5: before a hint naming other endpoints is out,
            // which the one above was; the mailbox's next scheduled hint is at least an hour away from its issue).
            if mx.mailbox_keeps_schedules() {
                let now = dsip_transport::now_s();
                let says = schedule_says(&identity, &id.device.did(), &delegation, ka, &serde_json::json!(endpoints));
                if schedule_due(&cfg.state_dir, &says, now) {
                    let until = [Some(&delegation), ka].into_iter().flatten().filter_map(expires_at).min().unwrap_or(now);
                    // the credential bundle the hints name goes to the mailbox with them (DHT Hints Profile §2.1)
                    let credentials = dsip_transport::hints::credentials_presenting(&identity, &id.device, &delegation, ka, &revoked);
                    let ahead = dsip_transport::hints::schedule(&identity, &id.device, &credentials, &endpoints, now, SCHEDULE_HINTS, until,
                                                                 &[dsip_core::profile_card::PROFILE_CARD_EXT]);
                    // some megabytes: a message of it each time round the loop, with everything else in between
                    leaving = Some((dsip_messenger::ScheduleUpload::new(&ahead, Some(&credentials)), says));
                }
            }
        }
        tokio::select! {
            req = rx.recv() => match req {
                Some(Req::Stop) | None => break,
                Some(Req::Devices { revocation }) => {
                    if let Some(r) = revocation {
                        // M§12.4: the mailbox ends its binding, its registration and its KeyPackages
                        let out = mx.engine_mut().revoke_device(*r, dsip_transport::now_s() as f64);
                        if let Err(e) = mx.handle(&mut host, vec![out]).await {
                            tracing::warn!("messaging: telling the mailbox of a removed device: {e}");
                        }
                        hint_due = tokio::time::Instant::now() + Duration::from_secs(1);
                    }
                    (devices_due, devices_again) = (tokio::time::Instant::now(), DEVICES_AGAIN_S);
                }
                Some(r) => request(&mut mx, &mut host, r).await,
            },
            Some(frame) = mx.recv() => mx.received(&mut host, frame).await,
            // the phone renewed its delegation, or was given its renewal (§7.4)
            Ok(()) = delegations.changed() => {
                let now = delegations.borrow().clone();
                if let Err(e) = mx.set_delegation(now) {
                    tracing::warn!("messaging: the renewed delegation: {e}");
                }
                hint_due = tokio::time::Instant::now() + Duration::from_secs(1);
            }
            // the identity's key agreement key was replaced (§7.3), here or on another device
            Ok(()) = keys.changed() => {
                let now = keys.borrow().clone();
                if let Some(ka) = now {
                    let out = mx.engine_mut().set_key_agreement(ka, dsip_transport::now_s() as f64);
                    if let Err(e) = mx.handle(&mut host, out).await {
                        tracing::warn!("messaging: the new key agreement key: {e}");
                    }
                    devices_due = tokio::time::Instant::now(); // it says which devices are to go (M§12.4)
                }
                hint_due = tokio::time::Instant::now() + Duration::from_secs(1);
            }
            // M§5.7: the grants the phone holds, listed at the mailbox
            Ok(()) = held.changed() => {
                let now = held.borrow_and_update().clone();
                mx.engine_mut().note_grants(&now);
            }
            // M§5.7 `revoked_grants`: those it withdrew, which the mailbox then admits nobody by (M§14.2)
            Ok(()) = withdrawn.changed() => {
                let now = withdrawn.borrow_and_update().clone();
                mx.engine_mut().note_revoked_grants(&now);
            }
            () = std::future::ready(()), if leaving.is_some() && mx.connection().is_some() => {
                let (mut upload, says) = leaving.take().expect("checked");
                match mx.hint_schedule_part(&mut host, &mut upload).await {
                    Ok(None) => leaving = Some((upload, says)),
                    Ok(Some(dsip_transport::wake::Answer::Accepted { .. })) => {
                        tracing::info!("hint schedule: the coming days' hints are left with the mailbox");
                        schedule_sent(&cfg.state_dir, &says, dsip_transport::now_s());
                    }
                    Ok(Some(other)) => tracing::warn!("hint schedule: the mailbox refused it: {other:?}"),
                    // begun anew when the mailbox is bound again: it was not noted as sent
                    Err(e) => tracing::warn!("hint schedule: {e}"),
                }
            }
            _ = clock.tick() => {
                if tokio::time::Instant::now() >= renew_due {
                    renew_due = tokio::time::Instant::now() + Duration::from_secs(app.inner.grants.check_s.max(1));
                    renew_grants(&mut mx, &mut host).await;
                }
                mx.tick(&mut host).await;
                if let Err(e) = mx.check_reconnect(&mut host).await {
                    tracing::warn!("messaging: {e}");
                }
                if let Err(e) = mx.retry_blobs(&host) {
                    tracing::warn!("messaging: {e}");
                }
            }
        }
        mx.settle(&mut host).await;
        if host.blocks_due {
            uphold_blocks(&mut mx, &mut host).await;
        }
        if host.keys_due && mx.connection().is_some() {
            host.keys_due = false;
            upload_key_packages(&mut mx, &mut host).await;
        }
        auto_accept(&mut mx, &mut host).await;
        reissue(&mut mx, &mut host).await;
        if let Err(e) = mx.save(&host) {
            tracing::warn!("messaging: saving: {e}");
        }
    }
    let _ = mx.save(&host);
    Ok(())
}

/// Leave fresh KeyPackages with the mailbox (M§5.5), for others to add this device with.
///
/// Impl: on every binding, and after each conversation joined: a device that stays bound would else run out, and its
/// last-resort one joins it once.
async fn upload_key_packages(mx: &mut Messenger<SqliteProvider>, host: &mut AppHost) {
    match mx.engine_mut().key_packages_frame(KEY_PACKAGES_PER_BIND, dsip_transport::now_s() as f64) {
        Ok(frame) => {
            if let Err(e) = mx.send_frame(host, &frame).await {
                tracing::warn!("messaging: KeyPackages: {e}");
            }
        }
        Err(e) => tracing::warn!("messaging: KeyPackages: {}", e.0),
    }
}

/// What every binding does: fresh KeyPackages (M§5.5), and a live sync (M§5.4); at a mailbox that enrols only by
/// admission code and does not serve this identity yet, nothing until a code is given ([`admit`]).
async fn on_bind(mx: &mut Messenger<SqliteProvider>, host: &mut AppHost) {
    if !admit(mx, host, None).await {
        return;
    }
    host.keys_due = false;
    upload_key_packages(mx, host).await;
    mx.settle(host).await;
    if let Err(e) = mx.sync(host, true).await {
        tracing::warn!("messaging: sync: {e}");
    }
}

async fn request(mx: &mut Messenger<SqliteProvider>, host: &mut AppHost, req: Req) {
    match req {
        Req::Introduce { to, purpose, reply } => {
            let _ = reply.send(introduce(mx, host, &to, &purpose).await.unwrap_or_else(Response::error));
        }
        Req::AcceptRequest { id, reply } => {
            let _ = reply.send(accept_request(mx, host, &id, true).await.unwrap_or_else(Response::error));
        }
        Req::DeclineRequest { id, reply } => {
            let r = if mx.engine_mut().forget_request(&id) { Response::Ok } else { Response::error(format!("no request {id}")) };
            refresh(host, mx.engine());
            let _ = reply.send(r);
        }
        Req::Message { to, text, reply } => {
            let body = json!({"kind": "text", "content_type": "text/plain", "text": text});
            let _ = reply.send(message(mx, host, &to, body).await.unwrap_or_else(Response::error));
        }
        Req::ShareContact { to, identity, name, reply } => {
            // M§8.2: `did`, and optionally the name it is shown by
            let mut body = json!({"kind": "contact", "did": identity});
            if let Some(n) = name.filter(|n| !n.trim().is_empty()) {
                body["display_name"] = json!(n);
            }
            let r = if identity.starts_with("did:") { message(mx, host, &to, body).await } else { Err("not an identity".into()) };
            let _ = reply.send(r.unwrap_or_else(Response::error));
        }
        Req::SendFile { to, path, name, reply } => {
            let _ = reply.send(send_file(mx, host, &to, &path, name).await.unwrap_or_else(Response::error));
        }
        Req::SendAudio { to, path, purpose, session, reply } => {
            let _ = reply.send(send_audio(mx, host, &to, &path, &purpose, session).await.unwrap_or_else(Response::error));
        }
        Req::VoicemailOffer { to, reason, reply } => {
            let _ = reply.send(voicemail_offer(mx, host, &to, &reason).await);
        }
        Req::Thread { conversation, reply } => {
            let engine = mx.engine();
            let parts = chat::parts(&host.app, &engine.conversations(dsip_transport::now_s() as f64), &conversation);
            let mut statuses: std::collections::BTreeMap<String, String> = parts.iter().flat_map(|g| statuses(engine, g, &host.me)).collect();
            let shown = chat::listed_as(engine, &host.app, &conversation);
            let messages = chat::thread(engine, &parts)
                .iter()
                .map(|(group, m)| {
                    let mut m = MessageView::of(group, &m["object"], &host.me, &host.media);
                    m.status = statuses.remove(&m.id);
                    let mut m = host.with_waits(m);
                    m.conversation = shown.clone();
                    m
                })
                .collect();
            let _ = reply.send(Response::Thread { messages });
        }
        Req::Read { conversation, through, reply } => {
            let now = dsip_transport::now_s() as f64;
            let parts = chat::parts(&host.app, &mx.engine().conversations(now), &conversation);
            let messages = chat::thread(mx.engine(), &parts);
            let id_of = |m: &Value| m["object"]["id"].as_str().map(String::from);
            // what was read: everything, or up to `through`, wherever in the chat it is
            let end = match &through {
                Some(id) => messages.iter().position(|(_, m)| id_of(m).as_ref() == Some(id)).map_or(0, |i| i + 1),
                None => messages.len(),
            };
            // M§10.3: only what the hub has numbered can be read through
            let mut last: std::collections::BTreeMap<String, String> = Default::default();
            for (group, m) in messages[..end].iter().filter(|(_, m)| m["seq"].is_i64()) {
                last.extend(id_of(m).map(|id| (group.clone(), id)));
            }
            let mut r = Ok(());
            for (group, id) in last {
                // of an earlier conversation only what is news: nobody else may be there to be told
                if group != conversation && mx.engine().unread(&group) == 0 {
                    continue;
                }
                let out = mx.engine_mut().read_through(&group, &id, now);
                r = r.and(mx.handle(host, out).await.and_then(|()| mx.save(host)).map_err(|e| e.to_string()));
            }
            refresh(host, mx.engine());
            let _ = reply.send(r.map(|()| Response::Ok).unwrap_or_else(Response::error));
        }
        Req::FetchFile { conversation, id, reply } => {
            let parts = chat::parts(&host.app, &mx.engine().conversations(dsip_transport::now_s() as f64), &conversation);
            let place = parts.iter().map(|g| AppHost::place(g, &id)).find(|p| host.waits.contains_key(p) || host.asked.contains_key(p))
                .unwrap_or_else(|| AppHost::place(&conversation, &id));
            let r = match host.waits.remove(&place) {
                Some(w) => {
                    mx.fetch_blob(&w.group, &w.sender, &w.object, &w.blobs);
                    host.asked.insert(place, w);
                    Response::Ok
                }
                None if host.asked.contains_key(&place) => Response::Ok,
                None => Response::error("no attachment of that message waits"),
            };
            let _ = reply.send(r);
        }
        Req::CreateGroup { members, reply } => {
            let _ = reply.send(create_group(mx, host, &members).await.unwrap_or_else(Response::error));
        }
        Req::AddMember { conversation, identity, reply } => {
            let _ = reply.send(add_member(mx, host, &conversation, &identity).await.unwrap_or_else(Response::error));
        }
        Req::RemoveMember { conversation, identity, reply } => {
            let now = dsip_transport::now_s() as f64;
            let r = match mx.engine_mut().remove_member(&conversation, &identity, now) {
                Ok(frame) => commit(mx, host, &frame).await,
                Err(e) => Err(e.0),
            };
            let _ = reply.send(r.map(|()| Response::Ok).unwrap_or_else(Response::error));
        }
        Req::Reconnect => {
            mx.reconnect_now();
            if let Err(e) = mx.check_reconnect(host).await {
                tracing::warn!("messaging: {e}");
            }
        }
        Req::Leave { conversation, reply } => {
            let now = dsip_transport::now_s() as f64;
            let r = match mx.engine_mut().leave(&conversation, now) {
                Ok(out) => mx.handle(host, out).await.map_err(|e| e.to_string()),
                Err(e) => Err(e.0),
            };
            refresh(host, mx.engine());
            let _ = reply.send(r.map(|()| Response::Ok).unwrap_or_else(Response::error));
        }
        Req::Forget { conversation, id: Some(id), reply } => {
            // with its attachment's file: a message deleted is not to be found in the media folder
            let mut r = Response::error(format!("no message {id} in {conversation}"));
            for group in chat::parts(&host.app, &mx.engine().conversations(dsip_transport::now_s() as f64), &conversation) {
                match mx.forget_message(host, &group, &id) {
                    Ok(true) => r = Response::Ok,
                    Ok(false) => continue,
                    Err(e) => r = Response::error(e.to_string()),
                }
                break;
            }
            refresh(host, mx.engine());
            let _ = reply.send(r);
        }
        Req::Forget { conversation, id: None, reply } => {
            let now = dsip_transport::now_s() as f64;
            let convs = mx.engine().conversations(now);
            let kind = convs.iter().find(|c| c.group == conversation).map(|c| c.kind.clone());
            let kept = host.app.kept_blocked(&conversation);
            // the whole chat; of someone blocked, the one conversation asked for
            let parts = if kept { [conversation.clone()].into() } else { chat::parts(&host.app, &convs, &conversation) };
            let mut r = match kind.as_deref() {
                // left on blocking someone, its messages kept until now
                None if kept || parts.iter().any(|g| host.app.former().contains_key(g)) => Ok(()),
                None => Err(format!("no conversation {conversation}")),
                Some("group") => match mx.engine_mut().leave(&conversation, now) {
                    Ok(out) => mx.handle(host, out).await.map_err(|e| e.to_string()),
                    Err(e) => Err(e.0),
                },
                Some(_) => Ok(()),
            };
            for group in &parts {
                if r.is_ok() {
                    r = mx.forget_thread(host, group).map(|_| ()).map_err(|e| e.to_string());
                }
                if r.is_ok() {
                    if convs.iter().any(|c| c.group == *group && c.kind == "direct") {
                        host.app.hide(group, true);
                    }
                    host.app.set_former(group, None);
                }
            }
            if r.is_ok() && kept {
                host.app.forgot_blocked(&conversation);
            }
            refresh(host, mx.engine());
            let _ = reply.send(r.map(|()| Response::Ok).unwrap_or_else(Response::error));
        }
        Req::Deliver { to, grant } => {
            // P§12.5: new presence keys; kept until it is at their mailbox, as a renewal is
            let _ = deliver(mx, host, &to, &grant).await;
        }
        Req::Withdraw { identity } => {
            if let Err(e) = mx.withdraw_grants_to(host, &identity) {
                tracing::warn!("messaging: {e}");
            }
        }
        Req::Blocks => uphold_blocks(mx, host).await,
        Req::SendCards => send_cards(mx, host).await,
        Req::ShareAgain { identity, reply } => {
            let _ = reply.send(share_again(mx, host, &identity).await.unwrap_or_else(Response::error));
        }
        Req::Wake { ask, reply } => {
            let r = match ask {
                Some(a) => crate::wake::at_mailbox(mx, host, a).await,
                None => {
                    if let Err(e) = mx.wake_remove(host).await {
                        tracing::info!("waking: ending the mailbox's registration: {e}");
                    }
                    (crate::Registration::status("removed"), None)
                }
            };
            let _ = reply.send(r);
        }
        Req::Admit { code, reply } => {
            let r = if mx.connection().is_none() {
                Response::error("not connected to the mailbox")
            } else if admit(mx, host, Some(&code)).await {
                on_bind(mx, host).await;
                Response::Ok
            } else {
                let why = host.app.state().messaging.admission.unwrap_or_default();
                Response::error(match why.as_str() {
                    "refused" => "the mailbox did not accept that code: check it, or ask for a new one",
                    "rate-limited" => "too many codes tried: try again in a few minutes",
                    "full" => "the mailbox is full",
                    _ => "the mailbox did not answer",
                })
            };
            let _ = reply.send(r);
        }
        // both are the loop's own
        Req::Stop | Req::Devices { .. } => {}
    }
}

/// Whether the mailbox serves this identity, where its `hello` says it enrols only by admission code (M§4.1, M§4.3,
/// spec-gap 185): a `mailbox-config`, with `code` when given, answered `accepted` once it does. The state says why
/// not, for the screen to ask for a code ([`crate::state::Messaging::admission`]). Elsewhere no question is asked
/// (§11.4: `admission` goes only to a mailbox that says it takes one) and the answer is yes.
async fn admit(mx: &mut Messenger<SqliteProvider>, host: &mut AppHost, code: Option<&str>) -> bool {
    let by_code = mx.connection().is_some_and(|c| c.relay.capabilities["mailbox"]["enrolment"] == "admission");
    if !by_code {
        host.app.set_messaging(|m| m.admission = None);
        return true;
    }
    let mut fields = json!({"subject": host.me});
    if let Some(c) = code {
        fields["admission"] = json!(c);
    }
    let now = dsip_transport::now_s();
    let frame = dsip_messaging::wire::message(&host.device, "mailbox-config", &host.mailbox, now, dsip_messaging::wire::TTL_S, fields).frame();
    let why = match mx.request(host, &frame).await {
        Ok(a) if a["type"] == "accepted" => None,
        Ok(a) => Some(match a["reason"].as_str().unwrap_or_default() {
            "mailbox.admission-required" => "required",
            "mailbox.admission-refused" => "refused",
            "policy.rate-limited" => "rate-limited",
            "mailbox.not-served" => "full",
            other => {
                tracing::warn!("messaging: the mailbox answered the admission {other}");
                "refused"
            }
        }),
        Err(e) => {
            tracing::warn!("messaging: asking the mailbox whether it serves us: {e}");
            return false;
        }
    };
    match why {
        None => {
            if code.is_some() {
                tracing::info!("messaging: enrolled at mailbox {} by admission code", host.mailbox);
            }
            host.app.set_messaging(|m| m.admission = None);
            true
        }
        Some(w) => {
            tracing::info!("messaging: mailbox {} does not serve us yet: {w}", host.mailbox);
            host.app.set_messaging(|m| m.admission = Some(w.to_string()));
            false
        }
    }
}

/// Whether this identity's card goes with an introduction or a grant (§19.4), as dsip-rs's rule says: the user's
/// standing choice, the other party known to take cards (`listed`), and for an introduction of `size` encoded bytes
/// a mailbox whose `hello` takes that much (`service_max`, its `introduction_max_bytes`).
fn card_goes(sharing: bool, listed: bool, carrier: &str, service_max: &Value, size: usize) -> bool {
    let ext = dsip_core::profile_card::PROFILE_CARD_EXT;
    let verdict = dsip_messaging::first_contact::profile_card_send(&json!({
        "sharing": sharing, "peer": {"listed": if listed { json!([ext]) } else { json!([]) }}, "carrier": carrier,
        "service_introduction_max_bytes": service_max, "encoded_size": size}));
    if sharing && verdict["card"] != true {
        tracing::info!("the profile card does not go with this {carrier}: {}", verdict["why"]);
    }
    verdict["card"] == true
}

/// Whether `identity` is known to take profile cards (§19.4 "Who may be sent one"): it listed the extension on an
/// introduction waiting here or on the grant held from it, or its document or its verified hint lists it.
async fn takes_cards(mx: &mut Messenger<SqliteProvider>, identity: &str) -> bool {
    let asked = mx.engine().requests().iter().any(|(_, p)| p["from"] == identity && p["profile_cards"] == true);
    let granted = mx.engine().grant_held(identity)
        .and_then(|g| dsip_core::b64::decode(g.split('.').nth(1)?))
        .and_then(|p| serde_json::from_slice::<Value>(&p).ok())
        .is_some_and(|p| dsip_core::profile_card::lists_profile_card(&p));
    asked || granted || mx.peer_lists(identity, dsip_core::profile_card::PROFILE_CARD_EXT).await
}

/// M§14.1: ask `to` for permission to message, the purpose sealed to its key agreement key, and with it this
/// identity's profile card when the user shares it with introductions and `to` takes one (§19.4).
async fn introduce(mx: &mut Messenger<SqliteProvider>, host: &mut AppHost, to: &str, purpose: &str) -> Result<Response, String> {
    let now = dsip_transport::now_s() as f64;
    // its mailbox first: its hint says whether it takes a card, its mailbox's hello how large an introduction
    let mut conn = mx.peer_connect(to).await.map_err(|e| e.to_string())?;
    let did = conn.relay.did.clone();
    let service_max = conn.relay.capabilities["introduction_max_bytes"].clone();
    let sharing = host.app.state().profile.with_introductions;
    let listed = sharing && takes_cards(mx, to).await;
    let card = card_goes(sharing, listed, "introduction", &service_max, 0).then(|| host.app.my_card()).flatten();
    let mut r = mx.engine_mut().introduce_with_card(to, purpose, false, card.as_ref(), now).map_err(|e| e.0)?;
    if card.is_some() && !card_goes(sharing, listed, "introduction", &service_max, r.envelope.len()) {
        // §19.4: a sender that may not send its card sends the introduction without it
        r = mx.engine_mut().introduce(to, purpose, false, now).map_err(|e| e.0)?;
    }
    // spec-gap 81: tell our own mailbox first, so the grant that answers is not rate-limited there (best effort)
    if let Err(e) = mx.send_frame(host, &r.send).await {
        tracing::warn!("introduction {} not announced to our own mailbox: {e}", r.id);
    }
    let frame = mx.engine_mut().first_contact_frame(&did, "introduction", to, &r.envelope, now);
    let answer = dsip_messenger::peer_exchange(&mut conn, &frame).await.map_err(|e| e.to_string())?;
    match answer["type"].as_str() {
        Some("accepted") => Ok(Response::Ok),
        _ => Err(format!("introduction refused: {} (retry after {})", answer["reason"], answer["retry_after"])),
    }
}

/// M§14.1: answer request `id` with a grant, deposited at the requester's mailbox. With `back`, and unless the
/// requester granted us already or was introduced to by us, introduce ourselves to it in turn ([`INTRODUCED_BACK`]):
/// its app accepts that by itself ([`auto_accept`]), so each side can call, message and follow the other.
///
/// A grant is one way (§19.4): the app takes accepting to mean both ways, as people expect of accepting a contact.
async fn accept_request(mx: &mut Messenger<SqliteProvider>, host: &mut AppHost, id: &str, back: bool) -> Result<Response, String> {
    let now = dsip_transport::now_s();
    let asked = mx.engine().requests().get(id).cloned().ok_or_else(|| format!("no request {id}"))?;
    let requester = asked["from"].as_str().map(String::from).ok_or_else(|| format!("no request {id}"))?;
    // §19.4: our card goes on the grant by the user's choice, when the introduction listed the extension
    let profile = card_goes(host.app.state().profile.with_grants, asked["profile_cards"] == true, "grant", &Value::Null, 0)
        .then(|| host.app.my_card())
        .flatten();
    let request = dsip_phone::GrantRequest {
        profile,
        introduction: id.to_string(),
        requester: requester.clone(),
        scope: GRANT_SCOPE.iter().map(|s| s.to_string()).collect(),
        valid_until: now + host.app.inner.grants.valid_s,
    };
    // §7.2, §7.3: what the grant seals for the requester (our card, the presence keys) goes to the key agreement key
    // its identity delegated, which each of its devices holds, else to its key record's own, which only the device
    // with its identity key opens. The phone must hold them: a did:dsip's key records and key agreement delegation are
    // in its hint's bundle (DHT Hints Profile §5), where its mailbox is found for the grant's delivery below; a
    // did:web's keys are in its document.
    hold_keys_of(host, &requester, now).await;
    let grant = host.app.inner.phone.grant_request(request).await.map_err(|e| e.to_string())?.ok_or("the phone issued no grant")?;
    // Impl: one kept because their mailbox is away has been given all the same: it goes by itself once it is back
    deliver(mx, host, &requester, &grant).await?;
    // §19.4 "Keeping it": the introduction's card stays with the contact
    if let Some(card) = asked.get("profile").filter(|c| c.is_object()) {
        host.app.keep_card(&requester, card, None);
    }
    mx.engine_mut().forget_request(id);
    refresh(host, mx.engine());
    follow_back(mx.engine(), host, &requester).await;
    let asked_already = host.app.state().messaging.introduced.iter().any(|i| i.to == requester);
    if back && mx.engine().grant_held(&requester).is_none() && !asked_already {
        match introduce(mx, host, &requester, INTRODUCED_BACK).await {
            Ok(_) => {
                let name = host.app.state().names.get(&requester).cloned();
                host.app.record_introduced(requester, name, INTRODUCED_BACK.into());
            }
            Err(e) => tracing::warn!("introducing ourselves back to {requester}: {e}"),
        }
    }
    Ok(Response::Ok)
}

/// Accept, by itself, a request from an identity this one introduced itself to: it asked first, so it wants to hear
/// from them (the other side of [`accept_request`]'s introduction back). Each request is tried once; it becomes a
/// contact as an accepted one does.
async fn auto_accept(mx: &mut Messenger<SqliteProvider>, host: &mut AppHost) {
    let asked: std::collections::BTreeSet<String> = host.app.state().messaging.introduced.into_iter().map(|i| i.to).collect();
    let due: Vec<(String, String, Option<String>)> = mx
        .engine()
        .requests()
        .iter()
        .filter_map(|(id, p)| {
            let from = p["from"].as_str()?;
            (asked.contains(from) && !host.auto_tried.contains(id))
                .then(|| (id.clone(), from.to_string(), p["identity"]["display_name"].as_str().map(String::from)))
        })
        .collect();
    for (id, from, name) in due {
        host.auto_tried.insert(id.clone());
        match accept_request(mx, host, &id, false).await {
            Ok(_) => {
                tracing::info!("accepted {from}'s introduction by itself: we introduced ourselves to them");
                host.app.add_contact(&from, name.as_deref());
            }
            Err(e) => tracing::warn!("accepting {from}'s introduction by itself: {e}"),
        }
    }
}

/// Carry out this device's block list: the engine is told it (nothing is answered of the device's own accord, the mailbox
/// drops them as contacts), what they still hold of ours is withdrawn, their requests are forgotten, and the direct
/// conversations with them are left. Whatever cannot be done now is done when the mailbox is bound.
///
/// Spec: M§14.3, M§5.7 (`dropped_contacts`), M§7.3 "Leaving".
async fn uphold_blocks(mx: &mut Messenger<SqliteProvider>, host: &mut AppHost) {
    host.blocks_due = false;
    let blocked = host.app.blocked();
    mx.engine_mut().set_blocked(&blocked.iter().cloned().collect::<Vec<_>>());
    if !blocked.is_empty() {
        host.app.uphold_blocks().await;
        for (group, id) in std::mem::take(&mut host.unwanted) {
            if let Err(e) = mx.forget_message(host, &group, &id) {
                tracing::warn!("deleting a message of someone blocked: {e}");
            }
        }
        let asked: Vec<String> = mx.engine().requests().iter()
            .filter(|(_, p)| p["from"].as_str().is_some_and(|f| blocked.contains(f))).map(|(id, _)| id.clone()).collect();
        for id in asked {
            mx.engine_mut().forget_request(&id);
        }
        let now = dsip_transport::now_s() as f64;
        let theirs: Vec<(String, String)> = mx.engine().conversations(now).into_iter()
            .filter_map(|c| blocked_peer(&c, &blocked).map(|who| (c.group, who))).collect();
        // its proposals go out once: not before there is a mailbox to take them
        if !theirs.is_empty() && mx.connection().is_none() {
            host.blocks_due = true;
        } else {
            for (group, who) in theirs {
                host.closing.insert(group.clone());
                let left = match mx.engine_mut().leave(&group, now) {
                    Ok(out) => mx.handle(host, out).await.map_err(|e| e.to_string()),
                    Err(e) => Err(e.0),
                };
                match left {
                    Ok(()) => host.app.left_blocked(&who, &group),
                    Err(e) => {
                        host.closing.remove(&group);
                        tracing::warn!("leaving the conversation with {who}, who is blocked: {e}");
                    }
                }
            }
        }
    }
    refresh(host, mx.engine());
}

/// `identity`'s KeyPackages from its mailbox (M§5.5), fetched with the grant we hold from it (M§14.2), its devices
/// noted.
async fn key_packages(mx: &mut Messenger<SqliteProvider>, host: &mut AppHost, identity: &str, now: f64) -> Result<Value, String> {
    let answer = mx.fetch_key_packages(host, identity, None).await.map_err(|e| format!("{identity}: {e}"))?;
    mx.engine_mut().key_package_devices(identity, &answer, now).map_err(|e| e.0)?;
    Ok(answer)
}

/// The KeyPackages of this identity's other devices, for a new conversation (M§7.2, M§7.3); none when it has none, as
/// far as this device knows: with the first, the personal group is made ([`crate::devices`]).
async fn own_packages(mx: &mut Messenger<SqliteProvider>, host: &mut AppHost) -> Option<Value> {
    mx.engine().personal()?;
    let me = host.me.clone();
    mx.fetch_key_packages(host, &me, None).await.map_err(|e| tracing::info!("our own devices: none added to the conversation ({e})")).ok()
}

/// M§7.3: a group conversation with `members`, hubbed at our mailbox, with our own other devices; every add in one
/// commit, sent once the hub holds the group.
async fn create_group(mx: &mut Messenger<SqliteProvider>, host: &mut AppHost, members: &[String]) -> Result<Response, String> {
    let now = dsip_transport::now_s() as f64;
    let me = host.me.clone();
    let mut targets = std::collections::BTreeMap::new();
    for m in members.iter().filter(|m| **m != me) {
        let answer = key_packages(mx, host, m, now).await?;
        targets.insert(m.clone(), answer);
    }
    let own = own_packages(mx, host).await;
    let before: std::collections::HashSet<String> = mx.engine().conversations(now).into_iter().map(|c| c.group).collect();
    let frames = mx.engine_mut().create_group(&targets, own.as_ref(), now).map_err(|e| e.0)?;
    let gid = mx.engine().conversations(now).into_iter().map(|c| c.group).find(|g| !before.contains(g)).ok_or("no group created")?;
    mx.save(host).map_err(|e| e.to_string())?;
    mx.send_frames(host, &frames).await.map_err(|e| e.to_string())?;
    mx.settle(host).await;
    refresh(host, mx.engine());
    Ok(Response::Conversation { conversation: gid })
}

/// M§7.3: add `identity`'s devices to the group conversation `gid` (any member may, holding its grant, M§14.2).
async fn add_member(mx: &mut Messenger<SqliteProvider>, host: &mut AppHost, gid: &str, identity: &str) -> Result<Response, String> {
    let now = dsip_transport::now_s() as f64;
    let answer = key_packages(mx, host, identity, now).await?;
    let frame = mx.engine_mut().add_member(gid, identity, &answer, now).map_err(|e| e.0)?;
    commit(mx, host, &frame).await?;
    Ok(Response::Ok)
}

/// Send a commit to the conversation's hub, durably first (M§9.2), and take what follows.
pub(crate) async fn commit(mx: &mut Messenger<SqliteProvider>, host: &mut AppHost, frame: &str) -> Result<(), String> {
    mx.save(host).map_err(|e| e.to_string())?;
    mx.send_frame(host, frame).await.map_err(|e| e.to_string())?;
    mx.settle(host).await;
    refresh(host, mx.engine());
    Ok(())
}

/// Give the phone what a grant's sealed parts for `identity` go to (§7.2, §7.3): the key records and the key
/// agreement delegation in the credential bundle of its hint (DHT Hints Profile §5). A `did:web`'s keys are in its
/// document.
async fn hold_keys_of(host: &AppHost, identity: &str, now: i64) {
    if !identity.starts_with(dsip_core::did::DID_DSIP) {
        return;
    }
    match host.hints.lookup(identity, &dsip_core::did::StaticResolver::default(), now).await {
        Some(hint) => {
            host.app.inner.phone.hold_key_records(hint.keys.clone());
            if let Some(credential) = hint.key_agreement.clone() {
                host.app.inner.phone.hold_key_agreement(credential);
            }
        }
        None => tracing::info!("no verified hint for {identity}: its grant carries nothing sealed"),
    }
}

/// Where versions before 0.12.0 kept the grants not yet deposited at their grantee's mailbox, in the messaging state:
/// `[{"to", "grant"}]`. The messenger keeps them now ([`hand_over`]).
const UNDELIVERED_FILE: &str = "grants-undelivered.json";

/// §19.4 "Granting again after a revocation" (spec-gap 216): give `identity`, whose grant this device withdrew, a
/// grant again, of what an accepted request is granted and for as long, and deposit it at its mailbox (M§14.1). It
/// follows the withdrawn grant, which `identity` still holds, so nobody introduces themselves. The grant carries
/// this identity's card when the user shares it with the requests they accept and `identity` takes one.
///
/// Impl: the grant is made once and admits here from then on; one that could not be deposited is kept and tried
/// again like a renewal ([`deliver`]), and the command has still succeeded.
async fn share_again(mx: &mut Messenger<SqliteProvider>, host: &mut AppHost, identity: &str) -> Result<Response, String> {
    let now = dsip_transport::now_s();
    hold_keys_of(host, identity, now).await;
    let profile = if host.app.state().profile.with_grants && takes_cards(mx, identity).await { host.app.my_card() } else { None };
    let again = dsip_phone::GrantAgain {
        identity: identity.to_string(),
        scope: GRANT_SCOPE.iter().map(|s| s.to_string()).collect(),
        valid_until: now + host.app.inner.grants.valid_s,
        profile,
    };
    let grant = host.app.inner.phone.grant_again(again).await.map_err(|e| e.to_string())?
        .ok_or_else(|| format!("nothing withdrawn from {identity} can be given again: they introduce themselves again"))?;
    let _ = deliver(mx, host, identity, &grant).await;
    follow_back(mx.engine(), host, identity).await;
    Ok(Response::Ok)
}

/// Follow `identity`, given a grant, when it gave us one that admits us to its presence (P§6). Its app follows us on
/// receiving ours; it sends no other for that, so one no longer followed (it was blocked) would not be again.
async fn follow_back(engine: &Engine<SqliteProvider>, host: &AppHost, identity: &str) {
    let Some(grant) = engine.grant_held(identity) else { return };
    match host.app.inner.phone.hold_grant(grant).await {
        Ok(true) => host.app.follow(identity).await,
        Ok(false) => {}
        Err(e) => tracing::warn!("holding the grant from {identity}: {e}"),
    }
}

/// A grant in [`UNDELIVERED_FILE`].
#[derive(Debug, Clone, serde::Deserialize)]
struct Undelivered {
    to: String,
    grant: String,
}

/// §19.4 "Renewing a grant" (spec-gap 213): renew each live grant this device issued that ends within
/// [`GrantPolicy::renew_s`](crate::GrantPolicy), for [`GrantPolicy::valid_s`](crate::GrantPolicy) from now, and
/// deposit the renewals at their grantees' mailboxes (M§14.1). Nothing is revoked: a contact's calls, messages and
/// watch go on. The renewal carries this identity's card when the user shares it with the requests they accept and
/// the grantee takes one, so the card the grantee keeps lasts as long as the grant.
///
/// Impl: a renewal is made once and admits here from then on, whether or not its grantee has it (§19.4: an invite
/// needs no `grant` reference); the grantee needs it to go on watching. One that could not be deposited (its mailbox
/// away, or its limit met) is kept by the messenger and tried again ([`deliver`]).
async fn renew_grants(mx: &mut Messenger<SqliteProvider>, host: &mut AppHost) {
    let now = dsip_transport::now_s();
    let policy = host.app.inner.grants;
    match host.app.inner.phone.grants_until().await {
        Ok(issued) => {
            for (identity, until) in issued.into_iter().filter(|(_, until)| until - now < policy.renew_s) {
                tracing::info!("the grant to {identity} ends in {} s: renewed for {} s", until - now, policy.valid_s);
                renew_to(mx, host, &identity, now).await;
            }
        }
        Err(e) => tracing::warn!("the grants not looked over: {e}"),
    }
}

/// Renew the live grants to `identity`, and deposit the renewals.
async fn renew_to(mx: &mut Messenger<SqliteProvider>, host: &mut AppHost, identity: &str, now: i64) {
    hold_keys_of(host, identity, now).await;
    let card = if host.app.state().profile.with_grants && takes_cards(mx, identity).await { host.app.my_card() } else { None };
    match host.app.inner.phone.renew_grants_to(identity, now + host.app.inner.grants.valid_s, card).await {
        Ok(grants) => {
            for grant in grants {
                let _ = deliver(mx, host, identity, &grant).await;
            }
        }
        Err(e) => tracing::warn!("renewing the grant to {identity}: {e}"),
    }
}

/// The grants a version before 0.12.0 left waiting in `dir`, given to the messenger, which deposits them and tries
/// again itself; the file goes once it holds them.
async fn hand_over(mx: &mut Messenger<SqliteProvider>, host: &mut AppHost, dir: &std::path::Path) {
    let file = dir.join(UNDELIVERED_FILE);
    let Ok(text) = std::fs::read(&file) else { return };
    let now = dsip_transport::now_s();
    let waiting: Vec<Undelivered> = serde_json::from_slice(&text).unwrap_or_default();
    for u in waiting.into_iter().filter(|u| crate::profile::grant_until(&u.grant).is_some_and(|until| until > now)) {
        let _ = deliver(mx, host, &u.to, &u.grant).await;
    }
    let _ = std::fs::remove_file(&file);
}

/// Deposit `grant` at `to`'s mailbox (M§14.1). Whether it is there: one the mailbox could not be reached for, or could
/// not store, is kept by the messenger and deposited again (M§9.3), [`Output::GrantDelivered`] saying when.
async fn deliver(mx: &mut Messenger<SqliteProvider>, host: &AppHost, to: &str, grant: &str) -> Result<bool, String> {
    match mx.deposit_grant(host, to, grant).await {
        Ok(true) => {
            tracing::info!("a grant for {to} is at its mailbox");
            host.app.inner.phone.grant_delivered(grant);
            Ok(true)
        }
        Ok(false) => {
            tracing::info!("a grant for {to} is not at its mailbox yet: kept, and tried again");
            Ok(false)
        }
        Err(e) => {
            tracing::warn!("a grant for {to}: {e}");
            Err(e.to_string())
        }
    }
}

/// Issue again the grants the messenger could not deliver before they ended (M§9.3, spec-gap 241), to the identities
/// that still hold a live one of ours.
async fn reissue(mx: &mut Messenger<SqliteProvider>, host: &mut AppHost) {
    for identity in std::mem::take(&mut host.undelivered) {
        if !host.app.inner.phone.granted().await.unwrap_or_default().contains(&identity) {
            continue;
        }
        let now = dsip_transport::now_s();
        renew_to(mx, host, &identity, now).await;
    }
}

/// §19.4 "A changed card": this identity's card, as it is now, to every identity that holds a live grant from this
/// device, while the user shares it with the requests they accept.
///
/// It goes in the direct conversation with them when there is one (M§8.6, spec-gap 193): a message like any other,
/// which their mailbox does not count as a stranger's. Without one it goes on a grant that follows the one they
/// hold, permitting the same, deposited at their mailbox (spec-gap 192), and only to an identity that takes cards;
/// nothing is revoked, so those who follow this identity's presence go on doing so. A mailbox limits such deposits
/// (5 an hour from one sender at the reference mailbox).
///
/// Impl: no conversation is made for a card: an empty one would appear in both parties' lists. A grant that could not
/// be deposited (the mailbox away, or its limit met) is kept and tried again ([`deliver`]).
async fn send_cards(mx: &mut Messenger<SqliteProvider>, host: &mut AppHost) {
    if !host.app.state().profile.with_grants {
        return;
    }
    let Some(card) = host.app.my_card() else { return };
    let granted = match host.app.inner.phone.granted().await {
        Ok(g) => g,
        Err(e) => return tracing::warn!("the card not sent: {e}"),
    };
    for identity in granted {
        match mx.engine_mut().send_card(&identity, &card, dsip_transport::now_s() as f64) {
            Ok(Some(frame)) => {
                // M§9.2: pending, durably, before it goes out
                if let Err(e) = mx.save(host) {
                    tracing::warn!("the card for {identity}: {e}");
                }
                if !frame.is_empty() {
                    if let Err(e) = mx.send_frame(host, &frame).await {
                        tracing::warn!("the card for {identity} not sent in its conversation yet: {e}");
                    }
                }
                continue;
            }
            Ok(None) => {}
            Err(e) => {
                tracing::warn!("the card for {identity}: {}", e.0);
                continue;
            }
        }
        // §19.4 "Who may be sent one": a receiver without the extension refuses a grant that carries a card
        if !takes_cards(mx, &identity).await {
            continue;
        }
        match host.app.inner.phone.send_card(&identity, card.clone()).await {
            Ok(grants) => {
                for grant in grants {
                    let _ = deliver(mx, host, &identity, &grant).await;
                }
            }
            Err(e) => tracing::warn!("the card for {identity}: {e}"),
        }
    }
}

/// Send `text` to `to`: a conversation's group id, or an identity — its direct conversation, created when there is
/// none (M§7.2, presenting the grant it sent, M§14.2).
/// The conversation `to` names (its group id, its conversation id, or the peer of a direct one; a direct one is its
/// peer's, [`chat`]), made as a direct
/// conversation with that identity when there is none yet (M§7.2); refused when a recorder in it is not accepted
/// (C§5).
///
/// Impl: the other one of a direct conversation may have left it (M§7.3; they blocked this identity, M§14.3): what is
/// written there would reach nobody. They are added back first, by a grant they gave since; without one it is not sent:
/// the one held before they left says nothing of what they want now.
async fn conversation_for(mx: &mut Messenger<SqliteProvider>, host: &mut AppHost, to: &str, now: f64)
                          -> Result<dsip_messaging_device::Conversation, String> {
    let convs = mx.engine().conversations(now);
    let named = convs.iter().find(|c| c.group == to || c.conversation == to);
    // any conversation of a chat names the person: it goes to the one they are in
    let who = chat::peer_of(&host.app, &convs, named.map_or(to, |c| c.group.as_str()));
    let to = who.as_deref().unwrap_or(to);
    let group = match named.filter(|_| who.is_none()).or_else(|| direct_with(&convs, to)) {
        Some(c) if gone_from(c).is_some() => {
            let (group, peer) = (c.group.clone(), gone_from(c).expect("checked"));
            if left_for_good(mx.engine(), host, &convs, &peer) {
                return Err("they left this conversation: introduce yourself to write to them again".into());
            }
            add_member(mx, host, &group, &peer).await?;
            mx.settle(host).await;
            host.left.remove(&group);
            group
        }
        Some(c) => c.group.clone(),
        None => {
            // before their KeyPackages are asked for: each one asked for is used up
            if host.app.former().iter().any(|(group, p)| p == to && host.closing.contains(group)) {
                return Err(NOT_CLOSED.into());
            }
            let answer = mx.fetch_key_packages(host, to, None).await.map_err(|e| e.to_string())?;
            mx.engine_mut().key_package_devices(to, &answer, now).map_err(|e| e.0)?;
            let own = own_packages(mx, host).await;
            // M§7.3 "Leaving": one being left is there until the other one's device commits it, and is no longer listed
            let leaving = host.app.former().values().any(|p| p == to);
            let frames = mx.engine_mut().create_direct(to, &answer, own.as_ref(), now).map_err(|e| match leaving && e.0.contains(" exists: ") {
                true => NOT_CLOSED.into(),
                false => e.0,
            })?;
            let gid = frames
                .first()
                .and_then(|f| dsip_core::envelope::Envelope::from_frame(f).ok())
                .and_then(|e| dsip_messaging::wire::payload_of(&e))
                .and_then(|p| p["groups"][0]["group"].as_str().map(String::from))
                .ok_or("no group created")?;
            mx.save(host).map_err(|e| e.to_string())?;
            mx.send_frames(host, &frames).await.map_err(|e| e.to_string())?;
            mx.settle(host).await;
            gid
        }
    };
    let c = mx.engine().conversations(now).into_iter().find(|c| c.group == group).ok_or("not a member of that conversation")?;
    if !c.may_send {
        return Err("a recorder in this conversation is not accepted yet (C§5)".into());
    }
    Ok(c)
}

/// `body` is the content's `kind` and that kind's members (M§8.2).
async fn message(mx: &mut Messenger<SqliteProvider>, host: &mut AppHost, to: &str, body: Value) -> Result<Response, String> {
    let now = dsip_transport::now_s() as f64;
    let c = conversation_for(mx, host, to, now).await?;
    let group = c.group.clone();
    let id = mx.engine_mut().new_id(now);
    let mut obj = json!({"object": "content", "id": id, "conversation": c.conversation, "sender": host.me, "sent_at": now as i64,
                         "purpose": "message"});
    for (k, v) in body.as_object().into_iter().flatten() {
        obj[k.as_str()] = v.clone();
    }
    let sent = mx.engine_mut().send(&group, &obj, now).map_err(|e| e.0)?;
    mx.save(host).map_err(|e| e.to_string())?; // M§9.2: pending, durably, before it goes out
    if !sent.send.is_empty() {
        mx.send_frame(host, &sent.send).await.map_err(|e| e.to_string())?;
    }
    let message = MessageView::of(&group, &obj, &host.me, &host.media);
    host.app.hide(&group, false);
    host.app.publish(Change::Message { message });
    refresh(host, mx.engine());
    Ok(Response::Conversation { conversation: group })
}

/// The largest file sent, bytes: a mailbox's own limit (`max_blob_bytes`, 16 MiB by default) is checked as it uploads.
pub const FILE_MAX: u64 = 64 * 1024 * 1024;

/// The media type of a file, from its name's extension.
fn content_type_of(name: &str) -> &'static str {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "heic" => "image/heic",
        "pdf" => "application/pdf",
        "txt" | "log" | "md" => "text/plain",
        "ogg" | "opus" => "audio/ogg",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "zip" => "application/zip",
        "json" => "application/json",
        "doc" | "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" | "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        _ => "application/octet-stream",
    }
}

/// Send the file at `path` to `to` (M§8.2, M§8.4): sealed and uploaded to this identity's mailbox, then sent as an
/// `image` or a `file` naming it; kept in the media folder too, so the sender's own thread shows it.
async fn send_file(mx: &mut Messenger<SqliteProvider>, host: &mut AppHost, to: &str, path: &str, name: Option<String>) -> Result<Response, String> {
    let file = std::path::Path::new(path);
    let len = std::fs::metadata(file).map_err(|e| format!("{path}: {e}"))?.len();
    if len > FILE_MAX {
        return Err(format!("{path}: {len} bytes, over {FILE_MAX}"));
    }
    let name = name.filter(|n| !n.trim().is_empty())
        .or_else(|| file.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "file".into());
    let plain = std::fs::read(file).map_err(|e| format!("{path}: {e}"))?;
    let content_type = content_type_of(&name);
    let kind = if content_type.starts_with("image/") { "image" } else { "file" };
    let now = dsip_transport::now_s() as f64;
    let c = conversation_for(mx, host, to, now).await?;
    let blob = mx.upload_blob(&plain, content_type).await.map_err(|e| e.to_string())?;
    let id = mx.engine_mut().new_id(now);
    let obj = dsip_messaging_device::blob::attachment_content(&id, &c.conversation, &host.me, now as i64, kind, Some(&name), &blob.uploaded(), None);
    send_content(mx, host, &c, obj, &plain, now).await
}

/// The largest voicemail this identity takes, seconds (its mailbox entry's `voicemail.max_duration_s`, M§4.2): the
/// value M§13's example gives.
pub const VOICEMAIL_MAX_S: u32 = 180;

/// Send the Ogg/Opus recording at `path` to `to` as an `audio` content (M§8.2): `purpose` `voice-message`, or `voicemail`
/// with the unanswered call's `session` (M§13.2). Sealed and uploaded as a file is; a recording made here
/// ([`crate::RECORDINGS_DIR`]) is moved into the media folder, where the sender's thread finds it.
async fn send_audio(mx: &mut Messenger<SqliteProvider>, host: &mut AppHost, to: &str, path: &str, purpose: &str, session: Option<String>)
                    -> Result<Response, String> {
    // M§8.2's purposes: a receiver takes an unknown one as a plain `message`
    if !matches!(purpose, "voice-message" | "voicemail") {
        return Err(format!("{purpose}: voice-message or voicemail"));
    }
    if purpose == "voicemail" && session.is_none() {
        return Err("a voicemail names its call's session (M§13.2)".into());
    }
    let file = std::path::Path::new(path);
    let duration_ms = crate::audio::duration_ms(file).ok_or_else(|| format!("{path}: not an Ogg Opus recording"))?;
    let plain = std::fs::read(file).map_err(|e| format!("{path}: {e}"))?;
    let now = dsip_transport::now_s() as f64;
    let c = conversation_for(mx, host, to, now).await?;
    let blob = mx.upload_blob(&plain, AUDIO_TYPE).await.map_err(|e| e.to_string())?;
    let id = mx.engine_mut().new_id(now);
    let obj = dsip_messaging_device::blob::audio_content(&id, &c.conversation, &host.me, now as i64, purpose, duration_ms as i64,
                                                         &blob.uploaded(), session.as_deref());
    let sent = send_content(mx, host, &c, obj, &plain, now).await?;
    if file.parent().and_then(|d| d.file_name()).is_some_and(|d| d == crate::RECORDINGS_DIR) {
        let _ = std::fs::remove_file(file);
    }
    Ok(sent)
}

/// A recording's media type: M§13.2's required one.
const AUDIO_TYPE: &str = "audio/ogg; codecs=opus";

/// Whether to offer a voicemail to `to` after an attempt that ended with `reason` (M§13.2): the outcome is one that
/// offers, this identity can message `to` (a direct conversation, or a grant held from accepting its introduction),
/// and `to`'s mailbox entry carries `voicemail`.
///
/// Spec: M§13.2, M§4.2. Impl: the entry is the one `to`'s reachability hint carries; an identity that publishes no
/// hint (a `did:web` with a document and no hint) is offered none, as this app does not fetch documents here.
async fn voicemail_offer(mx: &mut Messenger<SqliteProvider>, host: &mut AppHost, to: &str, reason: &str) -> Response {
    let no = Response::Voicemail { offer: false, max_duration_s: None };
    let outcome = if reason == "session.timeout" { "cancel" } else { "reject" };
    let rule = |vm: &serde_json::Value, can_send: bool| {
        dsip_messaging::client::voicemail_offer(&serde_json::json!({"voicemail": vm, "can_send": can_send,
            "outcome": {"type": outcome, "reason": reason}}))
    };
    // the outcome first: most endings offer nothing, and need no lookup
    if rule(&serde_json::json!({}), true)["offer"] != serde_json::json!(true) {
        return no;
    }
    let now = dsip_transport::now_s();
    let convs = mx.engine().conversations(now as f64);
    let with = direct_with(&convs, to);
    // as for a message ([`conversation_for`]): who left our conversation takes no voicemail either
    if with.is_some_and(|c| gone_from(c).is_some() && left_for_good(mx.engine(), host, &convs, to)) {
        return no;
    }
    let direct = with.is_some_and(|c| c.may_send);
    let granted = host.app.state().messaging.introduced.iter().any(|i| i.to == to && i.accepted);
    // M§4.2: the mailbox entry of its document, or, without one, of its hint (§8.1)
    let entries = if to.starts_with(dsip_core::did::DID_DSIP) {
        let Some(hint) = host.hints.lookup(to, &dsip_core::did::StaticResolver::default(), now).await else { return no };
        dsip_transport::hints::mailbox_entries(&hint)
    } else {
        let Some(document) = mx.document_of(to).await else { return no };
        document.service.into_iter().filter(|s| s.service_type == "DSIPMailbox").map(|s| s.service_endpoint).collect()
    };
    let vm = entries.into_iter().map(|e| e["voicemail"].clone()).find(|v| v.is_object());
    let offer = rule(&vm.unwrap_or_default(), direct || granted);
    match offer["offer"].as_bool() {
        Some(true) => Response::Voicemail { offer: true, max_duration_s: offer["max_duration_s"].as_u64().map(|m| m as u32) },
        _ => no,
    }
}

/// Send content `obj` in conversation `c`, its blob's plaintext `plain` kept in the media folder as the sender's copy.
async fn send_content(mx: &mut Messenger<SqliteProvider>, host: &mut AppHost, c: &dsip_messaging_device::Conversation, obj: serde_json::Value,
                 plain: &[u8], now: f64) -> Result<Response, String> {
    // the sender's copy, where a fetched one would be
    let kept = host.media.join(dsip_messaging_device::blob::file_name(&c.group, &host.me, &obj));
    if let Err(e) = std::fs::create_dir_all(&host.media).and_then(|()| std::fs::write(&kept, plain)) {
        tracing::warn!("keeping {}: {e}", kept.display());
    }
    let sent = mx.engine_mut().send(&c.group, &obj, now).map_err(|e| e.0)?;
    mx.save(host).map_err(|e| e.to_string())?; // M§9.2: pending, durably, before it goes out
    if !sent.send.is_empty() {
        mx.send_frame(host, &sent.send).await.map_err(|e| e.to_string())?;
    }
    host.app.hide(&c.group, false);
    host.app.publish(Change::Message { message: MessageView::of(&c.group, &obj, &host.me, &host.media) });
    refresh(host, mx.engine());
    Ok(Response::Conversation { conversation: c.group.clone() })
}
