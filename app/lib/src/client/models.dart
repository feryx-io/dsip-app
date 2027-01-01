/// The app's state as `dsip-app` sends it (its `State`, `CallView`, … as JSON): read only, never applied to here.
/// `test/fixtures/state.json` is made by `dsip-app`'s own test, so these readers and the Rust types cannot drift.
library;

/// Who this app is.
class Me {
  const Me({required this.identity, required this.device, required this.displayName, this.holdsKey = false});
  final String identity;
  final String device;
  final String displayName;

  /// This device holds the identity key: it can add devices and remove them.
  final bool holdsKey;

  factory Me.fromJson(Map<String, dynamic> j) => Me(
    identity: j['identity'] as String,
    device: j['device'] as String,
    displayName: j['display_name'] as String,
    holdsKey: j['holds_key'] as bool? ?? false,
  );
}

/// Another device of this identity, on a device that holds the identity key.
class DeviceView {
  const DeviceView({required this.device, this.name, required this.check, required this.addedAt});
  final String device;

  /// The name it gave itself when it joined.
  final String? name;

  /// Its check code, as both screens showed it then.
  final String check;

  /// When it was added, unix seconds.
  final int addedAt;

  factory DeviceView.fromJson(Map<String, dynamic> j) => DeviceView(
    device: j['device'] as String,
    name: j['name'] as String?,
    check: j['check'] as String,
    addedAt: j['added_at'] as int,
  );
}

enum Direction { outgoing, incoming }

/// Where a call is: `calling`, `ringing`, `answered` (with `answeredBy`), `ended` (with `reason`).
class CallState {
  const CallState(this.name, {this.answeredBy, this.reason});
  final String name;
  final String? answeredBy;
  final String? reason;

  bool get ended => name == 'ended';
  bool get answered => name == 'answered';

  factory CallState.fromJson(Map<String, dynamic> j) =>
      CallState(j['state'] as String, answeredBy: j['answered_by'] as String?, reason: j['reason'] as String?);
}

class CallView {
  const CallView({
    required this.id,
    required this.session,
    required this.peer,
    this.peerName,
    required this.direction,
    required this.state,
    required this.muted,
    this.held = false,
    this.heldByThem = false,
    required this.media,
    this.pqMedia = false,
    this.encryption,
    this.via,
    this.error,
    this.sound,
    this.video = false,
    this.camera = false,
    this.farVideo = false,
    this.videoOffered = false,
    this.inClear = false,
    this.waiting = false,
    this.cameraWanted = false,
    this.videoAsked = false,
    this.videoRefused = false,
    this.pictures,
  });
  final int id;
  final String session;
  final String peer;
  final String? peerName;
  final Direction direction;
  final CallState state;
  final bool muted;

  /// Held here: neither heard nor spoken on until it is resumed.
  final bool held;

  /// The other side holds it: what comes is what it plays.
  final bool heldByThem;
  final bool media;

  /// The media keys also take a secret each side sealed to the other (WebRTC Media Binding §7.1): a recording of the
  /// call does not open once the DTLS key exchange falls. False with a peer that sent none.
  final bool pqMedia;

  /// What encrypts the call's media, as the two apps' media stacks negotiated it; null until the keys are in.
  final CallEncryption? encryption;
  final String? via;
  final String? error;

  /// What its sound did on this device, while it rings back or has the devices.
  final CallSound? sound;

  /// It carries video: offered with it, and the answer took it.
  final bool video;

  /// This side's camera sends to it.
  final bool camera;

  /// The far end's pictures are coming in. Without, no picture of theirs is shown (not the last one that came).
  final bool farVideo;

  /// The caller offers video: known while the call rings.
  final bool videoOffered;

  /// What was sent for the call before its answer went out unsealed: who runs the relays on the way can read who calls
  /// whom. Shown for as long as the call lasts; its sound and pictures are encrypted all the same.
  final bool inClear;

  /// Placed here a few seconds ago, with nothing from the other side's phone yet.
  final bool waiting;

  /// This side chose video for the call (placed it as a video call, answered it with video, or added video to it): its camera
  /// goes on with the video. Where the far end added the video, the camera stays off until it is turned on.
  final bool cameraWanted;

