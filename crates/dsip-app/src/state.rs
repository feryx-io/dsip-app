//! What a screen shows: [`State`], and the [`Change`]s that move it on. Every change the app makes to its state is
//! published as one `Change`, so a screen (or `dsip-app watch`) that starts from a [`State`] and applies the changes
//! after it is always where the app is.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::holdmusic::HoldMusic;

/// The app's state.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct State {
    /// Who this app is.
    pub me: Me,
    /// The relay this device is bound to.
    pub relay: String,
    /// Calls up or ringing, by the app's call id, and those that ended since the app started (most recent last). On
    /// the wire, a list of the calls in id order (each carries its id).
    #[serde(with = "calls_list")]
    pub calls: BTreeMap<u64, CallView>,
    /// The audio devices.
    pub audio: Audio,
    /// The app makes and takes video calls here (B§3.4): it has a camera and H.264 ([`crate::video`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub video: bool,
    /// Messages: the mailbox, the conversations, the requests to answer.
    pub messaging: Messaging,
    /// This device's presence, and the identities it follows.
    #[serde(default)]
    pub presence: PresenceState,
    /// Waking this device while it sleeps (A5d), once the phone has given its push token; `None`: not woken.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub push: Option<Push>,
    /// The names this device's user gave identities (`SetName`), by identity: shown before a caller's own name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub names: BTreeMap<String, String>,
    /// This identity's other devices, the one added last first; only on a device that holds the identity key.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub devices: Vec<DeviceView>,
    /// The calls that ended, oldest first, kept across restarts ([`crate::HISTORY_FILE`]); at most
    /// [`crate::HISTORY_MAX`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub history: Vec<CallRecord>,
    /// A voice message or voicemail being recorded, and what plays.
    #[serde(default)]
    pub voice: Voice,
    /// What the other side hears while this identity holds a call ([`crate::Command::HoldMusic`]).
    #[serde(default)]
    pub hold_music: HoldMusic,
    /// This identity's profile card (§19.4): its picture, and whether the card is sent.
    #[serde(default)]
    pub profile: Profile,
    /// The profile cards contacts sent, by identity (§19.4): each its sender's own claim, not verified. A name or a
    /// picture the user gave a contact is shown before its card's.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub cards: BTreeMap<String, Card>,
    /// The identities blocked on this device ([`Command::Block`](crate::Command::Block)), the one blocked last last.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocked: Vec<crate::Blocked>,
}

/// This identity's profile card (§19.4, `profile-card/1.0`): [`Me::display_name`] and a picture, sent sealed to the
/// other party of an introduction or a grant, and only by these standing choices, both off until turned on.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    /// The picture's file on this device (`SetPicture`): a JPEG or a PNG of at most 4,096 bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
    /// Send the card with the introductions this identity sends, to those that take one.
    #[serde(default)]
    pub with_introductions: bool,
    /// Send the card with the grants this identity gives (the requests it accepts), to those that take one.
    #[serde(default)]
    pub with_grants: bool,
}

/// A profile card received (§19.4): what its sender asks to be shown as. A claim of the sender's, never verified.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Card {
    /// The name it gives.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Its picture: a JPEG or PNG file on this device.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picture: Option<String>,
}

/// Recording and playing voice messages (M§8.2) and voicemail (M§13).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Voice {
    /// The recording, under way or ended (at its limit) and not yet sent or dropped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recording: Option<RecordingView>,
    /// The file playing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub playing: Option<String>,
}

/// A recording ([`Voice::recording`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordingView {
    /// Under way; `false`: it stopped (at its limit, or for a call) and waits to be sent or dropped.
    pub running: bool,
    /// When it started, Unix seconds.
    pub started_at: i64,
    /// Where it stops by itself, milliseconds (a voicemail's `max_duration_s`, M§13.2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_ms: Option<u64>,
    /// How long it is, once it stopped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
}

