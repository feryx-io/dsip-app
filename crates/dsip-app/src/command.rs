//! What the app is asked to do ([`Command`]) and what it answers ([`Response`]): the same values from a screen, from
//! the CLI over the control socket, and from a test.

use serde::{Deserialize, Serialize};

use crate::state::State;

/// A command. On the control socket, one JSON object per line: `{"command":"call","to":"did:dsip:…"}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "command")]
pub enum Command {
    /// The whole state.
    State,
    /// Call an identity (every device it has bound rings) or one device.
    Call {
        /// The DID called.
        to: String,
        /// A video call (B§3.4), where the app has video; else audio only.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        video: bool,
    },
    /// Call `to` although its key was not found ([`Response::KeyNotFound`]), after the user was told what that means
    /// and chose it, for this one call (§10.4 "A key that was not found").
    CallInClear {
        /// The DID called.
        to: String,
        /// A video call, as [`Command::Call`].
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        video: bool,
    },
    /// Turn the camera on or off in a video call (B§3.4); without `call`, the one whose video is shown.
    Camera {
        /// The app's call id.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        call: Option<u64>,
        /// On or off.
        on: bool,
    },
    /// Add video to an answered audio call (§12.8, B§5.3), where the app has video; without `call`, the latest. The
    /// far end's answer says whether it takes it: the call's view has video then, or says it was refused.
    AddVideo {
        /// The app's call id.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        call: Option<u64>,
    },
    /// Answer a video call ringing here with this side's camera too; without `call`, the one ringing longest.
    AnswerVideo {
        /// The app's call id.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        call: Option<u64>,
    },
    /// Answer a call ringing here, the camera off; without `call`, the one ringing longest. The call the user is on ends;
    /// those held stay held.
    Answer {
        /// The app's call id.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        call: Option<u64>,
    },
    /// Decline a call ringing here; without `call`, the one ringing longest.
    Decline {
        /// The app's call id.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        call: Option<u64>,
    },
    /// End a call: cancel it before the answer, hang up after (§12.11); without `call`, the latest one not ended.
    Hangup {
        /// The app's call id.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        call: Option<u64>,
    },
    /// Hold an answered call (§12.8 "Hold"): the microphone, the camera and the speaker leave it at once, and the other
    /// side hears the hold music chosen ([`Command::HoldMusic`]); without `call`, the one that has the devices.
    Hold {
        /// The app's call id.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        call: Option<u64>,
    },
    /// Go on with a call held here, holding the one that has the devices; without `call`, the latest held. The camera
    /// stays off until it is turned on.
    Resume {
        /// The app's call id.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        call: Option<u64>,
    },
    /// What the other side hears while this identity holds a call: silence (`on` false), the file at `path`, or the app's own
    /// piece without one. The file is copied, made ready, and kept ([`State::hold_music`](crate::State)); an error says what
    /// is wrong with it. For the calls held from then on.
    HoldMusic {
        /// Whether anything is played.
        on: bool,
        /// A sound file: MP3, M4A, FLAC, WAV, Ogg or Opus.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        path: Option<String>,
    },
    /// Hold the call the user is on and answer the one ringing here ([`Command::Answer`] ends it instead); without
    /// `call`, the one ringing longest. Refused while a call placed here waits for its answer: that one cannot be held.
    HoldAndAnswer {
        /// The app's call id.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        call: Option<u64>,
        /// With this side's camera too.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        video: bool,
    },
    /// Stop sending the microphone on a call; without `call`, the latest one not ended.
    Mute {
        /// The app's call id.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        call: Option<u64>,
    },
    /// Send the microphone again.
    Unmute {
        /// The app's call id.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        call: Option<u64>,
    },
    /// Present an admission code to the identity's mailbox, which enrols it there (M§4.1, spec-gap 185): given by the
    /// mailbox's operator when the user signed up. Answers an error saying why when the mailbox refuses it.
    Admit {
        /// The code.
        code: String,
    },
    /// Ask an identity for permission to message it (M§14.1); it sees a request, and its `accept_request` is the
    /// grant.
    Introduce {
        /// The identity.
        to: String,
        /// Why: shown to it, sealed to it on the wire.
        purpose: String,
        /// What to call it here: its contact's name once it accepts ([`Command::SetName`]); never sent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
    /// Delete an introduction from the list of those sent (it is not withdrawn: they may still accept it).
    ForgetIntroduction {
        /// To whom it went.
        to: String,
    },
    /// Grant a request's sender permission to message (M§14.1). The sender becomes a contact: named as it names
    /// itself, unless it has a name here already.
    AcceptRequest {
        /// The request's id ([`RequestView::id`](crate::RequestView)).
        id: String,
    },
    /// Forget a request, unanswered.
    DeclineRequest {
        /// The request's id.
        id: String,
    },
    /// Send a text: to a conversation (its group id), or to an identity, in your direct conversation with it, made
    /// when there is none yet (it must have granted you permission, or be in a conversation with you).
    Message {
        /// A group id or an identity DID.
        to: String,
        /// The text.
        text: String,
    },
    /// Share a contact (M§8.2 `contact`): send `identity`, and the name it goes by here, to a conversation or an
    /// identity as [`Command::Message`] sends a text. Who receives it can introduce themselves to `identity` without
    /// handling its DID; it grants them nothing (§19.4: `identity` still accepts or declines).
    ShareContact {
        /// A group id or an identity DID.
        to: String,
        /// The identity shared.
        identity: String,
        /// The name to show for it: a claim of the sender's, as every name is.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
    /// Send a file: to a conversation or an identity, as [`Command::Message`] sends a text. Sealed and uploaded to
    /// this identity's mailbox, and sent as an `image` (by its media type) or a `file` (M§8.2, M§8.4).
    SendFile {
        /// A group id or an identity DID.
        to: String,
        /// The file on this device.
        path: String,
        /// The name it is sent under; without one, the file's own.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
    /// Record a voice message, or a voicemail, from the microphone (M§8.2, M§13): to an Ogg/Opus file, until
    /// [`Command::StopRecording`] or `max_s` (a voicemail's limit, M§13.2). Not while a call has the microphone.
    Record {
        /// Stop by itself after this many seconds.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_s: Option<u32>,
    },
    /// Stop the recording and answer with it ([`Response::Recorded`]), to send with [`Command::SendAudio`].
    StopRecording,
    /// Stop the recording and drop it.
    CancelRecording,
    /// Send a recording ([`Response::Recorded`]'s file): to a conversation or an identity, sealed and uploaded as
    /// [`Command::SendFile`] does, as an `audio` content (M§8.2).
    SendAudio {
        /// A group id or an identity DID.
        to: String,
        /// The Ogg/Opus file.
        path: String,
        /// `voice-message` (the default) or `voicemail` (M§13): M§8.2's purposes. `voice`, which earlier versions
        /// sent, is taken as `voice-message`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        purpose: Option<String>,
        /// A voicemail's call: the session of the attempt that went unanswered (M§13.2).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        session: Option<String>,
    },
    /// Play an Ogg/Opus file (a voice message, a voicemail) to the speaker; one playing before stops.
    Play {
        /// The file.
        path: String,
    },
    /// Stop playing.
    StopPlaying,
    /// Fetch the attachment of a message that waits for the user ([`FileWaits`](crate::FileWaits)).
    /// [`Change::MessageFile`](crate::Change) follows, or [`Change::FileWaits`](crate::Change) again when it could not be.
    FetchFile {
        /// The conversation's group id.
        conversation: String,
        /// The message's id.
        id: String,
    },
    /// After a call to `to` ended with `reason`, whether to offer to leave a voicemail (M§13.2): `to`'s mailbox
    /// entry takes voicemail, this identity can message them, and the outcome is one that offers. Answers
    /// [`Response::Voicemail`].
    VoicemailOffer {
        /// The callee.
        to: String,
        /// How the attempt ended (§15): `user.declined`, `session.timeout`, …
        reason: String,
    },
    /// Make a group conversation with these identities (M§7.3): each must have granted you permission to message
    /// (accepting your introduction does). Answers with its group id.
    CreateGroup {
        /// The other members' identities.
        members: Vec<String>,
    },
    /// Add an identity to a group conversation (it must have granted you; any member may add, M§7.3).
    AddMember {
        /// The group id.
        conversation: String,
        /// The identity.
        identity: String,
    },
    /// Remove a member identity, every device of it, from a group conversation (any member may, M§7.3).
    RemoveMember {
        /// The group id.
        conversation: String,
        /// The identity.
        identity: String,
    },
    /// Leave a conversation: the removal of your devices is proposed, another member commits it, and it is no longer
    /// listed (M§7.3).
    Leave {
        /// The group id.
        conversation: String,
    },
    /// Publish this device's presence: `available`, `busy`, `away`, `dnd`, or `offline` (invisible); without `state`,
    /// automatic (no record: the relay says available while bound). Spec: P§3, P§5.
    SetPresence {
        /// The state.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        state: Option<String>,
    },
    /// Follow an identity's presence. It shows once its relay admits us: it must have granted us (accepting our
    /// introduction does). Spec: §9.3, P§6.
    WatchPresence {
        /// The identity.
        identity: String,
    },
    /// Give an identity a name on this device, or with no `name` (or a blank one), take its name away. The app's own
    /// address book: kept in [`crate::NAMES_FILE`], shown in place of the identity, never sent. At most
    /// [`crate::NAME_MAX`] characters, no control characters.
    SetName {
        /// The identity.
        identity: String,
        /// Its name.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
    /// Give this identity a picture for its profile card (§19.4), or with no `path`, take it away. The file is a JPEG
    /// or a PNG of at most 4,096 bytes (a screen shrinks the user's choice to fit); it is copied. The card goes
    /// nowhere until [`Command::ShareProfile`] says so.
    SetPicture {
        /// The image file on this device.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        path: Option<String>,
    },
    /// Whether this identity's profile card, its name and picture, is sent (§19.4): sealed to the other party, and
    /// only to one that takes cards. Two standing choices, both off until turned on; one not given stays as it is.
    ShareProfile {
        /// With the introductions sent.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        introductions: Option<bool>,
        /// With the grants given: the requests accepted.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        grants: Option<bool>,
    },
    /// Stop following an identity's presence.
    UnwatchPresence {
        /// The identity.
        identity: String,
    },
    /// Withdraw every grant we issued to an identity: what they admitted at our relay, calls and following our
    /// presence, ends (P§7), and the presence keys rotate (P§12.5), sent to every other grantee. Spec: §19.4, P§7,
    /// P§12.5.
    RevokeGrants {
        /// The grantee.
        identity: String,
    },
    /// Block an identity on this device: its calls do not ring here, its requests and messages are not shown (in a group,
    /// marked as a blocked identity's by [`State::blocked`](crate::State::blocked)), what was shared with it is withdrawn, its presence is no longer
    /// followed, and the direct conversation with it is left. It is not told. Commands that would reach it are refused
    /// until it is unblocked. Spec: M§14.3, core §19.2.
    Block {
        /// The identity.
        identity: String,
        /// The name it gave itself, for the list of the blocked.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
    },
    /// Unblock an identity: it may ask again. Nothing withdrawn is given back by it.
    Unblock {
        /// The identity.
        identity: String,
    },
    /// Give an identity we stopped sharing with a grant again, without it introducing itself: the grant follows the
    /// one withdrawn, which it still holds, and is deposited at its mailbox. It can call, message and follow us
    /// again; for one never granted, or whose withdrawn grant has since ended, it is an error (they introduce
    /// themselves again). Spec: §19.4 "Granting again after a revocation", P§7.
    ShareAgain {
        /// The identity ([`PresenceState::again`](crate::PresenceState) lists those it works for).
        identity: String,
    },
    /// Use these audio devices (their [`AudioDevice::id`](crate::AudioDevice)s; without one, the system's default of
    /// its kind) for calls from now on, and the call that has the devices moves to them. The platform's host only.
    ChooseAudio {
        /// The microphone.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        input: Option<String>,
        /// The speaker.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        output: Option<String>,
    },
    /// The network is back (a phone in front again, or woken by a push, after its system took the network from it):
    /// a lost connection to the relay or the mailbox is dialled now, not after what is left of its backoff. Nothing
    /// happens to a connection that is up.
    Reconnect,
    /// Whether the user has the app in front, from now on (not at its start). Only a device woken for calls says so to others:
    /// available while it is in use, and reachable once it is not. Spec: P§13.3.
    InUse {
        /// In front.
        on: bool,
    },
    /// Ring on the speaker for a call ringing here, or do not, from now on ([`Config::ring`](crate::Config)); turned
    /// off, a call ringing now goes quiet.
    Ring {
        /// Whether to ring.
        on: bool,
    },
    /// A call coming in makes no sound here, or does again, from now on ([`Config::quiet`](crate::Config)): an account
    /// muted.
    Quiet {
        /// Whether to be quiet.
        on: bool,
    },
    /// Look at the audio devices again (one plugged in or out); answers with [`Response::Ok`] after a
    /// [`Change::Audio`](crate::Change).
    AudioDevices,
    /// Be woken while asleep (A5d): `token` is the phone's platform push token (`provider` `apns` or `fcm`, `app` the
    /// APNs topic or FCM project, `environment` APNs's `production` or `sandbox`), enrolled at the push gateway and
    /// registered with the relay and the mailbox; without a token, stop being woken. Answers at once; the state's
    /// `push` follows ([`Change::Push`](crate::Change)). Needs a push gateway in the settings.
    Push {
        /// `apns` or `fcm`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        provider: Option<String>,
        /// The APNs topic or FCM project.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        app: Option<String>,
        /// The token; none: stop being woken.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        token: Option<String>,
        /// APNs only.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        environment: Option<String>,
        /// APNs' alert token's topic (the bundle ID), when `token` is PushKit's: messages wake through it, as APNs takes
        /// each token for its own topic only (the Wake Profile, spec-gap 178). FCM's one token serves both.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message_app: Option<String>,
        /// The alert token.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        message_token: Option<String>,
    },
    /// Read a push that woke this app ([`Response::Wake`]): `data` is its `dsip-wake` data as the system delivered it.
    OpenWake {
        /// The push's data.
        data: serde_json::Value,
    },
    /// Delete one message of a conversation, on this device only (the others keep theirs).
    DeleteMessage {
        /// The conversation's group id.
        conversation: String,
        /// The message's id ([`MessageView::id`](crate::MessageView)).
        id: String,
    },
    /// Delete a conversation's messages on this device. A direct conversation is no longer listed until a message
    /// comes or goes in it again; a group conversation is left too ([`Command::Leave`]).
    DeleteConversation {
        /// The group id.
        conversation: String,
    },
    /// Delete one call from the call history.
    ForgetCall {
        /// The call's session id ([`CallRecord::session`](crate::CallRecord)).
        session: String,
    },
    /// Delete the whole call history.
    ClearHistory,
    /// A conversation's messages, oldest first.
    Thread {
        /// Its group id.
        conversation: String,
    },
    /// The user has read a conversation, through the message `through` or all of it: this identity's other devices are
    /// told, and the other members only when the user lets them know ([`Settings::read_receipts`](crate::Settings)).
    ///
    /// Spec: M§10.3, M§10.5.
    Read {
        /// Its group id.
        conversation: String,
        /// The last message read; without it, the last there is.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        through: Option<String>,
    },
    /// A device was added ([`pairing`](crate::pairing)): show it, and bring it into this identity's conversations.
    DeviceAdded,
    /// Remove another device of this identity: its delegation is revoked at the relay and the mailbox, it is taken out
    /// of every conversation, and the keys it shared are replaced. It keeps what it has already. Only on a device that
    /// holds the identity key.
    ///
    /// Spec: §7.4 "Revocation", §7.3 "After a device is revoked"; M§12.4.
    RemoveDevice {
        /// Its DID.
        device: String,
        /// Why (§7.4): `lost`, `compromised`, `retired`, …
        reason: String,
    },
    /// After the answer, every [`Change`](crate::Change), one per line, until the client goes (control socket only).
    Subscribe,
    /// Stop the app.
    Quit,
}

/// The answer to a [`Command`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "response")]
pub enum Response {
    /// Done.
    Ok,
    /// The state, for [`Command::State`].
    State {
        /// The state.
        state: Box<State>,
    },
    /// The call placed or acted on.
    Call {
        /// The app's call id.
        call: u64,
    },
    /// The call was not placed: the key it would be sealed to was not found (§10.4, spec-gap 257). The user is asked:
    /// give up, try again, or [`Command::CallInClear`]. The app never chooses for them, nor remembers the choice.
    KeyNotFound {
        /// The DID called.
        to: String,
    },
    /// The conversation a message went to.
    Conversation {
        /// Its group id.
        conversation: String,
    },
    /// How many grants [`Command::RevokeGrants`] withdrew.
    Revoked {
        /// How many.
        count: usize,
    },
    /// A conversation's messages, for [`Command::Thread`].
    Thread {
        /// Oldest first.
        messages: Vec<crate::MessageView>,
    },
    /// What a push said, for [`Command::OpenWake`] (W§5.3, W§6): its `kind` (`call`, `call-ended`, `message`), the
    /// `waker` to bind to, the call's `session`, and for a call the caller as the relay's sealed hint names them: a
    /// claim, to show until the invite arrives and verifies.
    Wake {
        /// `call`, `call-ended`, `message`.
        kind: String,
        /// The relay or mailbox that woke it.
        waker: String,
        /// The call's session.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        session: Option<String>,
        /// The caller's device, from the hint.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        from: Option<String>,
        /// The identity the caller's device acts for, from the hint.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        on_behalf_of: Option<String>,
    },
    /// A recording, stopped ([`Command::StopRecording`]).
    Recorded {
        /// Its Ogg/Opus file.
        path: String,
        /// Its length, milliseconds.
        duration_ms: u64,
    },
    /// Whether to offer a voicemail ([`Command::VoicemailOffer`]), and its limit.
    Voicemail {
        /// Offer it.
        offer: bool,
        /// The callee's limit, seconds (M§4.2 `voicemail.max_duration_s`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_duration_s: Option<u32>,
    },
    /// Not done, and why.
    Error {
        /// Why.
        message: String,
    },
}

impl Response {
    /// An error response.
    pub fn error(message: impl Into<String>) -> Response {
        Response::Error { message: message.into() }
    }
}