  /// This side asked to add video, and the far end has not answered yet.
  final bool videoAsked;

  /// This side asked to add video, and the far end did not take it; the call goes on.
  final bool videoRefused;

  /// What its video did on this device, while it has video.
  final CallPictures? pictures;

  /// Ringing here: waiting on the user to answer or decline.
  bool get ringingHere => direction == Direction.incoming && state.name == 'ringing';

  factory CallView.fromJson(Map<String, dynamic> j) => CallView(
    id: j['id'] as int,
    session: j['session'] as String,
    peer: j['peer'] as String,
    peerName: j['peer_name'] as String?,
    direction: Direction.values.byName(j['direction'] as String),
    state: CallState.fromJson(j['state'] as Map<String, dynamic>),
    muted: j['muted'] as bool,
    held: j['held'] as bool? ?? false,
    heldByThem: j['held_by_them'] as bool? ?? false,
    media: j['media'] as bool,
    pqMedia: j['pq_media'] as bool? ?? false,
    encryption: j['encryption'] == null ? null : CallEncryption.fromJson(j['encryption'] as Map<String, dynamic>),
    via: j['via'] as String?,
    video: j['video'] as bool? ?? false,
    camera: j['camera'] as bool? ?? false,
    farVideo: j['far_video'] as bool? ?? false,
    videoOffered: j['video_offered'] as bool? ?? false,
    inClear: j['in_clear'] as bool? ?? false,
    waiting: j['waiting'] as bool? ?? false,
    cameraWanted: j['camera_wanted'] as bool? ?? false,
    videoAsked: j['video_asked'] as bool? ?? false,
    videoRefused: j['video_refused'] as bool? ?? false,
    error: j['error'] as String?,
    sound: j['sound'] == null ? null : CallSound.fromJson(j['sound'] as Map<String, dynamic>),
    pictures: j['pictures'] == null ? null : CallPictures.fromJson(j['pictures'] as Map<String, dynamic>),
  );
}

/// What encrypts a call's media (`dsip-app`'s `CallEncryption`): the SRTP profile that encrypts the packets and the
/// DTLS handshake that agreed the keys, by the names the media stack gives them (WebRTC Media Binding §7).
class CallEncryption {
  const CallEncryption({required this.srtpProfile, required this.dtlsVersion, required this.dtlsCipher});
  final String srtpProfile;
  final String dtlsVersion;
  final String dtlsCipher;

  /// The cipher on the media packets as people write it (`AES-256-GCM`); a profile not known here by its own name.
  String get cipher => switch (srtpProfile) {
    'SRTP_AEAD_AES_256_GCM' => 'AES-256-GCM',
    'SRTP_AEAD_AES_128_GCM' => 'AES-128-GCM',
    'SRTP_AES128_CM_HMAC_SHA1_80' => 'AES-128-CTR, HMAC-SHA1-80',
    'SRTP_AES128_CM_HMAC_SHA1_32' => 'AES-128-CTR, HMAC-SHA1-32',
    _ => srtpProfile,
  };

  /// The key exchange: the DTLS version (`DTLSv1.2` as `DTLS 1.2`) and its cipher suite.
  String get exchange => '${dtlsVersion.replaceFirst(RegExp(r'^DTLSv'), 'DTLS ')} $dtlsCipher';

  factory CallEncryption.fromJson(Map<String, dynamic> j) => CallEncryption(
    srtpProfile: j['srtp_profile'] as String,
    dtlsVersion: j['dtls_version'] as String,
    dtlsCipher: j['dtls_cipher'] as String,
  );
}

/// A video call's pictures on this device, counted (`dsip-app`'s `CallPictures`): this side's camera to the network,
/// the far end's from the network to the screen; the first stage that stops counting is where the picture stops.
class CallPictures {
  const CallPictures({required this.captured, required this.sent, required this.received, required this.shown, this.stalled, this.report, this.errors});
  final int captured;
  final int sent;
  final int received;
  final int shown;

  /// The stage that stopped counting while it should have: `captured`, `sent` or `shown`. Only then are they shown.
  final String? stalled;

  /// While `shown` stalled: what became of the frames received, in the decoder's own words (not translated).
  final String? report;

