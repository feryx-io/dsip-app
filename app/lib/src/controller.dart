import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart' show AppLifecycleListener, AppLifecycleState;

import '../l10n/app_localizations.dart';
import 'alerts.dart';
import 'client/client.dart';
import 'client/models.dart';
import 'invite_link.dart';
import 'mobile/calls.dart';
import 'mobile/platform.dart';
import 'pictures.dart';
import 'settings.dart';

/// The home screen's tabs, in order.
abstract final class Tabs {
  static const calls = 0;
  static const messages = 1;
  static const contacts = 2;
  static const presence = 3;
  static const me = 4;
  static const settings = 5;
}

/// The app as the screens see it: first run until there are settings, then the running app's state, one update at a
/// time. Every action is a `dsip-app` command; nothing here decides what the protocol does.
class Controller extends ChangeNotifier {
  Controller(this.client, this.store, {this.checkUpdates = false, this.mobile, this.alerter, void Function()? quit})
    : quit = quit ?? (() => exit(0)) {
    final mobile = this.mobile;
    if (mobile != null) {
      _system = SystemCalls(
        mobile,
        run: run,
        calls: () => state?.calls ?? const [],
        failed: (why) {
          error = why;
          notifyListeners();
        },
      );
      _opened = mobile.opened.listen((_) => _takeOpened());
      _locked = mobile.locked.listen(_setLocked);
      mobile.deviceLocked().then(_setLocked);
    }
  }

  StreamSubscription<void>? _opened;
  StreamSubscription<bool>? _locked;

  /// The phone is locked and the app shows over its lock screen, for a call: only the calls are shown, until the
  /// user unlocks it.
  bool locked = false;

  void _setLocked(bool on) {
    if (locked == on) return;
    locked = on;
    notifyListeners();
  }

  /// Ask the system to have the user unlock the phone.
  Future<void> unlock() async => mobile?.unlock();

  /// Go where a notification of the system's, tapped to come here, points (Android: one the core's message was told
  /// of by while no screen of the app ran).
  Future<void> _takeOpened() async {
    final payload = await mobile?.takeOpened();
    if (payload != null && payload.isNotEmpty) openAlert(payload);
  }

  /// The system's call screen and where a call's audio goes, on a phone.
  SystemCalls? _system;
  SystemCalls? get system => _system;

  final Client client;
  final SettingsStore store;

  /// The pictures the user gave contacts, kept in the app's folder.
  late final Pictures pictures = Pictures(Directory('${store.dir.path}${Platform.pathSeparator}pictures'));

  /// Give contact [did] the picture in [bytes] (an image file's), or with none take its picture away.
  Future<void> setPicture(String did, Uint8List? bytes) async {
    bytes == null ? await pictures.remove(did) : await pictures.set(did, bytes);
    notifyListeners();
  }

  /// The phone around the app, on Android and iOS; null on a desktop. A phone's app is updated by its store, not by
  /// itself.
  final MobilePlatform? mobile;

  /// Where alerts go while the app is not in front: the system's notifications; none in tests that do not look.
  final Alerter? alerter;

  /// Which alerts the user wants.
  AlertSettings alertSettings = const AlertSettings();

  /// The app is in front (its window focused, on a desktop): alerts are shown in it ([popup]), not by the system.
  bool foreground = true;

  /// The screens' strings, for alerts said outside a screen; set by the home screen.
  Strings? strings;

  /// The conversation open on the messages screen, if any.
  String? visibleConversation;

  /// An alert to show in the app once ([takePopup]): the app is in front, but not where it happened.
  Alert? popup;

  /// The system said no to the microphone: calls still ring and connect, but the other side hears nothing.
  bool microphoneRefused = false;

  /// The system lets a call ringing in on a locked phone show as a notification only ([MobilePlatform.callScreenAllowed]).
  bool callScreenOff = false;

  /// Asked at the start and each time the app is in front again: the user may have come back from the setting.
  Future<void> _checkCallScreen() async {
    final off = !(await mobile?.callScreenAllowed().catchError((Object _) => true) ?? true);
    if (off == callScreenOff) return;
    callScreenOff = off;
    notifyListeners();
  }