/// A call that ended, as the call history keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallRecord {
    /// The call's DSIP session id: what `forget_call` names.
    pub session: String,
    /// The other side.
    pub peer: String,
    /// The caller's display name, for an incoming call (a claim, not verified).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peer_name: Option<String>,
    /// Placed here, or coming in.
    pub direction: Direction,
    /// Whether it was answered.
    pub answered: bool,
    /// Why it ended (§15 reason token).
    pub reason: String,
    /// When it ended, unix seconds.
    pub ended_at: i64,
    /// How long it was up, seconds, from its answer to its end: none for a call that was not answered (and for one
    /// kept before this was).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_s: Option<u64>,
    /// A video call: it carried video, or was placed here asking for it. A call that came in and was not answered is
    /// not known to be one (what a call carries is known with its answer, B§2.1).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub video: bool,
}

/// Waking this device while it sleeps (app plan A5d; the Wake Profile): enrolled at the publisher's push gateway with
/// the phone's token, and registered with the relay (calls) and the mailbox (messages).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Push {
    /// The gateway's DID.
    pub gateway: String,
    /// The token's provider: `apns` or `fcm`.
    pub provider: String,
    /// The gateway took the token (W§3).
    pub enrolled: bool,
    /// The relay: calls wake this device.
    pub relay: Registration,
    /// The mailbox: messages wake it; `None` without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mailbox: Option<Registration>,
    /// Why the last attempt stopped short (the gateway unreachable, …).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Where a registration with a waker stands.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Registration {
    /// `registered`, `not-offered` (the waker wakes no one, W§4.4), `no-token` (no token for its kinds: an iPhone
    /// without PushKit's token for the relay, or without the alert token for the mailbox), `refused` (its `wake.*`
    /// reason), `failed` (no answer; tried again), or `pending` (not tried yet).
    pub status: String,
    /// The refusal's reason, or the failure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// When a registration given ends (it is renewed before, W§4.3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<i64>,
}

impl Registration {
    pub(crate) fn status(status: &str) -> Registration {
        Registration { status: status.into(), ..Registration::default() }
    }

    pub(crate) fn registered(expires_at: i64) -> Registration {
        Registration { status: "registered".into(), reason: None, expires_at: Some(expires_at) }
    }

    pub(crate) fn refused(reason: &str) -> Registration {
        Registration { status: "refused".into(), reason: Some(reason.into()), expires_at: None }
    }

    pub(crate) fn failed(why: &str) -> Registration {
        Registration { status: "failed".into(), reason: Some(why.into()), expires_at: None }
    }
}

/// Presence's part of the state (Presence Profile, draft).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PresenceState {
    /// The state this device publishes: `available`, `busy`, `away`, `dnd`, `offline` (invisible); `None`: automatic,
    /// no record (its relay says available while it is bound).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mine: Option<String>,
    /// The identities followed, in DID order.
    pub following: Vec<PresenceView>,
    /// The identities that hold a live grant of ours (§19.4), in order: those our presence is shared with, and that
    /// "stop sharing" has something to withdraw from.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sharing: Vec<String>,
    /// The identities we stopped sharing with that can be given a grant again without introducing themselves
    /// (§19.4 "Granting again after a revocation"), in order: those "share with them again" works for. None of them
    /// is in `sharing`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub again: Vec<String>,
}

/// A followed identity's presence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresenceView {
    /// The identity.
    pub identity: String,
    /// Its state as P§4 combines its devices' records: `available`, `busy`, `away`, `dnd`, `offline`. `None` until its
    /// relay admits us (it needs a grant of theirs, P§6), and while it refuses.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    /// The token that won, when it is not `state` (an unregistered token, shown raw beside its fallback, P§5).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    /// `record` (a device of theirs signed it), `assertion` (their relay's claim that they are bound, §9.3), `none`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    /// How many of their devices' records are sealed under keys we do not hold (P§12.3): left out of `state`.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub unreadable: usize,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// Messaging's part of the state.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Messaging {
    /// The identity's mailbox DID, when messaging is on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mailbox: Option<String>,
    /// Bound to it now.
    pub connected: bool,
    /// The mailbox enrols only by admission code and does not serve this identity yet (M§4.1, spec-gap 185):
    /// `required` (no code given yet), `refused` (the code is not one it issued, or is used up or expired),
    /// `rate-limited` (too many codes refused: try later) or `full` (it serves as many as its operator allows).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub admission: Option<String>,
    /// This device's place in its identity runs out then, unix seconds, and has not been renewed (§7.4): a device that
    /// was added to the identity has to be added again unless the device with the identity key comes online first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_expires: Option<i64>,
    /// The identity removed this device (§7.4): the mailbox refuses its delegation as revoked. It works again only when
    /// it is added again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub device_removed: bool,
    /// The conversations this device is in (its identity's personal group left out).
    pub conversations: Vec<ConversationView>,
    /// Introductions waiting for an answer (M§14.1).
    pub requests: Vec<RequestView>,
    /// The introductions this identity sent, oldest first, one per identity, kept across restarts
    /// ([`crate::INTRODUCED_FILE`]).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub introduced: Vec<Introduced>,
}