  /// Why this call's camera or picture would not start, a reason a line in the host's own words (not translated).
  /// Shown with the counts whether or not a stage stalled; the camera's are gone once it opens.
  final String? errors;

  factory CallPictures.fromJson(Map<String, dynamic> j) => CallPictures(
    captured: j['captured'] as int,
    sent: j['sent'] as int,
    received: j['received'] as int,
    shown: j['shown'] as int,
    stalled: j['stalled'] as String?,
    report: j['report'] as String?,
    errors: j['errors'] as String?,
  );
}

/// A call's sound on this device, counted (`dsip-app`'s `CallSound`): each stage feeds the next, so the first that
/// stays at 0, or an error, is where the sound stops.
class CallSound {
  const CallSound({
    required this.mic,
    required this.sent,
    required this.heard,
    required this.decoded,
    required this.played,
    required this.ringback,
    this.micError,
    this.speakerError,
    this.stalled,
  });
  final int mic;
  final int sent;
  final int heard;
  final int decoded;
  final int played;
  final int ringback;
  final String? micError;
  final String? speakerError;
  /// The stage that stopped counting while the call went on: where its sound stops.
  final String? stalled;

  /// Whether anything went wrong: only then is the sound shown.
  bool get troubled => stalled != null || micError != null || speakerError != null;

  factory CallSound.fromJson(Map<String, dynamic> j) => CallSound(
    mic: j['mic'] as int,
    sent: j['sent'] as int,
    heard: j['heard'] as int,
    decoded: j['decoded'] as int,
    played: j['played'] as int,
    ringback: j['ringback'] as int,
    micError: j['mic_error'] as String?,
    speakerError: j['speaker_error'] as String?,
    stalled: j['stalled'] as String?,
  );
}

class AudioDevice {
  const AudioDevice({required this.id, required this.name, required this.kind, required this.isDefault});
  final String id;
  final String name;
  final String kind;
  final bool isDefault;

  factory AudioDevice.fromJson(Map<String, dynamic> j) => AudioDevice(
    id: j['id'] as String,
    name: j['name'] as String,
    kind: j['kind'] as String,
    isDefault: j['default'] as bool,
  );
}

class AudioState {
  const AudioState({required this.host, required this.devices, this.input, this.output});

  /// `system`, `tone` or `none`.
  final String host;
  final List<AudioDevice> devices;

  /// The microphone and speaker chosen (device ids); null: the system's default.
  final String? input;
  final String? output;

  factory AudioState.fromJson(Map<String, dynamic> j) => AudioState(
    host: j['host'] as String,
    devices: [for (final d in j['devices'] as List) AudioDevice.fromJson(d as Map<String, dynamic>)],
    input: j['input'] as String?,
    output: j['output'] as String?,
  );
}

class ConversationView {
  const ConversationView({
    required this.group,
    required this.conversation,
    required this.kind,
    this.peer,
    required this.members,
    required this.pending,
    this.unread = 0,
    this.lastAt,
    this.closed = false,
  });
  final String group;
  final String conversation;
  final String kind;
  final String? peer;
  final List<String> members;
  final int pending;

  /// Messages of others not read yet, on any of this identity's devices.
  final int unread;

  /// When its latest message was sent (Unix seconds); null with no message.
  final int? lastAt;

  /// The other one left and gave no permission since: nothing can be sent to them until they do.
  final bool closed;

  /// It, called [group] here.
  ConversationView called(String group) => ConversationView(
    group: group,
    conversation: conversation,
    kind: kind,
    peer: peer,
    members: members,
    pending: pending,
    unread: unread,
    lastAt: lastAt,
    closed: closed,
  );

  factory ConversationView.fromJson(Map<String, dynamic> j) => ConversationView(
    group: j['group'] as String,
    conversation: j['conversation'] as String,
    kind: j['kind'] as String,
    peer: j['peer'] as String?,
    members: [for (final m in j['members'] as List) m as String],
    pending: j['pending'] as int,
    unread: j['unread'] as int? ?? 0,
    lastAt: j['last_at'] as int?,
    closed: j['closed'] as bool? ?? false,
  );
}

