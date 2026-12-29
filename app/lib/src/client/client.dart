import 'dart:async';
import 'dart:convert';

import 'models.dart';

/// What the screens drive: the running app, through `dsip-app`'s commands (as the CLI sends them) and its updates.
/// The real one is [RustClient]; tests use a fake.
abstract class Client {
  /// Make an identity in [dir]; its DID.
  Future<String> initIdentity(String dir, String displayName);

  /// Back up the identity in [dir]: its key sealed under [passphrase], as a recovery code (A6b). The file keeps the
  /// servers in [settings] too, so an install restored from it starts with them.
  Future<IdentityBackup> exportIdentity(String dir, String passphrase, {Map<String, dynamic>? settings});

  /// The servers a backup file's [text] keeps (relay, mailbox, hints_nodes, stun), opened with [passphrase]; null from
  /// a code alone, or from a file made before backups kept them. Throws when the passphrase does not open it.
  Future<Map<String, dynamic>?> backupServers(String text, String passphrase);

  /// Make the identity in [code] (a recovery code, or a backup file's text) this install's, in [dir]; its DID.
  Future<String> restoreIdentity(String dir, String code, String passphrase, String displayName);

  /// The new device's first step in joining an identity: the join code, and the check code both devices show (A6).
  /// [name] is what the device is called in the identity's list of its devices.
  Future<(String, String)> pairingStart(String dir, String name);

  /// The join code [code] of the device joining in [dir] with its keys after it: what is pasted on the other device
  /// when the two are not on one network.
  Future<String> pairingPaste(String dir, String code);

  /// On a device holding the identity: the device whose join code is [join] (in its QR form, or pasted whole: the code
  /// alone does not carry the device's keys), before anything is made for it: the join code with its keys, and the
  /// check code for the person to compare.
  Future<(String, String)> pairingLook(String join);

  /// The person compared the check codes and they match: the welcome code for the device [pairingLook] gave [join]
  /// for, from the identity in [dir].
  Future<String> pairingWelcome(String dir, String join);

  /// Whose welcome code [welcome] is, checked for the new device in [dir], with nothing joined yet.
  Future<WelcomeReceived> pairingCheck(String dir, String welcome);

  /// The new device's last step: joined with the [welcome] code, in [dir]; the identity's DID.
  Future<String> pairingFinish(String dir, String welcome);

  /// The new device in [dir] listens on the local network for its welcome code (the handoff): the join code [code] in
  /// its QR form, with where it listens; null when it cannot (the QR is then the code alone).
  Future<String?> pairingListen(String dir, String code);

  /// A welcome code the handoff received within [wait], checked for this device and not joined yet; null when none
  /// came.
  Future<WelcomeReceived?> pairingReceive(Duration wait);

  /// Stop the handoff.
  Future<void> pairingStop();

  /// The device holding the identity in [dir] invites a new one (it has no camera to scan a join code with): it
  /// listens on the local network, and this is the invitation as a QR code's text for the new device to scan; null
  /// when it cannot.
  Future<String?> pairingInvite(String dir);

  /// The check code of the device that scanned the invitation and asked within [wait]; null when none did. It waits
  /// for [pairingInviteAnswer].
  Future<String?> pairingInviteAsked(Duration wait);

  /// Whether the check codes match: the device that asked is welcomed, or told no.
  Future<void> pairingInviteAnswer(bool matches);

  /// The new device in [dir] asks the device whose invitation it scanned ([invite]) for its welcome code, and
  /// waits while the person compares the check codes there. Checked for this device, not joined yet.
  Future<WelcomeReceived> pairingAsk(String dir, String invite);

  /// Send [welcome] to the new device at the addresses its join code's QR form ([join]) carries: the address that took
  /// it, or null when [join] carries none (it was typed). Throws when none took it.
  Future<String?> pairingSend(String join, String welcome);

  /// The document the identity in [dir] would serve as [did] (a `did:web`), naming [relay] and the mailbox: `{did, url,
  /// document}` (A6d). Nothing changes yet.
  Future<Map<String, dynamic>> webPrepare(String dir, String did, String relay, {String? mailboxDid, String? mailboxUri});