/// An attachment not fetched by itself (M§8.4): it is at a host other than the mailboxes in use, or nobody in the
/// conversation is known here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileWaits {
    /// The host it is at.
    pub host: String,
    /// The size its message declares, bytes.
    pub size: u64,
}

/// An introduction this identity sent (M§14.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Introduced {
    /// To whom.
    pub to: String,
    /// The name the user gave them when introducing, kept as the contact's once they accept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// What it said.
    pub purpose: String,
    /// When it was sent, unix seconds.
    pub sent_at: i64,
    /// They granted permission to message ([`Change::Granted`]).
    pub accepted: bool,
}

/// A conversation. The direct conversations with one identity, when there are several (one of the two blocked the other, left,
/// and wrote again later), are one here: `group` is the one that what is written goes to, and naming any of them means
/// them all.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationView {
    /// Its group id: what `message` and `thread` name.
    pub group: String,
    /// Its conversation id.
    pub conversation: String,
    /// `direct` or `group`.
    pub kind: String,
    /// The other identity of a direct conversation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peer: Option<String>,
    /// Its members' identities.
    pub members: Vec<String>,
    /// Messages sent here not yet accepted by its hub.
    pub pending: usize,
    /// Messages of others not yet read, here or on another device of this identity ([`Command::Read`](crate::Command)).
    #[serde(default)]
    pub unread: usize,
    /// When its latest message was sent, by its sender's clock and not past this device's; none with no message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_at: Option<i64>,
    /// The other one left and gave no permission since: nothing can be sent to them until they do (M§7.3, M§14.1).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub closed: bool,
}

/// A message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageView {
    /// The conversation's group id.
    pub conversation: String,
    /// The content id.
    pub id: String,
    /// The sender's identity.
    pub from: String,
    /// Sent from this identity.
    pub mine: bool,
    /// `text`, `audio`, …
    pub kind: String,
    /// Its text, for a text message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// When it was sent (the sender's clock).
    pub sent_at: i64,
    /// An `image` or `file`'s name (a file's own, M§8.2); a `contact`'s, as its sender shows it (a claim).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// A `contact`'s identity (M§8.2): shared for the receiver to introduce itself to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact: Option<String>,
    /// An attachment's media type.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_type: Option<String>,
    /// An attachment's size in bytes (sealed: a little more than the file's).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    /// An attachment's file on this device, once fetched and decrypted ([`Change::MessageFile`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// An attachment that is fetched only when the user asks ([`Command::FetchFile`](crate::Command::FetchFile)).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waits: Option<FileWaits>,
    /// The attachment is a picture whose size is known and not too large to show; others are offered as files.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub showable: bool,
    /// Why it was sent (M§8.2): an `audio`'s `voice` (a voice message) or `voicemail` (after an unanswered call,
    /// M§13), an attachment's `attachment`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub purpose: Option<String>,
    /// An `audio`'s length, milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    /// A voicemail's call: the invite's id (M§13.2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// How far a message sent from this identity has got (M§9.2): `pending` (its hub has not accepted it yet), `sent`
    /// (accepted: the service's claim, M§10.1), `delivered` (a device of another member has it, M§10.2), `read`
    /// (another member's read watermark is at or past it, M§10.3: only from one who discloses it). None for a message
    /// that came in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
}