/// A profile card someone sent (core §19.4): the name and picture they ask to be shown as. Their own claim, never
/// verified: a screen that shows any of it says so.
class ProfileCard {
  const ProfileCard({this.name, this.picture});
  final String? name;

  /// The picture's file on this device (a small JPEG or PNG).
  final String? picture;

  factory ProfileCard.fromJson(Map<String, dynamic> j) =>
      ProfileCard(name: j['name'] as String?, picture: j['picture'] as String?);
}

/// This identity's own card: its picture, and whether the card is sent. Both choices are off until turned on.
class Profile {
  const Profile({this.picture, this.withIntroductions = false, this.withGrants = false});

  /// The picture's file on this device.
  final String? picture;

  /// Sent with the introductions this identity sends.
  final bool withIntroductions;

  /// Sent with the requests this identity accepts.
  final bool withGrants;

  factory Profile.fromJson(Map<String, dynamic> j) => Profile(
    picture: j['picture'] as String?,
    withIntroductions: j['with_introductions'] as bool? ?? false,
    withGrants: j['with_grants'] as bool? ?? false,
  );
}

class RequestView {
  const RequestView({required this.id, required this.from, this.name, this.purpose, this.card});
  final String id;
  final String from;

  /// The name it gives (a claim, not verified).
  final String? name;

  /// What it says: why it asks.
  final String? purpose;

  /// The profile card it came with: shown with the request only, as unverified.
  final ProfileCard? card;

  factory RequestView.fromJson(Map<String, dynamic> j) => RequestView(
    id: j['id'] as String,
    from: j['from'] as String,
    name: j['name'] as String?,
    purpose: j['purpose'] as String?,
    card: j['card'] == null ? null : ProfileCard.fromJson(j['card'] as Map<String, dynamic>),
  );
}

/// An introduction this identity sent.
class Introduced {
  const Introduced({required this.to, this.name, required this.purpose, required this.sentAt, required this.accepted});
  final String to;

  /// What the user calls them: their contact's name once they accept.
  final String? name;
  final String purpose;

  /// Unix seconds.
  final int sentAt;
  final bool accepted;

  factory Introduced.fromJson(Map<String, dynamic> j) => Introduced(
    to: j['to'] as String,
    name: j['name'] as String?,
    purpose: j['purpose'] as String,
    sentAt: j['sent_at'] as int,
    accepted: j['accepted'] as bool,
  );
}

class Messaging {
  const Messaging({
    this.mailbox,
    required this.connected,
    required this.conversations,
    required this.requests,
    this.introduced = const [],
    this.admission,
    this.deviceExpires,
    this.deviceRemoved = false,
  });

  /// The identity removed this device: it works again only when it is added again.
  final bool deviceRemoved;

  /// When this device's place in its identity runs out, unix seconds, while it has not been renewed.
  final int? deviceExpires;
  final String? mailbox;
  final bool connected;

  /// The mailbox enrols only by admission code and does not serve this identity yet: `required`, `refused`,
  /// `rate-limited` or `full` (`dsip-app`'s `Messaging::admission`).
  final String? admission;
  final List<ConversationView> conversations;
  final List<RequestView> requests;

  /// The introductions sent, oldest first.
  final List<Introduced> introduced;

  /// This, with [conversations] in place of its own.
  Messaging withConversations(List<ConversationView> conversations) => Messaging(
    mailbox: mailbox,
    connected: connected,
    conversations: conversations,
    requests: requests,
    introduced: introduced,
    admission: admission,
    deviceExpires: deviceExpires,
    deviceRemoved: deviceRemoved,
  );

  factory Messaging.fromJson(Map<String, dynamic> j) => Messaging(
    mailbox: j['mailbox'] as String?,
    connected: j['connected'] as bool? ?? false,
    conversations: [
      for (final c in j['conversations'] as List? ?? const []) ConversationView.fromJson(c as Map<String, dynamic>),
    ],
    requests: [for (final r in j['requests'] as List? ?? const []) RequestView.fromJson(r as Map<String, dynamic>)],
    introduced: [for (final i in j['introduced'] as List? ?? const []) Introduced.fromJson(i as Map<String, dynamic>)],
    admission: j['admission'] as String?,
    deviceExpires: j['device_expires'] as int?,
    deviceRemoved: j['device_removed'] as bool? ?? false,
  );
}

