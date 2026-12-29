import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:dsip_app/src/client/client.dart';
import 'package:dsip_app/src/client/models.dart';

/// The fixture `dsip-app`'s own test makes (`crates/dsip-app/tests/wire_fixture.rs`): an update as the app sends it.
Map<String, dynamic> fixture() => jsonDecode(File('test/fixtures/state.json').readAsStringSync()) as Map<String, dynamic>;

/// The messages fixture, from the same test: a `thread` response, a `message` change, a `conversation` response, a
/// `granted` and a `removed` change.
Map<String, dynamic> messagesFixture() =>
    jsonDecode(File('test/fixtures/messages.json').readAsStringSync()) as Map<String, dynamic>;

/// A client with no app behind it: it records what it is asked, answers as told, and sends the updates a test pushes.
class FakeClient implements Client {
  final commands = <Map<String, dynamic>>[];
  final identities = <(String, String)>[];
  Map<String, dynamic>? started;
  int stops = 0;

  /// What the app wrote to its log.
  final logged = <String>[];

  @override
  void log(String line) => logged.add(line);
  final _updates = StreamController<Update>.broadcast();
  Map<String, dynamic> Function(Map<String, dynamic>) answer = (_) => {'response': 'ok'};
  Object? startFails;

  /// Send an update with [state] (JSON, as the app's), after [change] if one is given.
  void push(Map<String, dynamic> state, [Map<String, dynamic>? change]) =>
      _updates.add(Update.fromJson({'state': state, 'change': change}));

  /// Send account [id]'s update, as the bridge does with several.
  void pushOf(String id, Map<String, dynamic> state, [Map<String, dynamic>? change]) =>
      _updates.add(Update.fromJson({'account': id, 'state': state, 'change': change}));

  /// Say that account [id] did not start, and why.
  void pushFailed(String id, String why) => _updates.add(Update.fromJson({'account': id, 'failed': why}));

  /// The accounts named and muted while they ran; the folders deleted, and whether the app was stopped then; how often
  /// the accounts that did not start were tried again.
  final labelled = <(String, String, bool)>[];
  final deleted = <String>[];
  int retries = 0;

  @override
  Future<void> retryAccounts() async => retries++;

  @override
  Future<void> labelAccount(String id, String label, {required bool muted}) async => labelled.add((id, label, muted));

  @override
  Future<void> deleteIdentity(String dir) async => deleted.add(dir);

  @override
  Future<String> initIdentity(String dir, String displayName) async {
    identities.add((dir, displayName));
    return 'did:key:z6MkNew';
  }

  /// What [restoreIdentity] was given: dir, code, passphrase, name.
  final restored = <(String, String, String, String)>[];

  /// What [exportIdentity] was given: dir, passphrase; and the settings it was given to keep.
  final exported = <(String, String)>[];
  final exportedSettings = <Map<String, dynamic>?>[];

  /// What [backupServers] answers for a backup's text; it throws for any other passphrase than [backupPassphrase].
  Map<String, dynamic>? backupServersKept;
  String backupPassphrase = 'a long passphrase';

  /// What [exportIdentity] answers: a code, and a file holding only it.
  IdentityBackup backup = const IdentityBackup(
    identity: 'did:key:z6MkAnn',
    code: 'DSIP1-AAAAA-BBBBB',
    file: 'DSIP identity backup\n\nDSIP1-AAAAA-BBBBB\n',
  );

  @override
  Future<IdentityBackup> exportIdentity(String dir, String passphrase, {Map<String, dynamic>? settings}) async {
    exported.add((dir, passphrase));
    exportedSettings.add(settings);
    return backup;
  }

  @override
  Future<Map<String, dynamic>?> backupServers(String text, String passphrase) async {
    if (passphrase != backupPassphrase) throw StateError('the passphrase does not open this code');
    return backupServersKept;
  }

  @override
  Future<String> restoreIdentity(String dir, String code, String passphrase, String displayName) async {
    restored.add((dir, code, passphrase, displayName));
    return 'did:key:z6MkAnn';
  }

  /// The welcome codes [pairingFinish] was given, with their dirs; the join codes [pairingWelcome] was given.
  final finished = <(String, String)>[];
  final looked = <String>[];
  final welcomed = <String>[];

  @override
  Future<(String, String)> pairingStart(String dir, String name) async {
    startedAs = name;
    return ('DSIPJ3-AAAAA-BBBBB', 'QX7K-2DSA');
  }

  /// The name [pairingStart] was given.
  String? startedAs;

  @override
  Future<String> pairingPaste(String dir, String code) async => '$code/DSIPD2-CARD';

  @override
  Future<(String, String)> pairingLook(String join) async {
    looked.add(join);
    return ('${join.split('/').first}/DSIPD2-CARD', 'QX7K-2DSA');
  }

  @override
  Future<String> pairingWelcome(String dir, String join) async {
    welcomed.add(join);
    return 'DSIPW3-q1bKTClKzSvJLM6sUrJSSkzJyy9KTcxRqsoDAA';
  }

  @override
  Future<WelcomeReceived> pairingCheck(String dir, String welcome) async =>
      WelcomeReceived(welcome: welcome, identity: 'did:dsip:ann', name: 'Ann');