impl MessageView {
    /// The message content object `o` in conversation `group`, as this identity (`me`) sees it; an attachment's file
    /// looked for in `media`.
    pub(crate) fn of(group: &str, o: &serde_json::Value, me: &str, media: &std::path::Path) -> MessageView {
        let from = o["sender"].as_str().unwrap_or("").to_string();
        let has_blob = o.get("blob").is_some_and(|b| b.is_object());
        let path = has_blob
            .then(|| media.join(dsip_messaging_device::blob::file_name(group, &from, o)))
            .filter(|p| p.is_file())
            .map(|p| p.to_string_lossy().into_owned());
        let picture = o["kind"] == "image" || o["blob"]["content_type"].as_str().is_some_and(|t| t.starts_with("image/"));
        MessageView {
            conversation: group.to_string(),
            id: o["id"].as_str().unwrap_or("").to_string(),
            mine: from == me,
            from,
            kind: o["kind"].as_str().unwrap_or("").to_string(),
            text: o["text"].as_str().map(String::from),
            sent_at: o["sent_at"].as_i64().unwrap_or(0),
            name: o["name"].as_str().or_else(|| o["display_name"].as_str()).map(String::from),
            contact: o["did"].as_str().filter(|_| o["kind"] == "contact").map(String::from),
            content_type: o["blob"]["content_type"].as_str().map(String::from),
            size: o["blob"]["size"].as_u64(),
            waits: None,
            showable: picture && path.as_deref().is_some_and(|p| crate::pixels::showable(std::path::Path::new(p))),
            path,
            purpose: o["purpose"].as_str().map(String::from),
            duration_ms: o["duration_ms"].as_u64(),
            session: o["session"].as_str().map(String::from),
            status: None,
        }
    }
}

/// An introduction waiting for an answer (M§14.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequestView {
    /// Its id: what `accept_request` and `decline_request` name.
    pub id: String,
    /// Who asks.
    pub from: String,
    /// The name it gives (a claim, not verified).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// What it says: why it asks (opened with this identity's key when it came sealed).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub purpose: Option<String>,
    /// The profile card it came with (§19.4): a claim, not verified, shown with the request only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub card: Option<Card>,
}

/// The identity and this device.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Me {
    /// The identity DID: what others call.
    pub identity: String,
    /// This device's DID.
    pub device: String,
    /// The display name others are shown (a claim, §18.2).
    pub display_name: String,
    /// This device holds the identity key: it can add devices and remove them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub holds_key: bool,
}

/// Another device of this identity, on a device that holds the identity key (`devices`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceView {
    /// Its DID.
    pub device: String,
    /// The name it gave itself when it joined.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Its check code, as both screens showed it then.
    pub check: String,
    /// When it was added (Unix seconds).
    pub added_at: i64,
}

/// What encrypts a call's media, as its media stack negotiated it with the other side's ([`CallView::encryption`]).
///
/// Spec: B§7 — media is DTLS-SRTP. Whether the keys also take both sides' sealed secrets (B§7.1) is
/// [`CallView::pq_media`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallEncryption {
    /// The SRTP protection profile, by its registered name (`SRTP_AEAD_AES_256_GCM`): what encrypts the packets.
    pub srtp_profile: String,
    /// The DTLS version, as the media stack names it (`DTLSv1.2`).
    pub dtls_version: String,
    /// The DTLS cipher suite, as the media stack names it (`ECDHE-ECDSA-AES256-GCM-SHA384`): how the keys were agreed.
    pub dtls_cipher: String,
}