  /// Open the system's page where the user allows it.
  Future<void> openCallScreenSettings() async => mobile?.openCallScreenSettings();

  /// Look for a newer release half a minute after the start and every hour (the app does; tests do not).
  final bool checkUpdates;

  /// End this process, for an update to install: [exit] in the app.
  final void Function() quit;

  /// A newer release, once a check found one.
  UpdateInfo? update;

  /// The version the user said "Later" to: its banner is not shown again.
  String? updateDismissed;

  /// Where updating is: `idle`, `checking`, `latest` (a check found nothing newer), `downloading`, `failed`.
  String updateStatus = 'idle';

  /// How long the app is given to stop before an update is installed over it.
  Duration stopForInstall = const Duration(seconds: 5);

  /// Why the last check or update failed.
  String? updateError;

  Timer? _updateTimer;

  /// Null before the app runs (first run, or starting).
  AppState? state;

  /// Whether the app has settings to start from; null until [load] knows.
  bool? configured;

  /// The settings the app runs with (`dsip-app`'s `Settings` as JSON), as saved.
  Map<String, dynamic>? settings;

  /// The home screen's tab ([Tabs]): kept here, so that the app starting again (new settings) comes back to it.
  int tab = Tabs.calls;

  /// A conversation another screen asked the messages screen to open (its group id), until it does.
  String? openRequested;

  /// The introduction each new contact came with, by identity: its text, and whether it was theirs (a request
  /// accepted here) or this one's (accepted there). Shown at the top of the conversation with them, this run.
  final Map<String, ({String text, bool theirs})> introductions = {};

  /// Go to the tab [tab].
  void showTab(int tab) {
    this.tab = tab;
    notifyListeners();
  }

  /// Go to the messages, with the conversation [group] open.
  void showConversation(String group) {
    openRequested = group;
    showTab(Tabs.messages);
  }

  /// The latest command that failed, for the screen to show once.
  String? error;

  /// Why the app did not start from its saved settings, shown in place of the home screen until [retryStart] starts
  /// it; null while it starts or runs.
  String? startError;

  /// The first run is shown again, and says why: this device had joined an identity of DSIP 1.0 without its key,
  /// which the move to 2.0 could not carry over. Cleared once an identity is set up.
  bool setUpAgain = false;

  /// Something the app was told that the user should see once: a grant arrived, this identity was removed from a
  /// conversation (the change's JSON).
  Map<String, dynamic>? notice;

  /// The messages of the conversations opened, by group id, oldest first: loaded by [openThread], then kept up by
  /// the messages that arrive.
  final threads = <String, List<MessageView>>{};

  StreamSubscription<Update>? _updates;

  /// Read the settings; start the app when there are some.
  /// Says in the app's log when the app comes to the front and leaves it: a system that holds a hidden app back
  /// explains a step that took minutes.
  AppLifecycleListener? _lifecycle;

  Future<void> load() async {
    _lifecycle ??= AppLifecycleListener(onStateChange: (s) {
      client.log('app is ${s.name}');
      if (s == AppLifecycleState.resumed) {
        _networkIsBack();
        unawaited(_checkCallScreen());
      }
    });
    alertSettings = await AlertSettings.load(store.dir);
    unawaited(_checkCallScreen());
    await pictures.load();
    await alerter?.init(openAlert);
    final settings = this.settings = await store.load();
    configured = settings != null;
    notifyListeners();
    if (checkUpdates) {
      _updateTimer = Timer(const Duration(seconds: 30), () {
        checkForUpdate();
        _updateTimer = Timer.periodic(const Duration(hours: 1), (_) => checkForUpdate());
      });
    }
    if (settings != null) await _startOrSay(settings);
    await _takeOpened();
  }

  /// The app is in front again. A phone's system takes the network from an app in the background, so its
  /// connections may be lost and their redialling waiting out a backoff of up to a minute: they are dialled now.
  /// Nothing happens to a connection that is up, or while the app is stopped.
  void _networkIsBack() {
    if (state == null || restarting) return;
    unawaited(client.command({'command': 'reconnect'}).then((_) {}, onError: (_) {}));
  }

