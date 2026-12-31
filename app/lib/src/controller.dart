import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart' show AppLifecycleListener, AppLifecycleState, WidgetsBinding;

import '../l10n/app_localizations.dart';
import 'accounts.dart';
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
        calls: () => calls,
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

  /// It failed because the update server was not reached: [updateError] is then a detail.
  bool updateUnreachable = false;

  Timer? _updateTimer;

  /// The state of each account that runs, by its id.
  final _states = <String, AppState>{};

  /// Why each account that did not start did not, by its id, while others run.
  final failed = <String, String>{};

  /// The state of the account chosen ([chosen]), or while that one does not run, of the first that does. Null before
  /// the app runs (first run, or starting).
  AppState? get state => _states[chosen] ?? running.firstOrNull;

  /// The state of account [id], while it runs.
  AppState? stateOf(String id) => _states[id];

  /// The accounts that run, as they are now, in the settings' order.
  List<AppState> get running => [for (final a in accounts) ?_states[a.id]];

  /// The accounts the lists show: every one that runs, or the one of the [filter].
  List<AppState> get shown => [for (final a in running) if (filter == null || a.account == filter) a];

  /// The accounts of the settings, the first one first.
  List<Account> get accounts => _accounts ??= settings == null ? const [] : accountsIn(settings!);
  List<Account>? _accounts;

  /// Whether there is more than one account: with one, nothing on the screens says so.
  bool get several => accounts.length > 1;

  Account? accountOf(String id) => accounts.where((a) => a.id == id).firstOrNull;
  String get _first => accounts.firstOrNull?.id ?? firstAccount;

  /// What account [id] is called: the label the user gave it, else its identity's name, else its place in the list.
  String labelOf(String id) {
    final i = accounts.indexWhere((a) => a.id == id);
    if (i >= 0 && accounts[i].label.isNotEmpty) return accounts[i].label;
    final name = _states[id]?.me.displayName ?? '';
    return name.isNotEmpty ? name : strings?.accountUnnamed(i + 1) ?? '${i + 1}';
  }

  AccountChoices _choices = const AccountChoices();
  Future<void> _choicesSaved = Future.value();

  void _choose(AccountChoices choices) {
    _choices = choices;
    notifyListeners();
    // one after the other: they are one file
    _choicesSaved = _choicesSaved.then((_) => choices.save(store.dir)).catchError((Object _) {});
  }

  String? _known(String? id) => several && accountOf(id ?? '') != null ? id : null;

  /// The one account the lists show, kept for the next start; null: all of them.
  String? get filter => _known(_choices.filter);

  /// List account [id]'s calls, messages and contacts alone; null: every account's. The account picked is also the one
  /// offered for what is new, and the one the other screens are of.
  void setFilter(String? id) =>
      _choose(AccountChoices(filter: id, from: id ?? _choices.from, chosen: id ?? _choices.chosen));

  /// The account that calls or writes to a new address: the one picked last, shown where it is used and changed there.
  /// Null until the user has picked one that runs: none is taken for them.
  String? get from => several ? (_states.containsKey(_choices.from) ? _known(_choices.from) : null) : _first;
  void setFrom(String id) => _choose(AccountChoices(filter: _choices.filter, from: id, chosen: _choices.chosen));

  /// The account Me, Presence and an identity's own settings are of.
  String get chosen => _known(_choices.chosen) ?? _first;
  void setChosen(String id) => _choose(AccountChoices(filter: _choices.filter, from: _choices.from, chosen: id));

  /// Every account's calls: their ids are one set.
  List<CallView> get calls => [for (final a in running) ...a.calls];

  /// Every account's calls not ended, the latest first.
  List<CallView> get live => calls.where((c) => !c.state.ended).toList()..sort((a, b) => b.id.compareTo(a.id));

  /// The account call [id] is of.
  AppState? ofCall(int id) => running.where((a) => a.calls.any((c) => c.id == id)).firstOrNull;

  /// The calls other than [call] the user is on and does not hold, as any account: answering or resuming [call] holds
  /// them, or ends them.
  Iterable<CallView> _others(CallView call) => live.where((c) => c.id != call.id && !c.ringingHere && !c.held);

  /// Whether the user is on a call other than [call], as any account, that is not held.
  bool onAnother(CallView call) => _others(call).isNotEmpty;

  /// Whether that one can be held for [call]: it is up. One placed here and not answered yet can only end.
  bool canHoldFor(CallView call) => onAnother(call) && _others(call).every((c) => c.state.answered);

  /// What the button for [answerOf] says.
  String answerLabel(Strings s, CallView call) =>
      canHoldFor(call) ? s.callHoldAndAnswer : (onAnother(call) ? s.callEndAndAnswer : s.callAnswer);

  /// The command that answers [call] and drops nothing: the call the user is on is held, where it can be.
  String answerOf(CallView call) => canHoldFor(call) ? 'hold_and_answer' : 'answer';

  /// The conversation called [group] and the account it is of; null when it is no longer there.
  (AppState, ConversationView)? conversation(String? group) {
    for (final a in running) {
      for (final c in a.messaging.conversations) {
        if (c.group == group) return (a, c);
      }
    }
    return null;
  }

  /// Whether the app has settings to start from; null until [load] knows.
  bool? configured;

  /// The settings the app runs with (`dsip-app`'s settings file as JSON, every account's), as saved.
  Map<String, dynamic>? get settings => _settings;
  set settings(Map<String, dynamic>? s) {
    _settings = s;
    _accounts = null;
  }

  Map<String, dynamic>? _settings;

  /// The settings of the account chosen ([chosen]): its identity's folder, its servers, its choices.
  Map<String, dynamic>? get accountSettings => accountOf(chosen)?.settings;

  /// The settings file with [own] as the chosen account's.
  Map<String, dynamic> _withOwn(Map<String, dynamic> own) => withSettings(settings!, chosen, own);

  /// The home screen's tab ([Tabs]): kept here, so that the app starting again (new settings) comes back to it.
  int tab = Tabs.calls;

  /// A conversation another screen asked the messages screen to open (its group id), until it does.
  String? openRequested;

  /// The introduction each new contact came with, by the account they are a contact of and their identity: its text,
  /// and whether it was theirs (a request accepted here) or this one's (accepted there). Shown at the top of the
  /// conversation with them, this run.
  final Map<(String account, String did), ({String text, bool theirs})> introductions = {};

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
  /// conversation (the change's JSON, with the `account` it was told).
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
      // `inactive` is neither: the system's own screens are over the app for a moment
      if (s != AppLifecycleState.inactive) _sayInUse(s == AppLifecycleState.resumed);
      if (s == AppLifecycleState.resumed) {
        _networkIsBack();
        unawaited(_checkCallScreen());
      }
    });
    alertSettings = await AlertSettings.load(store.dir);
    _choices = await AccountChoices.load(store.dir);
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
    for (final a in running) {
      unawaited(client.command(_as(a.account, {'command': 'reconnect'})).then((_) {}, onError: (_) {}));
    }
    if (failed.isNotEmpty) unawaited(retryAccounts());
  }

  /// Tell [account], or every one that runs, whether the user has the app in front: a phone is shown as available only
  /// while they do, and as reachable while it sleeps. A computer is not woken, and has nothing to say.
  void _sayInUse(bool on, {String? account}) {
    if (mobile == null || state == null || restarting) return;
    for (final a in running) {
      if (account != null && a.account != account) continue;
      unawaited(client.command(_as(a.account, {'command': 'in_use', 'on': on})).then((_) {}, onError: (_) {}));
    }
  }

  /// How long after an account did not start it is tried again, for as long as others run and it does not.
  static Duration accountRetryEvery = const Duration(seconds: 30);
  Timer? _accountRetry;

  void _retryAccountsLater() {
    _accountRetry?.cancel();
    if (failed.isEmpty) return;
    _accountRetry = Timer(accountRetryEvery, () async {
      await retryAccounts();
      _retryAccountsLater();
    });
  }

  /// Try the accounts that did not start again, the others left as they are.
  Future<void> retryAccounts() async {
    if (restarting) return;
    try {
      await client.retryAccounts();
    } catch (e) {
      client.log('accounts: not tried again: $e');
    }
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
      if (!several && await _movedAsideWithNothingMade(settings['identity'] as String?)) {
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
    await _identity(settings['identity'] as String, displayName, restore, joinWelcome);
    await store.save(settings);
    this.settings = settings;
    configured = true;
    setUpAgain = false;
    await _start(settings);
  }

  /// Make, restore or join the identity in [dir], as [setUp] says; with nothing given, it is there already.
  Future<void> _identity(String dir, String? displayName, (String, String)? restore, String? joinWelcome) async {
    if (joinWelcome != null) {
      await client.pairingFinish(dir, joinWelcome);
    } else if (restore != null) {
      await client.restoreIdentity(dir, restore.$1, restore.$2, displayName ?? '');
    } else if (displayName != null) {
      await client.initIdentity(dir, displayName);
    }
  }

  /// Whether another account can be added now: the app starts again with it, so not while a call is up.
  bool get canChangeAccounts => !inCall && !restarting && settings != null;

  /// Add an account called [label], its identity made, restored or joined as the first run's ([setUp]), and start again
  /// with it. The first is given its name as its label if it has none: there is something to tell it from now.
  Future<void> addAccount({
    required String id,
    required String label,
    required Map<String, dynamic> settings,
    String? displayName,
    (String, String)? restore,
    String? joinWelcome,
  }) async {
    if (!canChangeAccounts || accounts.length >= maxAccounts) return;
    final dir = settings['identity'] as String;
    if (accounts.any((a) => _sameFolder(a.identity, dir))) throw StateError(strings?.accountFolderTaken ?? 'already an account');
    await _identity(dir, displayName, restore, joinWelcome);
    var file = this.settings!;
    if (accounts.first.label.isEmpty) file = withLabel(file, _first, label: labelOf(_first));
    client.log('accounts: one added');
    await restart(withAccount(file, id, label, settings));
  }

  static bool _sameFolder(String a, String b) => Directory(a).absolute.uri.normalizePath() == Directory(b).absolute.uri.normalizePath();

  /// Call account [id] [label], show it in [colour], mute it or not: at once, with nothing started again.
  Future<void> labelAccount(String id, {String? label, int? colour, bool? muted}) async {
    if (settings == null) return;
    settings = withLabel(settings!, id, label: label, colour: colour, muted: muted);
    notifyListeners();
    await store.save(settings!);
    final a = accountOf(id);
    if (a == null || !_states.containsKey(id) || (label == null && muted == null)) return;
    try {
      await client.labelAccount(id, a.label, muted: a.muted);
    } catch (e) {
      error = '$e';
      notifyListeners();
    }
  }

  /// Whether account [id]'s identity folder is one the app made, which it may delete: any other is the user's own.
  bool canDeleteFolder(String id) {
    final dir = accountOf(id)?.identity ?? '';
    return dir.isNotEmpty && dir.startsWith('${store.dir.path}${Platform.pathSeparator}');
  }

  /// Take account [id] off this device: stopped, and out of the settings. Its folder, with its keys and messages, stays
  /// unless [delete]. The last account cannot be removed.
  Future<void> removeAccount(String id, {bool delete = false}) async {
    if (!canChangeAccounts || !several || accountOf(id) == null) return;
    final dir = accountOf(id)!.identity;
    final deletes = delete && canDeleteFolder(id);
    // a phone: its servers are told not to wake this device for it any more
    if (mobile != null && _states.containsKey(id)) {
      final told = _unpushed = Completer<void>();
      final r = await client.command(_as(id, {'command': 'push'})).catchError((Object e) => {'response': 'error'});
      if (errorOf(r) == null) await told.future.timeout(unpushWait, onTimeout: () {});
      _unpushed = null;
      if (!canChangeAccounts) return;
    }
    client.log('accounts: one removed');
    await restart(withoutAccount(settings!, id));
    if (!deletes) return;
    try {
      await client.deleteIdentity(dir);
    } catch (e) {
      error = '$e';
      notifyListeners();
    }
  }

  /// How long the servers of an account being removed are given to take back what wakes this phone for it.
  Duration unpushWait = const Duration(seconds: 3);
  Completer<void>? _unpushed;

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
      _states.clear();
      failed.clear();
      _accountRetry?.cancel();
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
    final (s, own) = (settings, accountSettings);
    if (s == null || own == null) return;
    await restart(s, between: () async {
      await client.webMove(own['identity'] as String, plan);
    });
  }

  /// Start again with [own] as the settings of the account chosen.
  Future<void> restartAccount(Map<String, dynamic> own) => restart(_withOwn(own));

  /// The sound devices: the install's, as the first account that runs has them.
  AudioState? get audio => running.firstOrNull?.audio;

  /// Use the microphone [input] and the speaker [output] (device ids; null: the system's default), and keep the
  /// choice in the settings for the next start.
  Future<void> chooseAudio({String? input, String? output}) async {
    // the devices are one for all accounts: one account chooses, the others look
    final all = running;
    final r = await run({'command': 'choose_audio', 'input': ?input, 'output': ?output}, account: all.firstOrNull?.account);
    if (errorOf(r) != null || settings == null) return;
    for (final a in all.skip(1)) {
      await run({'command': 'audio_devices'}, account: a.account);
    }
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
    var wrong = false;
    for (final a in several ? running.map((a) => a.account) : [_first]) {
      wrong |= errorOf(await run({'command': 'ring', 'on': on}, account: a)) != null;
    }
    if (wrong || settings == null) return;
    settings = {...settings!, 'ring': on};
    notifyListeners();
    await store.save(settings!);
  }

  /// Whether a call from anyone rings; off unless turned on: a caller this identity has not accepted, and that has
  /// not accepted it, is refused and asked to introduce itself first (DSIP §19.4).
  bool get callsFromAnyone => accountSettings?['calls_from_anyone'] as bool? ?? false;

  /// Let anyone's call ring or not, kept in the settings: the app starts again with it (its phone is told who may
  /// call when it starts), so this is not for while a call is up.
  Future<void> setCallsFromAnyone(bool on) async {
    final s = accountSettings;
    if (s == null || inCall || restarting) return;
    // the switch stays where it was put while the app starts again, which takes a few seconds
    final now = settings = _withOwn({...s, 'calls_from_anyone': on});
    client.log('setting: calls from anyone ${on ? 'on' : 'off'}');
    notifyListeners();
    await restart(now);
  }

  /// Whether others are told when the user has read their messages; off unless turned on (M§10.5).
  bool get readReceipts => accountSettings?['read_receipts'] as bool? ?? false;

  /// Tell others what the user has read, or not, kept in the settings: the app starts again with it.
  Future<void> setReadReceipts(bool on) async {
    final s = accountSettings;
    if (s == null || inCall || restarting) return;
    final now = settings = _withOwn({...s, 'read_receipts': on});
    client.log('setting: read receipts ${on ? 'on' : 'off'}');
    notifyListeners();
    await restart(now);
  }

  String? _reading;

  /// The conversation on the screen in front of the user is read: said once for what is unread in it.
  Future<void> readShown() async {
    final group = visibleConversation;
    if (group == null || !foreground || tab != Tabs.messages || _reading == group) return;
    if ((conversation(group)?.$2.unread ?? 0) == 0) return;
    _reading = group;
    try {
      // not an error to show: it is read again at the next message or visit
      await client.command(_addressed({'command': 'read', 'conversation': group}, null).$2);
    } finally {
      _reading = null;
    }
  }

  /// Settings kept from DSIP 1.0 name the mailbox by a `did:key`, which no 2.0 mailbox has: the app binds by the DID
  /// the mailbox at that address has [now] (dsip-app's `mailbox_now`), and it is saved here in the old one's place, so
  /// the next start asks nothing. A mailbox named by any other DID is left as the user wrote it.
  void _keepMailbox(String account, String? now) {
    final s = accountOf(account)?.settings;
    final mailbox = s?['mailbox'];
    if (s == null || now == null || mailbox is! Map || now.startsWith('did:key:')) return;
    if (!(mailbox['did'] as String? ?? '').startsWith('did:key:')) return;
    settings = withSettings(settings!, account, {...s, 'mailbox': {...mailbox, 'did': now}});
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
    _updates = client.updates().listen((sent) {
      final id = sent.account ?? _first;
      if (sent.failed case final why?) {
        _states.remove(id);
        failed[id] = why;
        _retryAccountsLater();
        notifyListeners();
        return;
      }
      // an account after the first has its conversations named with it, as the bridge names them
      final u = sent.of(id, prefix: id == _first ? null : id);
      if (failed.remove(id) != null && failed.isEmpty) _accountRetry?.cancel();
      final before = _states[id];
      // what played has ended: the phone's sound goes where it goes by itself
      if (before?.voice.playing != null && u.state.voice.playing == null) unawaited(setPlayingOn(null));
      _states[id] = u.state;
      // an app that a push started is not in front
      if (before == null) _sayInUse(WidgetsBinding.instance.lifecycleState == AppLifecycleState.resumed, account: id);
      _alertFor(u, before);
      _system?.sync(calls, _callName);
      _keepMailbox(id, u.state.messaging.mailbox);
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
        case 'push' when u.change!['push'] == null && !(_unpushed?.isCompleted ?? true):
          _unpushed!.complete();
        case 'granted' || 'removed':
          notice = {...u.change!, 'account': id};
      }
      for (final c in _newCalls(before, u.state)) {
        if (c.direction == Direction.outgoing && !c.answered) _unanswered(id, c);
      }
      notifyListeners();
    });
  }

  /// Who [call] is with, as the system's call screen says it: with several accounts, which one too.
  String _callName(CallView call) {
    final a = ofCall(call.id);
    final name = a?.nameOf(call.peer, offered: call.peerName) ?? call.peerName ?? shortDid(call.peer);
    return a == null ? name : withAccountName(name, a.account);
  }

  /// [text], with the account it is about when there are several.
  String withAccountName(String text, String account) => several ? '$text · ${labelOf(account)}' : text;

  /// Keep [settings] for alerts from now on.
  Future<void> setAlerts(AlertSettings settings) async {
    alertSettings = settings;
    notifyListeners();
    await settings.save(store.dir);
  }

  /// Go where the alert with [payload] points: a conversation, the messages, the calls; or do what its button says
  /// (`answer:<call>`, `hold_and_answer:<call>`, `decline:<call>`: a desktop's ringing call, answered or declined from the system's alert).
  void openAlert(String payload) {
    // what it points at is shown, whichever account the lists were of
    if (filter != null && !payload.startsWith('link:')) setFilter(null);
    final button = RegExp(r'^(hold_and_answer|answer|decline):(\d+)$').firstMatch(payload);
    if (button != null) {
      final id = int.parse(button[2]!);
      // only a call still ringing here: the alert may have outlived it
      if (live.any((c) => c.id == id && c.ringingHere)) run({'command': button[1], 'call': id});
      showTab(Tabs.calls);
    } else if (payload.startsWith('conversation:')) {
      showConversation(_named(payload.substring('conversation:'.length)));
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
  /// [setPlayingOn]). It is of a conversation of [account]'s.
  Future<void> playVoice(String path, {String? account}) async {
    await setPlayingOn(PlayOn.speaker);
    final r = await run({'command': 'play', 'path': path}, account: account);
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

  /// A call placed here that ended without an answer, to say why: cleared once read. Its line on the calls tab says it
  /// too, but only opened.
  UnansweredCall? _unansweredCall;
  UnansweredCall? takeUnansweredCall() {
    final c = _unansweredCall;
    _unansweredCall = null;
    return c;
  }

  /// [call], placed by [account], ended without an answer. M§13.2: a voicemail is offered if its outcome, its callee's
  /// mailbox and this identity's standing allow; else the user is told why it ended, unless they ended it.
  Future<void> _unanswered(String account, CallRecord call) async {
    final r = await client.command(_as(account, {'command': 'voicemail_offer', 'to': call.peer, 'reason': call.reason}));
    if (r['response'] == 'voicemail' && r['offer'] == true) {
      _voicemailOffer = VoicemailOffer(call.peer, call.session, r['max_duration_s'] as int?, account: account, reason: call.reason);
    } else if (!const {'user.cancelled', 'session.cancelled', 'user.hangup'}.contains(call.reason)) {
      _unansweredCall = (account: account, call: call);
    } else {
      return;
    }
    notifyListeners();
  }

  /// Stop the recording and send it to [to] (a conversation or an identity): a voice message, or with [session] a
  /// voicemail; as [account]. Whether it went.
  Future<bool> sendRecording(String to, {String purpose = 'voice-message', String? session, String? account}) async {
    final r = await run({'command': 'stop_recording'}, account: account);
    recordingFor = null;
    if (r['response'] != 'recorded') return false;
    final sent = await run({
      'command': 'send_audio',
      'to': to,
      'path': r['path'],
      'purpose': purpose,
      'session': ?session,
    }, account: account);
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
  /// The calls that ended between [before] and [now]. An update carries the state as it is when it is sent, not as its
  /// change left it: a call's record is often there already with the update that says it ended, and the one that says
  /// the history changed brings nothing new. So what is new is looked for in every update, whatever its change.
  static Iterable<CallRecord> _newCalls(AppState? before, AppState now) {
    if (before == null) return const [];
    final known = {for (final c in before.history) c.session};
    return now.history.where((c) => !known.contains(c.session));
  }

  void _alertFor(Update u, AppState? before) {
    final (s, now, a) = (strings, u.state, alertSettings);
    // a ringing call's alert goes once the call stops ringing here: answered, declined, cancelled, on any screen
    final rang = _ringingAlert;
    if (rang != null && !live.any((c) => c.id == rang && c.ringingHere)) {
      _ringingAlert = null;
      alerter?.cancel(_ringingId);
    }
    if (s == null || before == null || !a.enabled || (accountOf(now.account)?.muted ?? false)) return;
    String say(String text) => withAccountName(text, now.account);
    void alert(int id, Alert alert) {
      if (foreground) {
        popup = alert;
      } else {
        alerter?.show(id, alert);
      }
    }

    // new in the state, whichever change this update tells of ([_newCalls])
    if (a.requests) {
      final known = {for (final r in before.messaging.requests) r.id};
      for (final r in now.messaging.requests.where((r) => !known.contains(r.id))) {
        alert(1, Alert(say(s.alertRequest(now.names[r.from] ?? r.name ?? shortDid(r.from))), r.purpose ?? r.from, 'messages'));
      }
    }
    if (a.calls) {
      for (final c in _newCalls(before, now).where((c) => c.missed)) {
        alert(3, Alert(say(s.alertMissed(now.nameOf(c.peer, offered: c.peerName))), shortDid(c.peer), 'calls'));
      }
    }

    switch (u.kind) {
      case 'message' when a.messages:
        final m = MessageView.fromJson(u.change!['message'] as Map<String, dynamic>);
        final reading = foreground && tab == Tabs.messages && visibleConversation == m.conversation;
        // of someone blocked, in a group: there for those who look, and no news
        if (m.mine || reading || now.blocks(m.from)) return;
        final what = m.text ?? (m.audio ? (m.voicemail ? s.voicemail : s.voiceMessage) : s.threadNotText(m.kind));
        final told = Alert(say(now.nameOf(m.from)), what, 'conversation:${m.conversation}');
        final id = m.conversation.hashCode & 0x3fffffff;
        final phone = mobile;
        if (foreground || phone == null) return alert(id, told);
        // Android's own, with Reply and Mark as read; another system has no such notification, and shows the app's
        phone
            .tellMessage(conversation: m.conversation, message: m.id, name: told.title, text: told.body)
            .catchError((Object _) => false)
            .then((shown) => shown ? null : alert(id, told));
      // told in the app already (a notice); from the system only while the app is not in front
      case 'granted' when a.requests && !foreground:
        alerter?.show(2, Alert(say(s.alertGranted(now.nameOf(u.change!['by'] as String))), s.alertGrantedBody, 'messages'));
      // a phone rings on its own call screen; a desktop's window may be behind others
      case 'call_added' when a.calls && mobile == null && !foreground:
        final c = CallView.fromJson(u.change!['call'] as Map<String, dynamic>);
        if (!c.ringingHere) return;
        _ringingAlert = c.id;
        final who = say(s.alertIncoming(now.nameOf(c.peer, offered: c.peerName)));
        final buttons = [AlertAction('${answerOf(c)}:${c.id}', answerLabel(s, c)), AlertAction('decline:${c.id}', s.callDecline)];
        alerter?.show(_ringingId, Alert(who, shortDid(c.peer), 'calls', actions: buttons, call: true));
    }
  }

  /// What this device is called, for the identity's list of its devices: a phone's model, a computer's name.
  Future<String> deviceName() async {
    final phone = await mobile?.deviceName().catchError((Object _) => null);
    return phone ?? Platform.localHostname;
  }

  /// The conversation [name] as the screens name it: the first account's by its group alone.
  String _named(String name) => name.startsWith('$_first/') ? name.substring(_first.length + 1) : name;

  /// [command], for [account] when there are several: with one, a command names none.
  Map<String, dynamic> _as(String account, Map<String, dynamic> command) => several ? {...command, 'account': account} : command;

  /// Which account [command] is for, and it as the bridge takes it. The conversation it names, or the call, is one
  /// account's; else [account]; else, for what is recorded or played, the one that does it; else the one chosen.
  (String, Map<String, dynamic>) _addressed(Map<String, dynamic> command, String? account) {
    if (!several) return (_first, command);
    var of = account;
    final c = {...command};
    for (final key in const ['conversation', 'to']) {
      final name = c[key];
      if (name is! String) continue;
      final slash = name.indexOf('/');
      if (slash > 0 && accountOf(name.substring(0, slash)) != null) {
        of = name.substring(0, slash);
        c[key] = name.substring(slash + 1);
      } else if (key == 'conversation' || conversation(name) != null) {
        of = _first;
      }
    }
    if (c['call'] case final int call) of = ofCall(call)?.account ?? of;
    of ??= switch (c['command']) {
      'stop_playing' => running.where((a) => a.voice.playing != null).firstOrNull?.account,
      'stop_recording' || 'cancel_recording' => running.where((a) => a.voice.recording != null).firstOrNull?.account,
      _ => null,
    };
    of ??= chosen;
    return (of, _as(of, c));
  }

  /// Do [command], as [account] where neither a conversation nor a call it names says which account's it is; on an
  /// error response, [error] says why. Returns the response.
  Future<Map<String, dynamic>> run(Map<String, dynamic> command, {String? account}) async {
    final (of, c) = _addressed(command, account);
    var r = await client.command(c);
    if (of != _first) r = withPrefix(r, of);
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
  bool get inCall => calls.any((c) => !c.state.ended);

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
      updateUnreachable = e is UpdateFailure && e.unreachable;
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
      updateUnreachable = e is UpdateFailure && e.unreachable;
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
    _accountRetry?.cancel();
    _lifecycle?.dispose();
    _updates?.cancel();
    _system?.dispose();
    _opened?.cancel();
    _locked?.cancel();
    super.dispose();
  }
}

/// A call placed by [account] that ended without an answer ([Controller.takeUnansweredCall]).
typedef UnansweredCall = ({String account, CallRecord call});

/// A voicemail to offer ([Controller.takeVoicemailOffer]): to [peer], for the unanswered call [session], up to [maxS]
/// seconds.
class VoicemailOffer {
  const VoicemailOffer(this.peer, this.session, this.maxS, {required this.account, required this.reason});

  /// Why the call ended (§15).
  final String reason;

  /// The account that called.
  final String account;
  final String peer;
  final String session;
  final int? maxS;

  /// [Controller.recordingFor] while a voicemail is recorded.
  static const target = 'voicemail';
}
