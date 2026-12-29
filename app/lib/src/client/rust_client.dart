import 'dart:convert';

import 'package:flutter_rust_bridge/flutter_rust_bridge_for_generated.dart' show AnyhowException;

import '../rust/api/app.dart' as bridge;
import '../rust/api/update.dart' as update;
import 'client.dart';
import 'models.dart';

/// The app itself: `dsip-app` in this process, through the bridge (`rust/src/api/app.rs`).
class RustClient implements Client {
  @override
  Future<String> initIdentity(String dir, String displayName) =>
      bridge.initIdentity(dir: dir, displayName: displayName);

  @override
  Future<IdentityBackup> exportIdentity(String dir, String passphrase, {Map<String, dynamic>? settings}) async {
    final kept = settings == null ? null : jsonEncode(settings);
    final json = await bridge.exportIdentity(dir: dir, passphrase: passphrase, settings: kept);
    return IdentityBackup.fromJson(jsonDecode(json) as Map<String, dynamic>);
  }

  @override
  Future<Map<String, dynamic>?> backupServers(String text, String passphrase) async {
    final json = await bridge.backupServers(text: text, passphrase: passphrase);
    return json == null ? null : jsonDecode(json) as Map<String, dynamic>;
  }

  @override
  Future<String> restoreIdentity(String dir, String code, String passphrase, String displayName) =>
      bridge.restoreIdentity(dir: dir, code: code, passphrase: passphrase, displayName: displayName);

  (String, String) _codes(String json) {
    final j = jsonDecode(json) as Map<String, dynamic>;
    return (j['code'] as String, j['check'] as String);
  }

  @override
  Future<(String, String)> pairingStart(String dir, String name) async =>
      _codes(await bridge.pairingStart(dir: dir, name: name));

  @override
  Future<String> pairingPaste(String dir, String code) => bridge.pairingPaste(dir: dir, code: code);

  @override
  Future<(String, String)> pairingLook(String join) async {
    final j = jsonDecode(await bridge.pairingLook(join: join)) as Map<String, dynamic>;
    return (j['join'] as String, j['check'] as String);
  }

  @override
  Future<String> pairingWelcome(String dir, String join) => bridge.pairingWelcome(dir: dir, join: join);

  @override
  Future<WelcomeReceived> pairingCheck(String dir, String welcome) async =>
      WelcomeReceived.fromJson(jsonDecode(await bridge.pairingCheck(dir: dir, welcome: welcome)) as Map<String, dynamic>);

  @override
  Future<String> pairingFinish(String dir, String welcome) => bridge.pairingFinish(dir: dir, welcome: welcome);

  @override
  Future<String?> pairingListen(String dir, String code) => bridge.pairingListen(dir: dir, code: code);

  @override
  Future<WelcomeReceived?> pairingReceive(Duration wait) async {
    final j = await bridge.pairingReceive(waitMs: wait.inMilliseconds);
    return j == null ? null : WelcomeReceived.fromJson(jsonDecode(j) as Map<String, dynamic>);
  }

  @override
  Future<void> pairingStop() => bridge.pairingStop();

  @override
  Future<String?> pairingInvite(String dir) => bridge.pairingInvite(dir: dir);

  @override
  Future<String?> pairingInviteAsked(Duration wait) => bridge.pairingInviteAsked(waitMs: wait.inMilliseconds);

  @override
  Future<void> pairingInviteAnswer(bool matches) => bridge.pairingInviteAnswer(matches: matches);

  @override
  Future<WelcomeReceived> pairingAsk(String dir, String invite) async =>
      WelcomeReceived.fromJson(jsonDecode(await bridge.pairingAsk(dir: dir, invite: invite)) as Map<String, dynamic>);

  @override
  Future<String?> pairingSend(String join, String welcome) => bridge.pairingSend(join: join, welcome: welcome);

  @override
  Future<Map<String, dynamic>> webPrepare(String dir, String did, String relay, {String? mailboxDid, String? mailboxUri}) async =>
      jsonDecode(await bridge.webPrepare(dir: dir, did: did, relay: relay, mailboxDid: mailboxDid, mailboxUri: mailboxUri))
          as Map<String, dynamic>;

  @override
  Future<List<String>> webCheck(Map<String, dynamic> plan) async =>
      (jsonDecode(await bridge.webCheck(plan: jsonEncode(plan))) as List).cast<String>();

  @override
  Future<String> webMove(String dir, Map<String, dynamic> plan) => bridge.webMove(dir: dir, plan: jsonEncode(plan));

  @override
  Future<Map<String, dynamic>> discoverServers(String domain) async =>
      jsonDecode(await bridge.discoverServers(domain: domain)) as Map<String, dynamic>;

  @override
  Future<void> start(Map<String, dynamic> settings) => bridge.start(settings: jsonEncode(settings));

  @override
  Future<Map<String, dynamic>> command(Map<String, dynamic> command) async =>
      decode(await bridge.command(command: jsonEncode(command)));

  @override
  Stream<Update> updates() => bridge.updates().map((line) => Update.fromJson(decode(line)));

  @override
  Future<void> stop() => bridge.stop();

  @override
  Future<void> retryAccounts() => bridge.retryAccounts();

  @override
  Future<void> labelAccount(String id, String label, {required bool muted}) =>
      bridge.labelAccount(account: id, label: label, muted: muted);

  @override
  Future<void> deleteIdentity(String dir) => bridge.deleteIdentity(dir: dir);

  @override
  void log(String line) => bridge.logLine(line: line);

  @override
  String appVersion() => update.appVersion();

  @override
  Future<UpdateInfo?> checkForUpdate() async {
    final j = jsonDecode(await _updating(update.checkForUpdate));
    return j == null ? null : UpdateInfo.fromJson(j as Map<String, dynamic>);
  }

  @override
  Future<void> downloadUpdate() => _updating(update.downloadUpdate);

  @override
  Future<void> installUpdate() => _updating(update.installUpdate);

  /// [ask] of the updater, its failure as one the screens can say.
  static Future<T> _updating<T>(Future<T> Function() ask) async {
    try {
      return await ask();
    } on AnyhowException catch (e) {
      throw UpdateFailure.told(e.message);
    }
  }
}