  /// Start the saved settings again after [startError].
  Future<void> retryStart() async {
    final s = settings;
    if (s == null) return;
    _startRetry?.cancel();
    startError = null;
    notifyListeners();
    await _startOrSay(s);
  }

  /// How long after a start that failed the next is tried, for as long as [startError] shows.
  static Duration startRetryEvery = const Duration(seconds: 5);
  Timer? _startRetry;

  /// A start failed: try again shortly without being asked, the reason left on the screen meanwhile. Most failures
  /// pass by themselves: no network for a moment as a phone wakes or changes networks, a relay starting again.
  void _retryStartLater() {
    _startRetry?.cancel();
    _startRetry = Timer(startRetryEvery, () async {
      final s = settings;
      if (s == null || startError == null || state != null || restarting) return;
      try {
        await _start(s);
        startError = null;
      } catch (e) {
        startError = '$e';
        _retryStartLater();
      }
      notifyListeners();
    });
  }

  /// [_start], its failure kept as [startError]: settings the app cannot start from (an identity whose key this
  /// device does not have) then say why instead of a spinner turning for ever.
  Future<void> _startOrSay(Map<String, dynamic> settings) async {
    try {
      await _start(settings);
    } catch (e) {
      if (await _movedAsideWithNothingMade(settings['identity'] as String?)) {
        // the settings name an identity that is no longer there, and nothing here can start from them: set up again
        this.settings = null;
        configured = false;
        setUpAgain = true;
      } else {
        startError = '$e';
        // a copy older than its servers stops here (a relay refuses its hello): the release that starts is looked
        // for now, not at the next timed check, and offered on this screen
        if (checkUpdates) unawaited(checkForUpdate());
        _retryStartLater();
      }
      notifyListeners();
    }
  }

  /// Whether the identity folder [dir] is gone and an install from DSIP 1.0 stands beside it, moved aside
  /// (`<folder>.dsip-1.0`, dsip-app's `keys::upgrade_from_1`): what starting leaves when this device had joined that
  /// identity without its key, so there was no seed to make the 2.0 identity from.
  Future<bool> _movedAsideWithNothingMade(String? dir) async {
    if (dir == null || dir.isEmpty) return false;
    try {
      final folder = Directory(dir);
      if (await File('${folder.path}${Platform.pathSeparator}identity.json').exists()) return false;
      final name = folder.uri.pathSegments.lastWhere((p) => p.isNotEmpty, orElse: () => '');
      if (name.isEmpty || !await folder.parent.exists()) return false;
      await for (final e in folder.parent.list()) {
        final n = e.uri.pathSegments.lastWhere((p) => p.isNotEmpty, orElse: () => '');
        if (e is Directory && n.startsWith('$name.dsip-1.0')) return true;
      }
    } on FileSystemException {
      // unreadable: the start's own failure is what is shown
    }
    return false;
  }

  /// First run: make the identity when [displayName] is given, or restore it from [restore] (a recovery code and its
  /// passphrase) under that name (else the settings name one that exists), save the settings, start.
  /// With [joinWelcome], the identity is another device's, joined by the pairing codes (A6).
  Future<void> setUp({
    required Map<String, dynamic> settings,
    String? displayName,
    (String, String)? restore,
    String? joinWelcome,
  }) async {
    final dir = settings['identity'] as String;
    if (joinWelcome != null) {
      await client.pairingFinish(dir, joinWelcome);
    } else if (restore != null) {
      await client.restoreIdentity(dir, restore.$1, restore.$2, displayName ?? '');
    } else if (displayName != null) {
      await client.initIdentity(dir, displayName);
    }
    await store.save(settings);
    this.settings = settings;
    configured = true;
    setUpAgain = false;
    await _start(settings);
  }