  @override
  Future<String> pairingFinish(String dir, String welcome) async {
    finished.add((dir, welcome));
    return 'did:key:z6MkAnn';
  }

  /// The join code's QR form [pairingListen] gives (null: it does not listen); what [pairingReceive] gives next, once;
  /// whether the handoff is stopped; what [pairingSend] was given, and what it answers or throws.
  String? listenQr;
  WelcomeReceived? toReceive;
  bool handoffStopped = false;
  final sent = <(String, String)>[];
  String? sendTo;
  Object? sendFails;

  @override
  Future<String?> pairingListen(String dir, String code) async => listenQr;

  @override
  Future<WelcomeReceived?> pairingReceive(Duration wait) async {
    await Future<void>.delayed(const Duration(milliseconds: 10));
    final r = toReceive;
    toReceive = null;
    return r;
  }

  @override
  Future<void> pairingStop() async => handoffStopped = true;

  /// The invitation [pairingInvite] gives (null: it cannot invite); the check code [pairingInviteAsked] gives next,
  /// once; what [pairingInviteAnswer] was told; the invitations [pairingAsk] was given, and what it answers or throws.
  String? inviteQr;
  String? toWelcome;
  final asked = <(String, String)>[];
  WelcomeReceived? askGives;
  Completer<void>? askWaits;

  @override
  Future<String?> pairingInvite(String dir) async => inviteQr;

  @override
  Future<void> pairingInviteAnswer(bool matches) async => inviteAnswers.add(matches);
  final inviteAnswers = <bool>[];

  @override
  Future<String?> pairingInviteAsked(Duration wait) async {
    await Future<void>.delayed(const Duration(milliseconds: 10));
    final c = toWelcome;
    toWelcome = null;
    return c;
  }

  @override
  Future<WelcomeReceived> pairingAsk(String dir, String invite) async {
    asked.add((dir, invite));
    await askWaits?.future;
    final r = askGives;
    if (r == null) throw StateError('the other device did not welcome this one');
    return r;
  }

  @override
  Future<String?> pairingSend(String join, String welcome) async {
    sent.add((join, welcome));
    if (sendFails != null) throw sendFails!;
    return sendTo;
  }

  /// What [discoverServers] answers for each domain; a domain not here lists none.
  Map<String, Map<String, dynamic>> servers = {};

  /// The domains [discoverServers] was asked for.
  final discovered = <String>[];

  @override
  Future<Map<String, dynamic>> discoverServers(String domain) async {
    discovered.add(domain);
    final found = servers[domain];
    if (found == null) throw StateError('$domain lists no DSIP servers');
    return {'identity': '', ...found, 'server': domain};
  }

  /// What [webCheck] answers.
  List<String> webDiffers = const [];

  /// The DIDs [webMove] moved to, and whether the app was stopped then.
  final moves = <(String, bool)>[];
  bool _running = false;

  @override
  Future<Map<String, dynamic>> webPrepare(String dir, String did, String relay, {String? mailboxDid, String? mailboxUri}) async => {
    'did': did,
    'url': 'https://${did.substring('did:web:'.length).split(':').first}/.well-known/did.json',
    'document': {'id': did, 'service': [{'type': 'DSIPSignaling', 'serviceEndpoint': {'uri': relay}}]},
  };

  @override
  Future<List<String>> webCheck(Map<String, dynamic> plan) async => webDiffers;

  @override
  Future<String> webMove(String dir, Map<String, dynamic> plan) async {
    moves.add((plan['did'] as String, !_running));
    return plan['did'] as String;
  }

  @override
  Future<void> start(Map<String, dynamic> settings) async {
    starts++;
    _running = true;
    if (startFails != null) throw startFails!;
    started = settings;
  }

  @override
  Future<Map<String, dynamic>> command(Map<String, dynamic> command) async {
    commands.add(command);
    return answer(command);
  }

  @override
  Stream<Update> updates() => cancelWaits ? _asTheBridge() : _updates.stream;

  /// Whether a cancelled [updates] answers only at its next update, as the bridge's stream does (a generator over
  /// a port).
  bool cancelWaits = false;

  Stream<Update> _asTheBridge() async* {
    await for (final u in _updates.stream) {
      yield u;
    }
  }

  @override
  Future<void> stop() async {
    _running = false;
    stops++;
    if (stopHangs) await Completer<void>().future;
  }

  /// How many times [start] was asked, whether it started or not.
  int starts = 0;

  /// A [stop] that never comes back.
  bool stopHangs = false;

  /// What [checkForUpdate] finds (null: nothing newer), or throws.
  UpdateInfo? release;
  Object? checkFails;
  Object? installFails;
  int checks = 0;

  /// The update calls made, in order: `download`, `install`.
  final updating = <String>[];

  @override
  String appVersion() => '0.1.0';

  @override
  Future<UpdateInfo?> checkForUpdate() async {
    checks++;
    if (checkFails != null) throw checkFails!;
    return release;
  }

  @override
  Future<void> downloadUpdate() async => updating.add('download');

  @override
  Future<void> installUpdate() async {
    if (installFails != null) throw installFails!;
    updating.add('install');
  }
}
