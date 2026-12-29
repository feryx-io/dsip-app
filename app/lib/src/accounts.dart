import 'dart:convert';
import 'dart:io';
import 'dart:math';

/// The accounts of an install: several identities in one app, as `settings.json` holds them (`dsip-app`'s
/// `accounts.rs`). The first account's settings are at the top level, where an app from before accounts reads its only
/// one, with its label in `account`; the others, each with its label, are in `accounts`.

/// How many accounts one install runs (`accounts.rs`' `MAX`).
const maxAccounts = 5;

/// The first account's id in a file that gives it none.
const firstAccount = 'first';

/// How many colours there are to tell accounts apart by (the theme's `accountColors`).
const accountColourCount = 6;

/// What is the install's and not one identity's: kept at the top level whichever account is first.
const _installs = {'audio', 'audio_input', 'audio_output', 'ring', 'push_gateway'};
const _labels = {'id', 'label', 'colour', 'muted'};

/// One account, as the settings have it.
class Account {
  const Account({required this.id, required this.label, required this.colour, required this.muted, required this.settings});

  /// This install's name for it: random, never the identity, and sent to nobody.
  final String id;

  /// What the user calls it; empty: nothing yet.
  final String label;
  final int colour;

  /// Its calls and messages make no sound and show no alert.
  final bool muted;

  /// Its identity folder, servers and choices; the first account's with the install's own.
  final Map<String, dynamic> settings;

  String get identity => settings['identity'] as String? ?? '';

  static Account _from(Map<String, dynamic>? label, Map<String, dynamic> settings) => Account(
    id: switch (label?['id']) {
      final String id when id.isNotEmpty => id,
      _ => firstAccount,
    },
    label: label?['label'] as String? ?? '',
    colour: label?['colour'] as int? ?? 0,
    muted: label?['muted'] as bool? ?? false,
    settings: settings,
  );

  Map<String, dynamic> get _label => {'id': id, 'label': label, 'colour': colour, if (muted) 'muted': true};
}

Map<String, dynamic> _without(Map<String, dynamic> m, Set<String> keys) => {
  for (final e in m.entries)
    if (!keys.contains(e.key)) e.key: e.value,
};

/// The accounts in [file] (the settings file), the first one first.
List<Account> accountsIn(Map<String, dynamic> file) => [
  Account._from(file['account'] as Map<String, dynamic>?, _without(file, const {'account', 'accounts'})),
  for (final a in (file['accounts'] as List? ?? const []).cast<Map<String, dynamic>>()) Account._from(a, _without(a, _labels)),
];

/// The settings file of [accounts]; with one that was never named, what it was before there were accounts.
Map<String, dynamic> _file(List<Account> accounts, {required bool named}) => {
  ...accounts.first.settings,
  if (named) 'account': accounts.first._label,
  if (accounts.length > 1) 'accounts': [for (final a in accounts.skip(1)) {...a._label, ...a.settings}],
};

Map<String, dynamic> _changed(Map<String, dynamic> file, String id, Account Function(Account) change, {bool name = false}) =>
    _file([for (final a in accountsIn(file)) a.id == id ? change(a) : a], named: name || file.containsKey('account'));

/// [file] with [settings] as account [id]'s own.
Map<String, dynamic> withSettings(Map<String, dynamic> file, String id, Map<String, dynamic> settings) => _changed(
  file,
  id,
  (a) => Account(id: a.id, label: a.label, colour: a.colour, muted: a.muted, settings: settings),
);

/// [file] with account [id] called, coloured or muted otherwise.
Map<String, dynamic> withLabel(Map<String, dynamic> file, String id, {String? label, int? colour, bool? muted}) => _changed(
  file,
  id,
  (a) => Account(id: a.id, label: label ?? a.label, colour: colour ?? a.colour, muted: muted ?? a.muted, settings: a.settings),
  name: true,
);

/// [file] with the account [id] added last, called [label], in the first colour no other has.
Map<String, dynamic> withAccount(Map<String, dynamic> file, String id, String label, Map<String, dynamic> settings) {
  final all = accountsIn(file);
  final used = {for (final a in all) a.colour};
  final colour = [for (var i = 0; i < accountColourCount; i++) i].where((c) => !used.contains(c)).firstOrNull ?? 0;
  final added = Account(id: id, label: label, colour: colour, muted: false, settings: _without(settings, {..._installs, ..._labels}));
  return _file([...all, added], named: true);
}

/// [file] without account [id]. When it is the first, the next one is first from then on: its settings go to the top
/// level, with the sound, the ring and the push gateway of the install, so that an app from before accounts starts as
/// that one. It keeps its id.
Map<String, dynamic> withoutAccount(Map<String, dynamic> file, String id) {
  final all = accountsIn(file);
  final left = [for (final a in all) if (a.id != id) a];
  if (left.isEmpty || left.length == all.length) return file;
  final (was, now) = (all.first, left.first);
  if (was.id != now.id) {
    final stun = now.settings['stun'] as List? ?? const [];
    left[0] = Account(id: now.id, label: now.label, colour: now.colour, muted: now.muted, settings: {
      ...now.settings,
      for (final k in _installs)
        if (was.settings.containsKey(k)) k: was.settings[k],
      // it ran with the first's when it named none
      if (stun.isEmpty && was.settings.containsKey('stun')) 'stun': was.settings['stun'],
    });
  }
  return _file(left, named: true);
}

/// A new account's id.
String newAccountId([Random? random]) {
  final r = random ?? Random.secure();
  return [for (var i = 0; i < 8; i++) r.nextInt(16).toRadixString(16)].join();
}

/// What the screens remember about the accounts, in `accounts.json` beside the settings (which are `dsip-app`'s).
class AccountChoices {
  const AccountChoices({this.filter, this.from, this.chosen});

  /// The only account whose calls, messages and contacts are listed; null: every one's.
  final String? filter;

  /// The account the last call or message to a new address went from: offered for the next one.
  final String? from;

  /// The account Me, Presence and the settings are of.
  final String? chosen;

  static File _in(Directory dir) => File('${dir.path}${Platform.pathSeparator}accounts.json');

  static Future<AccountChoices> load(Directory dir) async {
    try {
      final f = _in(dir);
      if (!await f.exists()) return const AccountChoices();
      final j = jsonDecode(await f.readAsString()) as Map<String, dynamic>;
      return AccountChoices(filter: j['filter'] as String?, from: j['from'] as String?, chosen: j['chosen'] as String?);
    } catch (_) {
      return const AccountChoices();
    }
  }

  Future<void> save(Directory dir) async {
    await dir.create(recursive: true);
    final f = _in(dir);
    final tmp = File('${f.path}.tmp');
    await tmp.writeAsString(jsonEncode({'filter': ?filter, 'from': ?from, 'chosen': ?chosen}));
    await tmp.rename(f.path);
  }
}