  /// Stop the app, save [settings], start it again with them: what changing the relay, mailbox or hints nodes takes.
  /// Calls up end. If it does not start, the state stays empty and [error] says why.
  /// [between] runs while the app is stopped (moving the identity, A6d); its failure is [error], and the app starts
  /// again as it was.
  Future<void> restart(Map<String, dynamic> settings, {Future<void> Function()? between}) async {
    // one at a time: a second asked for while the app is stopped would stop the one starting
    if (restarting) return;
    restarting = true;
    // each step with the time it took, in the app's log: where a slow restart spends its time
    final took = Stopwatch()..start();
    client.log('restart: begun');
    try {
      _dropUpdates();
      await client.stop();
      client.log('restart: stopped at ${took.elapsedMilliseconds} ms');
      state = null;
      startError = null;
      _system?.sync(const []);
      threads.clear();
      notifyListeners();
      if (between != null) {
        try {
          await between();
        } catch (e) {
          error = '$e';
        }
      }
      await store.save(settings);
      this.settings = settings;
      client.log('restart: settings saved at ${took.elapsedMilliseconds} ms');
      await _startOrSay(settings);
      client.log('restart: ${startError == null ? 'started' : 'did not start'} at ${took.elapsedMilliseconds} ms');
    } finally {
      restarting = false;
      notifyListeners();
    }
  }

  /// Stop listening to the app's updates, without waiting for it. The bridge's stream answers a cancel only when
  /// its next update arrives, which on a quiet phone is minutes away (a restart waited 78 s for it): the stop that
  /// follows sends that update.
  void _dropUpdates() {
    unawaited(_updates?.cancel());
    _updates = null;
  }

  /// Whether the app is stopped to start again with changed settings ([restart]): a few seconds, in which what
  /// would restart it again waits.
  bool restarting = false;

  /// Move the identity onto a domain of its own: the `did:web` of [plan] ([Client.webPrepare], checked by
  /// [Client.webCheck]), with the app stopped while it moves, and started again as it (A6d).
  Future<void> moveToWeb(Map<String, dynamic> plan) async {
    final s = settings;
    if (s == null) return;
    await restart(s, between: () async {
      await client.webMove(s['identity'] as String, plan);
    });
  }

  /// Use the microphone [input] and the speaker [output] (device ids; null: the system's default), and keep the
  /// choice in the settings for the next start.
  Future<void> chooseAudio({String? input, String? output}) async {
    final r = await run({'command': 'choose_audio', 'input': ?input, 'output': ?output});
    if (errorOf(r) != null || settings == null) return;
    final s = {...settings!}
      ..remove('audio_input')
      ..remove('audio_output');
    settings = {...s, 'audio_input': ?input, 'audio_output': ?output};
    await store.save(settings!);
  }

  /// Whether a call ringing here rings on the speaker (a desktop; on unless turned off).
  bool get ring => settings?['ring'] as bool? ?? true;

  /// Ring for a call ringing here or not, from now on, and keep the choice in the settings for the next start.
  Future<void> setRing(bool on) async {
    final r = await run({'command': 'ring', 'on': on});
    if (errorOf(r) != null || settings == null) return;
    settings = {...settings!, 'ring': on};
    notifyListeners();
    await store.save(settings!);
  }

  /// Whether a call from anyone rings; off unless turned on: a caller this identity has not accepted, and that has
  /// not accepted it, is refused and asked to introduce itself first (DSIP §19.4).
  bool get callsFromAnyone => settings?['calls_from_anyone'] as bool? ?? false;

  /// Let anyone's call ring or not, kept in the settings: the app starts again with it (its phone is told who may
  /// call when it starts), so this is not for while a call is up.
  Future<void> setCallsFromAnyone(bool on) async {
    final s = settings;
    if (s == null || inCall || restarting) return;
    // the switch stays where it was put while the app starts again, which takes a few seconds
    final chosen = settings = {...s, 'calls_from_anyone': on};
    client.log('setting: calls from anyone ${on ? 'on' : 'off'}');
    notifyListeners();
    await restart(chosen);
  }

  /// Whether others are told when the user has read their messages; off unless turned on (M§10.5).
  bool get readReceipts => settings?['read_receipts'] as bool? ?? false;

  /// Tell others what the user has read, or not, kept in the settings: the app starts again with it.
  Future<void> setReadReceipts(bool on) async {
    final s = settings;
    if (s == null || inCall || restarting) return;
    final chosen = settings = {...s, 'read_receipts': on};
    client.log('setting: read receipts ${on ? 'on' : 'off'}');
    notifyListeners();
    await restart(chosen);
  }