/// A call that ended, as the call history keeps it.
class CallRecord {
  const CallRecord({
    required this.session,
    required this.peer,
    this.peerName,
    required this.direction,
    required this.answered,
    required this.reason,
    required this.endedAt,
    this.durationS,
    this.video = false,
  });

  /// The call's session id: what `forget_call` names.
  final String session;
  final String peer;
  final String? peerName;
  final Direction direction;
  final bool answered;
  final String reason;

  /// Unix seconds.
  final int endedAt;

  /// How long it was up, seconds, from its answer to its end: none for a call that was not answered.
  final int? durationS;

  /// A video call: it carried video, or was placed here asking for it.
  final bool video;

  /// A call that came in and was not answered: not declined here, nor answered on another device.
  bool get missed =>
      direction == Direction.incoming &&
      !answered &&
      !const {'user.declined', 'session.answered-elsewhere', 'session.already-answered'}.contains(reason);

  factory CallRecord.fromJson(Map<String, dynamic> j) => CallRecord(
    session: j['session'] as String,
    peer: j['peer'] as String,
    peerName: j['peer_name'] as String?,
    direction: Direction.values.byName(j['direction'] as String),
    answered: j['answered'] as bool,
    reason: j['reason'] as String,
    endedAt: j['ended_at'] as int,
    durationS: j['duration_s'] as int?,
    video: j['video'] as bool? ?? false,
  );
}

class PresenceView {
  const PresenceView({required this.identity, this.state, this.token, this.source, this.unreadable = 0});
  final String identity;
  final String? state;
  final String? token;
  final String? source;
  final int unreadable;

  factory PresenceView.fromJson(Map<String, dynamic> j) => PresenceView(
    identity: j['identity'] as String,
    state: j['state'] as String?,
    token: j['token'] as String?,
    source: j['source'] as String?,
    unreadable: j['unreadable'] as int? ?? 0,
  );
}

class PresenceState {
  const PresenceState({this.mine, required this.following, this.sharing = const [], this.again = const []});
  final String? mine;
  final List<PresenceView> following;

  /// The identities that hold a live grant of ours: those "stop sharing" has something to withdraw from.
  final List<String> sharing;

  /// The identities we stopped sharing with that can be given a grant again without introducing themselves: those
  /// "share with them again" works for.
  final List<String> again;

  factory PresenceState.fromJson(Map<String, dynamic> j) => PresenceState(
    mine: j['mine'] as String?,
    following: [for (final p in j['following'] as List? ?? const []) PresenceView.fromJson(p as Map<String, dynamic>)],
    sharing: [for (final i in j['sharing'] as List? ?? const []) i as String],
    again: [for (final i in j['again'] as List? ?? const []) i as String],
  );
}

/// What a held call plays: `none`, `own` (the app's piece), or `file`, one the user chose, called [name].
class HoldMusic {
  const HoldMusic(this.play, {this.name});
  final String play;
  final String? name;

  factory HoldMusic.fromJson(Map<String, dynamic> j) => HoldMusic(j['play'] as String? ?? 'own', name: j['name'] as String?);
}

/// An identity blocked on this device.
class BlockedView {
  const BlockedView({required this.identity, required this.since, this.name, this.conversations = const []});
  final String identity;

  /// The name it gave itself: a claim, not verified.
  final String? name;

  /// Unix seconds.
  final int since;

  /// The conversations left on blocking it, by group id, while their messages are kept.
  final List<String> conversations;

  factory BlockedView.fromJson(Map<String, dynamic> j) => BlockedView(
    identity: j['identity'] as String,
    name: j['name'] as String?,
    since: j['since'] as int,
    conversations: [for (final c in j['conversations'] as List? ?? const []) c as String],
  );
}

/// The whole state.
class AppState {
  const AppState({
    required this.me,
    required this.relay,
    required this.calls,
    required this.audio,
    required this.messaging,
    required this.presence,
    this.video = false,
    this.names = const {},
    this.history = const [],
    this.voice = const VoiceState(),
    this.holdMusic = const HoldMusic('own'),
    this.profile = const Profile(),
    this.cards = const {},
    this.blocked = const [],
    this.devices = const [],
    this.account = '',
    this.prefix,
  });