/// One call.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CallView {
    /// The app's id for the call: what commands name.
    pub id: u64,
    /// The DSIP session id.
    pub session: String,
    /// The other side: the identity called, or the caller's verified identity.
    pub peer: String,
    /// The caller's display name, for an incoming call (a claim, not verified).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peer_name: Option<String>,
    /// Placed here, or coming in.
    pub direction: Direction,
    /// Where it is.
    pub state: CallState,
    /// The microphone is muted for this call.
    pub muted: bool,
    /// This side holds the call ([`crate::Command::Hold`]): it has neither the devices nor sound here.
    ///
    /// Spec: §12.8 "Hold".
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub held: bool,
    /// The other side holds the call: what comes is what it plays, and this side's microphone and camera send nothing.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub held_by_them: bool,
    /// Audio from the other side has arrived.
    pub media: bool,
    /// The call's media keys also take a secret each side sealed to the other (B§7.1): a recording of the call does
    /// not open once the DTLS key exchange falls. `false` with a peer that sent none.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pq_media: bool,
    /// What encrypts the call's media, as the two media stacks negotiated it (B§7); `None` until the media path's
    /// keys are installed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encryption: Option<CallEncryption>,
    /// The relay the call goes through when it is not this app's own: the one the callee's hint named (§8.1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<String>,
    /// The reason of a signed `error` about the call, when one came (a relay that could not route it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// What its sound did on this device, counted, while it rings back or has the devices: where a call's sound
    /// stops on a real device shows here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound: Option<CallSound>,
    /// It carries video: offered with it, and the answer took it (B§3.4).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub video: bool,
    /// This side's camera sends to it ([`crate::Command::Camera`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub camera: bool,
    /// The caller offers video: said while the call rings, before it is answered ([`crate::Command::AnswerVideo`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub video_offered: bool,
    /// What was sent for this call before it was answered went out unsealed (§10.4 "A key that was not found"): who
    /// runs the relays on the way can read who calls whom, the caller's name and network addresses. Shown for as long
    /// as the call lasts; its sound and pictures are encrypted all the same.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub in_clear: bool,
    /// Placed here a few seconds ago ([`crate::WAITING_AFTER`]), and nothing came from the callee's phone yet: it may be
    /// asleep, with a push on its way to it, or out of reach. False from when it rings, is answered or ends.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub waiting: bool,
    /// This side chose video for the call: it placed it as a video call, answered it with video
    /// ([`crate::Command::AnswerVideo`]), or added video to it ([`crate::Command::AddVideo`]). Its camera goes on with
    /// the video; otherwise the camera stays off until it is turned on.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub camera_wanted: bool,
    /// This side asked to add video and the far end has not answered yet (§12.8 rule 2).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub video_asked: bool,
    /// This side asked to add video and the far end did not take it (B§2.1, §12.8 rule 5); the call goes on.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub video_refused: bool,
    /// The far end's pictures are coming in: frames of theirs arrived within the last second and a half. Without
    /// (their camera is off, or their pictures do not get here), a screen shows no picture of theirs rather than the
    /// last one that came.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub far_video: bool,
    /// What its video did on this device, counted, while it has video: where a call's picture stops shows here.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pictures: Option<CallPictures>,
}

/// A video call's pictures on this device ([`CallView::pictures`]): this side's camera through to the network, and
/// the far end's from the network to the screen. Each stage feeds the next, so the first that stops counting is where
/// the picture stops.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallPictures {
    /// Pictures the camera gave (shown in the self-view).
    pub captured: u64,
    /// Of those, frames encoded and handed to the call's media to send.
    pub sent: u64,
    /// Frames from the other side, as the media received them.
    pub received: u64,
    /// Pictures of theirs decoded and shown.
    pub shown: u64,
    /// The stage that stopped counting while it should have ([`CallPictures::stall`]): `captured`, `sent` or `shown`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stalled: Option<String>,
    /// While `shown` is what stalled: what became of the frames received, stage by stage in the decoder's own words
    /// (`Video::report`). For reading off the screen of a phone whose log cannot be reached.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report: Option<String>,
    /// Why this call's camera or picture would not start, a reason a line in the host's own words (`Video::errors`):
    /// shown with the counts whether or not a stage stalled. The camera's are gone once it opens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub errors: Option<String>,
}

impl CallPictures {
    /// The first stage that did not count on since `before`: the camera's two while it is on (`camera`), and the
    /// screen while frames come in. Frames not coming in is not this side's to say (the far end's camera may be off).
    pub fn stall(&self, before: &CallPictures, camera: bool) -> Option<&'static str> {
        if camera && self.captured <= before.captured {
            return Some("captured");
        }
        if camera && self.sent <= before.sent {
            return Some("sent");
        }
        (self.received > before.received && self.shown <= before.shown).then_some("shown")
    }
}

/// A call's sound on this device, counted from when it took the devices ([`CallView::sound`]). Each stage feeds the
/// next, so the first that stays at 0 (or an error) is where the sound stops.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallSound {
    /// 20 ms frames the microphone gave.
    pub mic: u64,
    /// Of those, Opus frames handed to the call's media to send.
    pub sent: u64,
    /// Opus packets from the other side, as the media received them.
    pub heard: u64,
    /// Of those, packets that decoded to sound.
    pub decoded: u64,
    /// 20 ms frames the speaker took.
    pub played: u64,
    /// 20 ms frames of the ringback tone the speaker took.
    pub ringback: u64,
    /// Why the microphone stopped giving frames, if it did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mic_error: Option<String>,
    /// Why the speaker refused a frame (the call's, or the ringback's), if it did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speaker_error: Option<String>,
    /// The stage that stopped counting while the call went on ([`CallSound::stall`]): `mic`, `sent`, `heard`,
    /// `decoded`, `played` or `ringback`. Where the sound stops, when it does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stalled: Option<String>,
}