  String? _reading;

  /// The conversation on the screen in front of the user is read: said once for what is unread in it.
  Future<void> readShown() async {
    final group = visibleConversation;
    if (group == null || !foreground || tab != Tabs.messages || _reading == group) return;
    if (!(state?.messaging.conversations.any((c) => c.group == group && c.unread > 0) ?? false)) return;
    _reading = group;
    try {
      // not an error to show: it is read again at the next message or visit
      await client.command({'command': 'read', 'conversation': group});
    } finally {
      _reading = null;
    }
  }

  /// Settings kept from DSIP 1.0 name the mailbox by a `did:key`, which no 2.0 mailbox has: the app binds by the DID
  /// the mailbox at that address has [now] (dsip-app's `mailbox_now`), and it is saved here in the old one's place, so
  /// the next start asks nothing. A mailbox named by any other DID is left as the user wrote it.
  void _keepMailbox(String? now) {
    final s = settings;
    final mailbox = s?['mailbox'];
    if (s == null || now == null || mailbox is! Map || now.startsWith('did:key:')) return;
    if (!(mailbox['did'] as String? ?? '').startsWith('did:key:')) return;
    settings = {...s, 'mailbox': {...mailbox, 'did': now}};
    unawaited(store.save(settings!));
  }

  Future<void> _start(Map<String, dynamic> settings) async {
    final mobile = this.mobile;
    if (mobile != null) {
      // Before the app starts, as on Anvil: a refusal is told, and the app still starts.
      microphoneRefused = !await mobile.requestMicrophone();
      try {
        await mobile.startAudio();
      } catch (e) {
        error = '$e';
      }
    }
    await client.start(settings);
    _updates = client.updates().listen((u) {
      // what played has ended: the phone's sound goes where it goes by itself
      if (state?.voice.playing != null && u.state.voice.playing == null) unawaited(setPlayingOn(null));
      final before = state;
      state = u.state;
      _alertFor(u, before);
      _system?.sync(u.state.calls, u.state);
      _keepMailbox(u.state.messaging.mailbox);
      switch (u.kind) {
        case 'message':
          final m = MessageView.fromJson(u.change!['message'] as Map<String, dynamic>);
          final thread = threads[m.conversation];
          if (thread != null && !thread.any((t) => t.id == m.id)) thread.add(m);
        case 'message_file':
          final c = u.change!;
          final thread = threads[c['conversation'] as String];
          final i = thread?.indexWhere((t) => t.id == c['id']) ?? -1;
          if (i >= 0) thread![i] = thread[i].withPath(c['path'] as String, showable: c['showable'] as bool? ?? false);
        case 'file_waits':
          final c = u.change!;
          final thread = threads[c['conversation'] as String];
          final i = thread?.indexWhere((t) => t.id == c['id']) ?? -1;
          if (i >= 0) thread![i] = thread[i].withWaits(FileWaits.fromJson(c['waits'] as Map<String, dynamic>));
        case 'message_status':
          final c = u.change!;
          final thread = threads[c['conversation'] as String];
          final statuses = c['statuses'] as Map<String, dynamic>;
          for (var i = 0; i < (thread?.length ?? 0); i++) {
            if (statuses[thread![i].id] case final String status) thread[i] = thread[i].withStatus(status);
          }
        case 'granted' || 'removed':
          notice = u.change;
        case 'history':
          final known = {for (final c in before?.history ?? const <CallRecord>[]) c.session};
          for (final c in u.state.history.where((c) => !known.contains(c.session))) {
            if (before != null && c.direction == Direction.outgoing && !c.answered) _offerVoicemail(c);
          }
      }
      notifyListeners();
    });
  }

  /// Keep [settings] for alerts from now on.
  Future<void> setAlerts(AlertSettings settings) async {
    alertSettings = settings;
    notifyListeners();
    await settings.save(store.dir);
  }