  /// How what the domain of [plan] serves differs from what it must, each in a sentence; empty when it serves it.
  Future<List<String>> webCheck(Map<String, dynamic> plan);

  /// Make the identity in [dir] the `did:web` of [plan]; its new DID. Only while the app is stopped.
  Future<String> webMove(String dir, Map<String, dynamic> plan);

  /// The settings for a new device from the servers [domain] lists at its `/.well-known/dsip`: one relay and one
  /// mailbox from its pools, its hints nodes and STUN servers, and `server`; `identity` empty, for the caller to fill.
  /// Throws, saying why, when the domain lists none or a list this app cannot use.
  Future<Map<String, dynamic>> discoverServers(String domain);

  /// Start the app from [settings] (`dsip-app`'s `Settings` as JSON).
  Future<void> start(Map<String, dynamic> settings);

  /// Do [command] (`{"command": "call", "to": …}`), as the account its `account` names (none: the first); the response (`{"response": "ok"}`, `{"response": "error",
  /// "message": …}`, …).
  Future<Map<String, dynamic>> command(Map<String, dynamic> command);

  /// Each account's state now, then after every change, until the app stops; and each account that did not start.
  Stream<Update> updates();

  Future<void> stop();

  /// Try again the accounts that did not start; [updates] says how it went. The others are not touched.
  Future<void> retryAccounts();

  /// The running account [id] is called [label] from now on, and is [muted] or not: what the system shows of its calls
  /// and messages, and whether they make a sound.
  Future<void> labelAccount(String id, String label, {required bool muted});

  /// Delete the identity in [dir] from this device: its keys and everything in the folder. Only once its account is
  /// stopped.
  Future<void> deleteIdentity(String dir);

  /// One line for the app's log ([readLog]): what the screens did, beside what the core did.
  void log(String line);

  /// This copy's version.
  String appVersion();

  /// The latest release when it is newer than this copy; null when this is the latest. Throws an [UpdateFailure].
  Future<UpdateInfo?> checkForUpdate();

  /// Fetch the release [checkForUpdate] found, checked against its signed manifest.
  Future<void> downloadUpdate();

  /// Install the release fetched once this process has gone, and start the app again: the caller quits right after.
  Future<void> installUpdate();
}

/// Why a check for a newer release, or fetching it, failed.
class UpdateFailure implements Exception {
  const UpdateFailure(this.reason, {this.unreachable = false});

  /// What the updater says of a failure. A server it never reached is marked in the text (`rust/src/api/update.rs`).
  factory UpdateFailure.told(String text) => text.startsWith(_unreachable)
      ? UpdateFailure(text.substring(_unreachable.length), unreachable: true)
      : UpdateFailure(text);

  static const _unreachable = 'unreachable: ';

  final String reason;

  /// The update server was not reached, after several attempts: a matter of the connection.
  final bool unreachable;

  @override
  String toString() => reason;
}

/// A welcome code the new device received over the local network: the code, and the identity it is from.
class WelcomeReceived {
  const WelcomeReceived({required this.welcome, required this.identity, required this.name});
  factory WelcomeReceived.fromJson(Map<String, dynamic> j) =>
      WelcomeReceived(welcome: j['welcome'] as String, identity: j['identity'] as String, name: j['name'] as String);
  final String welcome;
  final String identity;
  final String name;
}

/// A backup of an identity: its DID, the recovery code, and the text of a file holding it.
class IdentityBackup {
  const IdentityBackup({required this.identity, required this.code, required this.file});
  factory IdentityBackup.fromJson(Map<String, dynamic> j) =>
      IdentityBackup(identity: j['identity'] as String, code: j['code'] as String, file: j['file'] as String);
  final String identity;
  final String code;
  final String file;
}

/// A response that is an error: its message; null otherwise.
String? errorOf(Map<String, dynamic> response) =>
    response['response'] == 'error' ? response['message'] as String? ?? 'error' : null;

Map<String, dynamic> decode(String json) => jsonDecode(json) as Map<String, dynamic>;