  /// The account of this install it is the state of; empty where nobody said.
  final String account;

  /// What this account's conversations are named with here; null for the first account's, named by their group alone.
  final String? prefix;

  /// [id] of this account's, told from another account's of the same id: two accounts may have one group, one contact
  /// or both ends of one call.
  String own(String id) => prefix == null ? id : '$prefix/$id';

  /// This as [account]'s: its conversations are named `prefix/group` when there is a [prefix], as the bridge names them.
  AppState of(String account, {String? prefix}) => AppState(
    me: me,
    relay: relay,
    calls: calls,
    audio: audio,
    messaging: prefix == null
        ? messaging
        : messaging.withConversations([for (final c in messaging.conversations) c.called('$prefix/${c.group}')]),
    presence: presence,
    video: video,
    names: names,
    history: history,
    voice: voice,
    holdMusic: holdMusic,
    profile: profile,
    cards: cards,
    blocked: blocked,
    devices: devices,
    account: account,
    prefix: prefix,
  );

  /// This identity's other devices, the one added last first; only where [Me.holdsKey].
  final List<DeviceView> devices;

  /// The app makes and takes video calls here: it has a camera and H.264.
  final bool video;
  final Me me;
  final String relay;

  /// In id order: the latest last.
  final List<CallView> calls;
  final AudioState audio;
  final Messaging messaging;
  final PresenceState presence;

  /// The names this device's user gave identities, by identity (`set_name`): the app's own address book.
  final Map<String, String> names;

  /// The calls that ended, oldest first, kept across restarts.
  final List<CallRecord> history;

  /// A voice message or voicemail being recorded, and what plays.
  final VoiceState voice;

  /// What the other side hears while this identity holds a call.
  final HoldMusic holdMusic;

  /// This identity's own profile card: its picture, and whether it is sent.
  final Profile profile;

  /// The profile cards contacts sent, by identity: each its sender's claim, not verified.
  final Map<String, ProfileCard> cards;

  /// The identities blocked on this device, the one blocked last last.
  final List<BlockedView> blocked;

  /// Whether [did] is blocked.
  bool blocks(String did) => blocked.any((b) => b.identity == did);

  /// What to call [did]: the name the user gave it, else the name it [offered] (a caller's own, unchecked), else the
  /// identity, shortened.
  String nameOf(String did, {String? offered}) => names[did] ?? offered ?? shortDid(did);

  /// Whether [did] has a name of the user's, or [offered] one, so that the identity is worth showing beside it.
  bool named(String did, {String? offered}) => names.containsKey(did) || offered != null;

  /// Calls not ended, the latest first.
  List<CallView> get live => calls.where((c) => !c.state.ended).toList().reversed.toList();

  factory AppState.fromJson(Map<String, dynamic> j) => AppState(
    me: Me.fromJson(j['me'] as Map<String, dynamic>),
    relay: j['relay'] as String,
    calls: [for (final c in j['calls'] as List) CallView.fromJson(c as Map<String, dynamic>)],
    audio: AudioState.fromJson(j['audio'] as Map<String, dynamic>),
    video: j['video'] as bool? ?? false,
    messaging: Messaging.fromJson(j['messaging'] as Map<String, dynamic>),
    presence: PresenceState.fromJson(j['presence'] as Map<String, dynamic>? ?? const {}),
    names: (j['names'] as Map<String, dynamic>? ?? const {}).cast<String, String>(),
    history: [for (final c in j['history'] as List? ?? const []) CallRecord.fromJson(c as Map<String, dynamic>)],
    voice: VoiceState.fromJson(j['voice'] as Map<String, dynamic>? ?? const {}),
    holdMusic: HoldMusic.fromJson(j['hold_music'] as Map<String, dynamic>? ?? const {}),
    profile: Profile.fromJson(j['profile'] as Map<String, dynamic>? ?? const {}),
    cards: {
      for (final MapEntry(:key, :value) in (j['cards'] as Map<String, dynamic>? ?? const {}).entries)
        key: ProfileCard.fromJson(value as Map<String, dynamic>),
    },
    blocked: [for (final b in j['blocked'] as List? ?? const []) BlockedView.fromJson(b as Map<String, dynamic>)],
    devices: [for (final d in j['devices'] as List? ?? const []) DeviceView.fromJson(d as Map<String, dynamic>)],
  );
}