  /// Go where the alert with [payload] points: a conversation, the messages, the calls; or do what its button says
  /// (`answer:<call>`, `decline:<call>`: a desktop's ringing call, answered or declined from the system's alert).
  void openAlert(String payload) {
    final button = RegExp(r'^(answer|decline):(\d+)$').firstMatch(payload);
    if (button != null) {
      final id = int.parse(button[2]!);
      // only a call still ringing here: the alert may have outlived it
      if (state?.live.any((c) => c.id == id && c.ringingHere) ?? false) run({'command': button[1], 'call': id});
      showTab(Tabs.calls);
    } else if (payload.startsWith('conversation:')) {
      showConversation(payload.substring('conversation:'.length));
    } else if (payload.startsWith('link:')) {
      openLink(payload.substring('link:'.length));
    } else {
      showTab(payload == 'messages' ? Tabs.messages : Tabs.calls);
    }
  }

  /// The system opened the app with [link] (`dsip:add?…`, "Open in DSIP" on an invitation's page; or the invitation's
  /// own link): who it names is kept for the home screen, which asks the user whether to introduce themselves. A link
  /// does nothing by itself: anyone can write one. Anything else is passed over.
  void openLink(String link) {
    final who = parseInvite(link);
    // an identity alone is not a link, and neither is what is not an invitation
    if (who == null || link.trim().startsWith('did:')) return;
    _invite = who;
    showTab(Tabs.messages);
  }

  ({String did, String? name})? _invite;

  /// The invitation the app was opened with, once: null when there is none.
  ({String did, String? name})? takeInvite() {
    final invite = _invite;
    _invite = null;
    return invite;
  }

  /// Where the voice message playing is heard, on a phone; null with none playing, or where the system did not say.
  PlayOn? playingOn;

  /// Play the voice message at [path]: on a phone from its speaker, or a headset (the user may take it to the ear,
  /// [setPlayingOn]).
  Future<void> playVoice(String path) async {
    await setPlayingOn(PlayOn.speaker);
    final r = await run({'command': 'play', 'path': path});
    if (errorOf(r) != null) await setPlayingOn(null);
  }

  /// Take what plays to the speaker or the ear; null when it has ended.
  Future<void> setPlayingOn(PlayOn? where) async {
    final phone = mobile;
    if (phone == null) return;
    final to = await phone.playOn(where).catchError((Object _) => null);
    if (to == playingOn) return;
    playingOn = to;
    notifyListeners();
  }

  /// A voicemail to offer, after a call placed here went unanswered: cleared once read.
  VoicemailOffer? _voicemailOffer;
  VoicemailOffer? takeVoicemailOffer() {
    final o = _voicemailOffer;
    _voicemailOffer = null;
    return o;
  }

  /// What the recording under way is for: a conversation's group, or [VoicemailOffer.target]. Each shows it only there.
  String? recordingFor;

  /// M§13.2: offer a voicemail after [call] if its outcome, its callee's mailbox and this identity's standing allow.
  Future<void> _offerVoicemail(CallRecord call) async {
    final r = await client.command({'command': 'voicemail_offer', 'to': call.peer, 'reason': call.reason});
    if (r['response'] != 'voicemail' || r['offer'] != true) return;
    _voicemailOffer = VoicemailOffer(call.peer, call.session, r['max_duration_s'] as int?);
    notifyListeners();
  }

  /// Stop the recording and send it to [to] (a conversation or an identity): a voice message, or with [session] a
  /// voicemail. Whether it went.
  Future<bool> sendRecording(String to, {String purpose = 'voice-message', String? session}) async {
    final r = await run({'command': 'stop_recording'});
    recordingFor = null;
    if (r['response'] != 'recorded') return false;
    final sent = await run({
      'command': 'send_audio',
      'to': to,
      'path': r['path'],
      'purpose': purpose,
      'session': ?session,
    });
    return sent['response'] == 'conversation';
  }

  /// The in-app alert to show: cleared once read.
  Alert? takePopup() {
    final a = popup;
    popup = null;
    return a;
  }

  /// The alert id of a call ringing here, and the call it is for while it is shown.
  static const _ringingId = 4;
  int? _ringingAlert;