impl CallSound {
    /// The first stage that did not count on since `before`: the ringback while it rings back (`call` false), else
    /// each stage of the call's sound in order, the microphone to the speaker. The far end's stages only once its
    /// media has come (`media`): before, the call says it has no sound.
    pub fn stall(&self, before: &CallSound, call: bool, media: bool) -> Option<&'static str> {
        if !call {
            return (self.ringback <= before.ringback).then_some("ringback");
        }
        let stages = [
            ("mic", self.mic, before.mic),
            ("sent", self.sent, before.sent),
            ("heard", self.heard, before.heard),
            ("decoded", self.decoded, before.decoded),
            ("played", self.played, before.played),
        ];
        let ours = if media { stages.len() } else { 2 };
        stages[..ours].iter().find(|(_, now, then)| now <= then).map(|(stage, _, _)| *stage)
    }
}

/// Which way a call goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    /// Placed by this app.
    Outgoing,
    /// Coming in.
    Incoming,
}

/// Where a call is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "state")]
pub enum CallState {
    /// Placed; not yet ringing anywhere.
    Calling,
    /// Ringing: at the callee, or here, waiting on the user.
    Ringing,
    /// Answered (`answered_by`, §14.3).
    Answered {
        /// `user`, `screening`, `gateway`, …
        answered_by: String,
    },
    /// Over (§15 reason token).
    Ended {
        /// `user.hangup`, `user.busy`, `transport.no-response`, …
        reason: String,
    },
}

impl CallState {
    /// Whether the call is over.
    pub fn ended(&self) -> bool {
        matches!(self, CallState::Ended { .. })
    }
}

/// The audio devices, and which are in use.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Audio {
    /// The audio host: `system` (the platform's devices) or `tone` (a test tone, for headless use).
    pub host: String,
    /// The microphones and speakers the host offers.
    pub devices: Vec<AudioDevice>,
    /// The microphone chosen (its [`AudioDevice::id`]); `None`: the system's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input: Option<String>,
    /// The speaker chosen; `None`: the system's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
}

/// A microphone or speaker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioDevice {
    /// The host's id for it.
    pub id: String,
    /// Its name.
    pub name: String,
    /// A microphone (`input`) or a speaker (`output`).
    pub kind: String,
    /// The system's default of its kind.
    pub default: bool,
}