/// Recording and playing voice messages and voicemail.
class VoiceState {
  const VoiceState({this.recording, this.playing});

  /// The recording, under way or stopped at its limit and waiting to be sent or dropped.
  final Recording? recording;

  /// The file playing.
  final String? playing;

  factory VoiceState.fromJson(Map<String, dynamic> j) => VoiceState(
    recording: j['recording'] == null ? null : Recording.fromJson(j['recording'] as Map<String, dynamic>),
    playing: j['playing'] as String?,
  );
}

/// A recording ([VoiceState.recording]).
class Recording {
  const Recording({required this.running, required this.startedAt, this.maxMs, this.durationMs});

  /// Under way; false: it stopped (at its limit, or for a call) and waits to be sent or dropped.
  final bool running;

  /// Unix seconds.
  final int startedAt;

  /// Where it stops by itself (a voicemail's limit).
  final int? maxMs;

  /// Its length, once stopped.
  final int? durationMs;

  factory Recording.fromJson(Map<String, dynamic> j) => Recording(
    running: j['running'] as bool,
    startedAt: j['started_at'] as int,
    maxMs: j['max_ms'] as int?,
    durationMs: j['duration_ms'] as int?,
  );
}

/// [json], a change or a response of an account's, with its conversations named `prefix/group`, as [AppState.of] does.
Map<String, dynamic> withPrefix(Map<String, dynamic> json, String prefix) {
  Map<String, dynamic> named(Map<String, dynamic> j) =>
      j['conversation'] is String ? {...j, 'conversation': '$prefix/${j['conversation']}'} : j;
  return {
    ...named(json),
    if (json['message'] case final Map<String, dynamic> m) 'message': named(m),
    if (json['messages'] case final List all) 'messages': [for (final m in all) named(m as Map<String, dynamic>)],
  };
}

/// One update from the app: an account's state, after the change it names (none for the first); or that the account did
/// not start.
class Update {
  const Update(AppState this._state, this.change, {this.account}) : failed = null;
  const Update._failed(this.account, String this.failed) : _state = null, change = null;
  final AppState? _state;

  /// The state; none of an account that [failed].
  AppState get state => _state!;

  /// The account it is of; null where the app named none (the only one).
  final String? account;

  /// Why the account did not start; null when it did.
  final String? failed;

  /// The change's JSON (`{"change": "call_added", …}`), or null.
  final Map<String, dynamic>? change;

  String? get kind => change?['change'] as String?;

  /// This as [account]'s, its conversations named with [prefix] ([AppState.of]).
  Update of(String account, {String? prefix}) => Update(
    state.of(account, prefix: prefix),
    prefix == null || change == null ? change : withPrefix(change!, prefix),
    account: account,
  );

  factory Update.fromJson(Map<String, dynamic> j) => j['failed'] is String
      ? Update._failed(j['account'] as String?, j['failed'] as String)
      : Update(
          AppState.fromJson(j['state'] as Map<String, dynamic>),
          j['change'] as Map<String, dynamic>?,
          account: j['account'] as String?,
        );
}

/// A message in a conversation.
class MessageView {
  const MessageView({
    required this.conversation,
    required this.id,
    required this.from,
    required this.mine,
    required this.kind,
    this.text,
    required this.sentAt,
    this.name,
    this.contentType,
    this.size,
    this.path,
    this.purpose,
    this.durationMs,
    this.session,
    this.status,
    this.contact,
    this.waits,
    this.showable = false,
  });

  /// The attachment is fetched only when the user asks for it.
  final FileWaits? waits;

  /// The attachment is a picture, here, and not too large to show.
  final bool showable;

  /// The conversation's group id.
  final String conversation;
  final String id;
  final String from;
  final bool mine;

  /// `text`, `audio`, …
  final String kind;
  final String? text;

  /// Unix seconds, the sender's clock.
  final int sentAt;