  /// Alert the user to what update [u] brought, as they asked ([alertSettings]): from the system while the app is not
  /// in front, else in the app, and not at all for a conversation they are reading.
  void _alertFor(Update u, AppState? before) {
    final (s, now, a) = (strings, u.state, alertSettings);
    // a ringing call's alert goes once the call stops ringing here: answered, declined, cancelled, on any screen
    final rang = _ringingAlert;
    if (rang != null && !now.live.any((c) => c.id == rang && c.ringingHere)) {
      _ringingAlert = null;
      alerter?.cancel(_ringingId);
    }
    if (s == null || before == null || !a.enabled) return;
    void alert(int id, Alert alert) {
      if (foreground) {
        popup = alert;
      } else {
        alerter?.show(id, alert);
      }
    }

    switch (u.kind) {
      case 'message' when a.messages:
        final m = MessageView.fromJson(u.change!['message'] as Map<String, dynamic>);
        final reading = foreground && tab == Tabs.messages && visibleConversation == m.conversation;
        if (m.mine || reading) return;
        final what = m.text ?? (m.audio ? (m.voicemail ? s.voicemail : s.voiceMessage) : s.threadNotText(m.kind));
        final told = Alert(now.nameOf(m.from), what, 'conversation:${m.conversation}');
        final id = m.conversation.hashCode & 0x3fffffff;
        final phone = mobile;
        if (foreground || phone == null) return alert(id, told);
        // Android's own, with Reply and Mark as read; another system has no such notification, and shows the app's
        phone
            .tellMessage(conversation: m.conversation, message: m.id, name: told.title, text: told.body)
            .catchError((Object _) => false)
            .then((shown) => shown ? null : alert(id, told));
      case 'requests' when a.requests:
        final known = {for (final r in before.messaging.requests) r.id};
        for (final r in now.messaging.requests.where((r) => !known.contains(r.id))) {
          alert(1, Alert(s.alertRequest(now.names[r.from] ?? r.name ?? shortDid(r.from)), r.purpose ?? r.from, 'messages'));
        }
      // told in the app already (a notice); from the system only while the app is not in front
      case 'granted' when a.requests && !foreground:
        alerter?.show(2, Alert(s.alertGranted(now.nameOf(u.change!['by'] as String)), s.alertGrantedBody, 'messages'));
      case 'history' when a.calls:
        final known = {for (final c in before.history) c.session};
        for (final c in now.history.where((c) => c.missed && !known.contains(c.session))) {
          alert(3, Alert(s.alertMissed(now.nameOf(c.peer, offered: c.peerName)), shortDid(c.peer), 'calls'));
        }
      // a phone rings on its own call screen; a desktop's window may be behind others
      case 'call_added' when a.calls && mobile == null && !foreground:
        final c = CallView.fromJson(u.change!['call'] as Map<String, dynamic>);
        if (!c.ringingHere) return;
        _ringingAlert = c.id;
        final who = s.alertIncoming(now.nameOf(c.peer, offered: c.peerName));
        final buttons = [AlertAction('answer:${c.id}', now.onAnother(c) ? s.callEndAndAnswer : s.callAnswer), AlertAction('decline:${c.id}', s.callDecline)];
        alerter?.show(_ringingId, Alert(who, shortDid(c.peer), 'calls', actions: buttons, call: true));
    }
  }

  /// Do [command]; on an error response, [error] says why. Returns the response.
  /// What this device is called, for the identity's list of its devices: a phone's model, a computer's name.
  Future<String> deviceName() async {
    final phone = await mobile?.deviceName().catchError((Object _) => null);
    return phone ?? Platform.localHostname;
  }

  Future<Map<String, dynamic>> run(Map<String, dynamic> command) async {
    final r = await client.command(command);
    final e = errorOf(r);
    if (e != null) {
      error = e;
      notifyListeners();
    }
    return r;
  }

  /// Load the messages of the conversation [group].
  Future<void> openThread(String group) async {
    final r = await run({'command': 'thread', 'conversation': group});
    if (r['response'] != 'thread') return;
    threads[group] = [for (final m in r['messages'] as List) MessageView.fromJson(m as Map<String, dynamic>)];
    notifyListeners();
  }