/// One change to the [`State`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "change")]
pub enum Change {
    /// This identity's other devices, all of them as they are now.
    Devices {
        /// As [`State::devices`].
        devices: Vec<DeviceView>,
    },
    /// The hold music was chosen.
    HoldMusic {
        /// As [`State::hold_music`].
        music: HoldMusic,
    },
    /// Someone was blocked or unblocked, or a conversation with them left or deleted.
    Blocked {
        /// As [`State::blocked`].
        blocked: Vec<crate::Blocked>,
    },
    /// The names given identities, all of them as they are now.
    Names {
        /// Identity to name.
        names: BTreeMap<String, String>,
    },
    /// A call was placed or came in.
    CallAdded {
        /// The call.
        call: CallView,
    },
    /// A call moved on: its state, its mute, its media, its error.
    CallChanged {
        /// The call as it is now.
        call: CallView,
    },
    /// A call that came in was refused without ringing: nobody who may call here (§19.4). Not a call of the state's;
    /// a screen that rings for it, woken by a push that named its session, stops.
    CallRefused {
        /// The DSIP session id.
        session: String,
    },
    /// Messaging bound to its mailbox, or lost it.
    Messaging {
        /// The mailbox DID.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        mailbox: Option<String>,
        /// Bound now.
        connected: bool,
        /// Why the mailbox does not serve this identity yet, where it enrols by admission code ([`Messaging::admission`]).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        admission: Option<String>,
        /// When this device's place in its identity runs out, not renewed ([`Messaging::device_expires`]).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        device_expires: Option<i64>,
        /// The identity removed this device ([`Messaging::device_removed`]).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        device_removed: bool,
    },
    /// The conversations changed (one added, its members, its pending count).
    Conversations {
        /// All of them, as they are now.
        conversations: Vec<ConversationView>,
    },
    /// A message arrived, or this app sent one.
    Message {
        /// The message.
        message: MessageView,
    },
    /// A message's attachment is not fetched before the user asks for it, or could not be fetched when they did.
    FileWaits {
        /// The conversation's group id.
        conversation: String,
        /// The message's id.
        id: String,
        /// Where it is, and how large.
        waits: FileWaits,
    },
    /// A message's attachment was fetched and decrypted: its file on this device.
    MessageFile {
        /// The conversation's group id.
        conversation: String,
        /// The message's id.
        id: String,
        /// The file.
        path: String,
        /// Whether it is a picture to show ([`MessageView::showable`]).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        showable: bool,
    },
    /// Messages sent from this identity got further (M§9.2): accepted by the hub, delivered, read.
    MessageStatus {
        /// The conversation's group id.
        conversation: String,
        /// Each message of ours in it that is still shown, by its id: [`MessageView::status`].
        statuses: std::collections::BTreeMap<String, String>,
    },
    /// The introductions waiting for an answer changed.
    Requests {
        /// All of them, as they are now.
        requests: Vec<RequestView>,
    },
    /// An identity this one introduced itself to granted it permission to message (M§14.1): `message` it now. The
    /// grant shares its presence too, which the app now follows.
    Granted {
        /// Who.
        by: String,
    },
    /// Another member removed this identity from a group conversation (M§7.3); it is no longer listed.
    Removed {
        /// The group id.
        conversation: String,
        /// Who removed it.
        by: String,
    },
    /// The state this device publishes changed.
    MyPresence {
        /// The state; `None`: automatic.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        state: Option<String>,
    },
    /// A followed identity's presence changed, or it was followed.
    Presence {
        /// It, as it is now.
        presence: PresenceView,
    },
    /// The identities that hold a live grant of ours changed ([`PresenceState::sharing`]).
    Sharing {
        /// All of them.
        identities: Vec<String>,
        /// Those that can be shared with again ([`PresenceState::again`]), all of them.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        again: Vec<String>,
    },
    /// An identity is no longer followed.
    Unfollowed {
        /// The identity.
        identity: String,
    },
    /// The audio devices changed: those offered, or those chosen.
    Audio {
        /// The audio as it is now.
        audio: Audio,
    },
    /// Waking this device changed: enrolled, registered, refused; `None`: it is not woken (no token).
    Push {
        /// Where it stands.
        push: Option<Push>,
    },
    /// The call history changed: a call ended, or some were deleted.
    History {
        /// All of it, as it is now.
        history: Vec<CallRecord>,
    },
    /// The introductions sent changed: one sent, accepted or deleted.
    Introduced {
        /// All of them, as they are now.
        introduced: Vec<Introduced>,
    },
    /// Recording or playing changed.
    Voice {
        /// As it is now.
        voice: Voice,
    },
    /// This identity's profile card changed: its picture, or whether it is sent.
    Profile {
        /// As it is now.
        profile: Profile,
    },
    /// The profile cards contacts sent changed: one came, was replaced, or is no longer shown.
    Cards {
        /// All of them, as they are now.
        cards: BTreeMap<String, Card>,
    },
    /// The app stopped: its phone unbound.
    Stopped,
}