  /// An attachment's name, media type and size.
  final String? name;
  final String? contentType;
  final int? size;

  /// An attachment's file on this device, once fetched.
  final String? path;

  /// Why it was sent: an `audio`'s `voice` or `voicemail`, an attachment's `attachment`.
  final String? purpose;

  /// An `audio`'s length.
  final int? durationMs;

  /// A voicemail's call.
  final String? session;

  /// How far a message sent from here has got: `pending`, `sent` (its hub took it), `delivered` (a device of theirs
  /// has it), `read` (they said so). Null for a message that came in.
  final String? status;

  /// A shared contact's identity (kind `contact`); [name] is what its sender calls it.
  final String? contact;

  /// A voice message or a voicemail: played where it is shown.
  bool get audio => kind == 'audio';

  /// Left after a call that was not answered.
  bool get voicemail => purpose == 'voicemail';

  /// Whether it carries a file (an `image`, a `file`, or a kind with a media type).
  bool get attachment => contentType != null || kind == 'image' || kind == 'file';

  MessageView withPath(String path, {bool showable = false}) => _with(path: path, showable: showable);

  /// Waiting for the user to ask for its attachment, or with null being fetched.
  MessageView withWaits(FileWaits? waits) => _with(waits: () => waits);

  MessageView withStatus(String status) => _with(status: status);

  MessageView _with({String? path, String? status, bool? showable, FileWaits? Function()? waits}) => MessageView(
    conversation: conversation,
    id: id,
    from: from,
    mine: mine,
    kind: kind,
    text: text,
    sentAt: sentAt,
    name: name,
    contentType: contentType,
    size: size,
    path: path ?? this.path,
    purpose: purpose,
    durationMs: durationMs,
    session: session,
    status: status ?? this.status,
    contact: contact,
    waits: path != null ? null : (waits == null ? this.waits : waits()),
    showable: showable ?? this.showable,
  );

  factory MessageView.fromJson(Map<String, dynamic> j) => MessageView(
    conversation: j['conversation'] as String,
    id: j['id'] as String,
    from: j['from'] as String,
    mine: j['mine'] as bool,
    kind: j['kind'] as String,
    text: j['text'] as String?,
    sentAt: j['sent_at'] as int,
    name: j['name'] as String?,
    contentType: j['content_type'] as String?,
    size: j['size'] as int?,
    path: j['path'] as String?,
    purpose: j['purpose'] as String?,
    durationMs: j['duration_ms'] as int?,
    session: j['session'] as String?,
    status: j['status'] as String?,
    contact: j['contact'] as String?,
    waits: j['waits'] == null ? null : FileWaits.fromJson(j['waits'] as Map<String, dynamic>),
    showable: j['showable'] as bool? ?? false,
  );
}

/// An attachment not fetched by itself (`dsip-app`'s `FileWaits`): where it is, and its size in bytes.
class FileWaits {
  const FileWaits({required this.host, required this.size});
  final String host;
  final int size;

  factory FileWaits.fromJson(Map<String, dynamic> j) => FileWaits(host: j['host'] as String, size: j['size'] as int);
}

/// A DID short enough for a list: its method and the start and end of its key.
String shortDid(String did) {
  final i = did.lastIndexOf(':');
  final key = i < 0 ? did : did.substring(i + 1);
  final method = i < 0 ? '' : did.substring(0, i + 1);
  return key.length <= 14 ? did : '$method${key.substring(0, 8)}…${key.substring(key.length - 4)}';
}

/// A newer release than this copy (`dsip_app_bridge`'s `check_for_update`).
class UpdateInfo {
  const UpdateInfo({required this.version, required this.notes, required this.canInstall, this.reason, this.download});
  final String version;

  /// The release's page.
  final String notes;

  /// This copy can install it itself.
  final bool canInstall;

  /// Why not, when it cannot.
  final String? reason;

  /// The file to install by hand, when it cannot.
  final String? download;

  factory UpdateInfo.fromJson(Map<String, dynamic> j) => UpdateInfo(
    version: j['version'] as String,
    notes: j['notes'] as String,
    canInstall: j['can_install'] as bool,
    reason: j['reason'] as String?,
    download: j['download'] as String?,
  );
}