  /// Fetch the attachment of [message], which waits for the user.
  Future<void> fetchFile(MessageView message) async {
    final r = await run({'command': 'fetch_file', 'conversation': message.conversation, 'id': message.id});
    if (errorOf(r) != null) return;
    final thread = threads[message.conversation];
    final i = thread?.indexWhere((t) => t.id == message.id) ?? -1;
    if (i >= 0 && thread![i].path == null) thread[i] = thread[i].withWaits(null);
    notifyListeners();
  }

  /// Delete the message [id] of the conversation [group] on this device.
  Future<void> deleteMessage(String group, String id) async {
    final r = await run({'command': 'delete_message', 'conversation': group, 'id': id});
    if (r['response'] != 'ok') return;
    threads[group]?.removeWhere((m) => m.id == id);
    notifyListeners();
  }

  /// Delete the conversation [group]'s messages on this device (a group is left too); whether it was.
  Future<bool> deleteConversation(String group) async {
    final r = await run({'command': 'delete_conversation', 'conversation': group});
    if (r['response'] != 'ok') return false;
    threads.remove(group);
    notifyListeners();
    return true;
  }

  /// Whether a call is placed, ringing or up: no update restarts the app then.
  bool get inCall => state?.calls.any((c) => !c.state.ended) ?? false;

  /// Look for a newer release.
  Future<void> checkForUpdate() async {
    if (updateStatus == 'checking' || updateStatus == 'downloading' || updateStatus == 'installing') return;
    updateStatus = 'checking';
    notifyListeners();
    try {
      update = await client.checkForUpdate();
      updateStatus = update == null ? 'latest' : 'idle';
      updateError = null;
    } catch (e) {
      updateStatus = 'failed';
      updateError = '$e';
    }
    notifyListeners();
  }

  /// Not now: the banner for [update]'s version goes until a newer one.
  void dismissUpdate() {
    updateDismissed = update?.version;
    notifyListeners();
  }

  /// Update and restart: look again (an offer made hours ago installs the release out now, as Anvil learnt), fetch
  /// it, stop the app, and quit for the installer, which starts the app again. Not during a call.
  Future<void> installUpdate() async {
    if (inCall || updateStatus == 'downloading' || updateStatus == 'installing') return;
    await checkForUpdate();
    final u = update;
    if (u == null || !u.canInstall || updateStatus == 'failed') return;
    updateStatus = 'downloading';
    notifyListeners();
    var stopped = false;
    try {
      await client.downloadUpdate();
      updateStatus = 'installing';
      notifyListeners();
      // The process ends right after, so a stop that hangs (a relay that does not answer the goodbye) must not hold
      // the install: it is given a few seconds and left.
      try {
        await (() async {
          _dropUpdates();
          await client.stop();
        })().timeout(stopForInstall);
      } on TimeoutException {
        _updates = null;
      }
      stopped = true;
      await client.installUpdate();
    } catch (e) {
      updateStatus = 'failed';
      updateError = '$e';
      notifyListeners();
      // the app stopped for an install that did not start: it runs again as it was
      if (stopped && settings != null) await _startOrSay(settings!);
      return;
    }
    quit();
  }

  /// The notice shown: cleared once read.
  Map<String, dynamic>? takeNotice() {
    final n = notice;
    notice = null;
    return n;
  }

  /// The error shown: cleared once read.
  String? takeError() {
    final e = error;
    error = null;
    return e;
  }

  @override
  void dispose() {
    _updateTimer?.cancel();
    _startRetry?.cancel();
    _lifecycle?.dispose();
    _updates?.cancel();
    _system?.dispose();
    _opened?.cancel();
    _locked?.cancel();
    super.dispose();
  }
}

/// A voicemail to offer ([Controller.takeVoicemailOffer]): to [peer], for the unanswered call [session], up to [maxS]
/// seconds.
class VoicemailOffer {
  const VoicemailOffer(this.peer, this.session, this.maxS);
  final String peer;
  final String session;
  final int? maxS;

  /// [Controller.recordingFor] while a voicemail is recorded.
  static const target = 'voicemail';
}