impl State {
    /// Apply `change`, as a screen following the app does.
    pub fn apply(&mut self, change: &Change) {
        match change {
            Change::Devices { devices } => self.devices = devices.clone(),
            Change::CallAdded { call } | Change::CallChanged { call } => {
                self.calls.insert(call.id, call.clone());
            }
            Change::Messaging { mailbox, connected, admission, device_expires, device_removed } => {
                self.messaging.device_removed = *device_removed;
                self.messaging.device_expires = *device_expires;
                self.messaging.mailbox = mailbox.clone();
                self.messaging.connected = *connected;
                self.messaging.admission = admission.clone();
            }
            Change::Conversations { conversations } => self.messaging.conversations = conversations.clone(),
            Change::Requests { requests } => self.messaging.requests = requests.clone(),
            Change::MyPresence { state } => self.presence.mine = state.clone(),
            Change::Presence { presence } => {
                let f = &mut self.presence.following;
                match f.binary_search_by(|p| p.identity.cmp(&presence.identity)) {
                    Ok(i) => f[i] = presence.clone(),
                    Err(i) => f.insert(i, presence.clone()),
                }
            }
            Change::Sharing { identities, again } => {
                self.presence.sharing = identities.clone();
                self.presence.again = again.clone();
            }
            Change::Unfollowed { identity } => self.presence.following.retain(|p| &p.identity != identity),
            Change::Audio { audio } => self.audio = audio.clone(),
            Change::Push { push } => self.push = push.clone(),
            Change::HoldMusic { music } => self.hold_music = music.clone(),
            Change::Names { names } => self.names = names.clone(),
            Change::Blocked { blocked } => self.blocked = blocked.clone(),
            Change::History { history } => self.history = history.clone(),
            Change::Introduced { introduced } => self.messaging.introduced = introduced.clone(),
            Change::Voice { voice } => self.voice = voice.clone(),
            Change::Profile { profile } => self.profile = profile.clone(),
            Change::Cards { cards } => self.cards = cards.clone(),
            Change::CallRefused { .. } | Change::Message { .. } | Change::MessageFile { .. } | Change::FileWaits { .. } | Change::MessageStatus { .. } | Change::Granted { .. } | Change::Removed { .. } | Change::Stopped => {}
        }
    }
}

/// [`State::calls`] as a JSON list: a map's keys would be strings on the wire.
mod calls_list {
    use std::collections::BTreeMap;

    use serde::{Deserialize, Deserializer, Serializer};

    use super::CallView;

    pub fn serialize<S: Serializer>(calls: &BTreeMap<u64, CallView>, s: S) -> Result<S::Ok, S::Error> {
        s.collect_seq(calls.values())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeMap<u64, CallView>, D::Error> {
        Ok(Vec::<CallView>::deserialize(d)?.into_iter().map(|c| (c.id, c)).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Response;

    #[test]
    fn the_state_goes_over_the_wire_and_back() {
        let mut state = State { relay: "wss://relay.test/dsip".into(), ..State::default() };
        let call = CallView {
            id: 7,
            session: "01M6BTTMQ9QMKY9SYTY8415VZ7".into(),
            peer: "did:key:z6Mk".into(),
            peer_name: Some("Alice".into()),
            direction: Direction::Incoming,
            state: CallState::Answered { answered_by: "user".into() },
            muted: false,
            held: false,
            held_by_them: false,
            media: true,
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
        };
        state.apply(&Change::CallAdded { call });
        let r = Response::State { state: Box::new(state) };
        let wire = serde_json::to_string(&r).unwrap();
        assert!(wire.contains(r#""calls":[{"id":7"#), "{wire}");
        assert_eq!(serde_json::from_str::<Response>(&wire).unwrap(), r);
    }

    #[test]
    fn a_stage_stalled_is_the_first_that_stopped_counting() {
        let n = |mic, sent, heard, decoded, played, ringback| CallSound { mic, sent, heard, decoded, played, ringback, ..CallSound::default() };
        let before = n(100, 100, 90, 90, 90, 40);
        // every stage counting: none
        assert_eq!(n(200, 200, 190, 190, 190, 40).stall(&before, true, true), None);
        // the speaker takes no more: played; the decoder too: decoded, the one before it
        assert_eq!(n(200, 200, 190, 190, 90, 40).stall(&before, true, true), Some("played"));
        assert_eq!(n(200, 200, 190, 90, 90, 40).stall(&before, true, true), Some("decoded"));
        // nothing from the far end: heard, unless its media has not come (the call says it has no sound)
        assert_eq!(n(200, 200, 90, 90, 90, 40).stall(&before, true, true), Some("heard"));
        assert_eq!(n(200, 200, 90, 90, 90, 40).stall(&before, true, false), None);
        // the microphone stops: mic, whatever the far end does
        assert_eq!(n(100, 100, 190, 190, 190, 40).stall(&before, true, false), Some("mic"));
        assert_eq!(n(200, 100, 190, 190, 190, 40).stall(&before, true, true), Some("sent"));
        // ringing back: only the ringback counts
        assert_eq!(n(100, 100, 90, 90, 90, 90).stall(&before, false, false), None);
        assert_eq!(n(100, 100, 90, 90, 90, 40).stall(&before, false, false), Some("ringback"));
    }
}
