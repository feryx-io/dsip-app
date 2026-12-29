import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../../l10n/app_localizations.dart';
import '../controller.dart';
import '../settings.dart';
import 'backup_file.dart';
import 'scan.dart';

/// The server the first run offers: where a new user's relay and mailbox are found (its `/.well-known/dsip`).
const defaultServer = 'feryx.io';

/// How the first run finds its identity.
enum Origin { make, folder, restore, join }

/// The first run: make an identity, restore one from its recovery code (A6b), join one as another device (A6c), or
/// name a folder holding one; and say where its servers are: a domain listing them ([defaultServer]), or by hand its
/// relay, and its mailbox and a hints node if it has them.
///
/// The same ways add an account to an app that has one ([adding]): a page of its own then, which asks what to call it.
class FirstRun extends StatefulWidget {
  const FirstRun({super.key, required this.controller, this.adding});
  final Controller controller;

  /// The id of the account being added; null on the first run.
  final String? adding;

  @override
  State<FirstRun> createState() => _FirstRunState();
}

class _FirstRunState extends State<FirstRun> {
  final _form = GlobalKey<FormState>();
  /// What the user calls the account being added.
  final _label = TextEditingController();
  final _name = TextEditingController();

  /// Where an identity made here goes.
  String get _dir => switch (widget.adding) {
    final id? => widget.controller.store.identityOf(id),
    null => widget.controller.store.defaultIdentity,
  };
  final _folder = TextEditingController();
  final _relay = TextEditingController();
  final _mailbox = TextEditingController();
  final _mailboxDid = TextEditingController();
  final _hints = TextEditingController();
  final _server = TextEditingController(text: defaultServer);
  final _code = TextEditingController();
  final _passphrase = TextEditingController();
  final _welcome = TextEditingController();

  /// The invitation scanned off a device that has the identity and no camera (A6).
  final _invite = TextEditingController();
  Origin _origin = Origin.make;

  /// The relay and mailbox typed in, not found at [_server].
  bool _byHand = false;

  /// The join code and check code, once this device has started joining (A6).
  (String, String)? _join;

  /// The join code's QR form, with where this device listens for its welcome code (the handoff); null when it does not.
  String? _joinQr;

  /// Whether the join code was copied with this device's keys, to paste on a device on another network.
  bool _joinCopied = false;

  /// The identity a welcome code came from over the local network: its name and DID.
  (String, String)? _received;
  bool _listening = false;

  /// Whether this device has asked an inviting one, where the person now compares the check codes.
  bool _asking = false;
  bool _busy = false;
  String? _failed;

  @override
  void dispose() {
    _stopListening();
    for (final c in [_label, _name, _folder, _relay, _mailbox, _mailboxDid, _hints, _server, _code, _passphrase, _welcome, _invite]) {
      c.dispose();
    }
    super.dispose();
  }

  Future<void> _startJoin() async {
    try {
      final client = widget.controller.client;
      final dir = _dir;
      final codes = await client.pairingStart(dir, await widget.controller.deviceName());
      if (!mounted) return;
      setState(() => _join = codes);
      // and listen for the welcome code: a phone that scans the QR sends it back by itself
      final qr = await client.pairingListen(dir, codes.$1);
      if (!mounted || qr == null) return;
      setState(() => _joinQr = qr);
      _listening = true;
      while (mounted && _listening) {
        final got = await client.pairingReceive(const Duration(seconds: 1));
        if (got == null || !mounted || !_listening) continue;
        setState(() {
          _welcome.text = got.welcome;
          _received = (got.name, got.identity);
        });
        _stopListening();
      }
    } catch (e) {
      if (mounted) setState(() => _failed = Strings.of(context).firstRunFailed('$e'));
    }
  }

  /// The invitation scanned: this device asks the one showing it for its welcome code.
  Future<void> _ask() async {
    setState(() {
      _asking = true;
      _failed = null;
    });
    try {
      final got = await widget.controller.client.pairingAsk(_dir, _invite.text.trim());
      if (!mounted) return;
      setState(() {
        _welcome.text = got.welcome;
        _received = (got.name, got.identity);
      });
      _stopListening();
    } catch (e) {
      if (mounted) setState(() => _failed = Strings.of(context).firstRunFailed('$e'));
    } finally {
      if (mounted) setState(() => _asking = false);
    }
  }

  void _stopListening() {
    if (!_listening) return;
    _listening = false;
    widget.controller.client.pairingStop();
  }

  String? _text(TextEditingController c) => c.text.trim().isEmpty ? null : c.text.trim();

  Future<void> _start() async {
    if (!_form.currentState!.validate()) return;
    final s = Strings.of(context);
    setState(() {
      _busy = true;
      _failed = null;
    });
    final identity = _origin == Origin.folder ? _text(_folder)! : _dir;
    // a welcome code that was pasted: whose it is is said first, and the next press joins
    if (_origin == Origin.join && _received == null) {
      try {
        final got = await widget.controller.client.pairingCheck(identity, _welcome.text.trim());
        if (mounted) setState(() => _received = (got.name, got.identity));
      } catch (e) {
        if (mounted) setState(() => _failed = s.firstRunFailed('$e'));
      } finally {
        if (mounted) setState(() => _busy = false);
      }
      return;
    }
    // a backup file keeps the servers it was made with: those, rather than any named here
    Map<String, dynamic>? kept;
    if (_origin == Origin.restore) {
      try {
        kept = await widget.controller.client.backupServers(_code.text.trim(), _passphrase.text);
      } catch (e) {
        if (mounted) {
          setState(() {
            _failed = s.firstRunFailed('$e');
            _busy = false;
          });
        }
        return;
      }
    }
    final Map<String, dynamic> settings;
    if (kept != null) {
      settings = {...kept, 'identity': identity};
    } else if (_byHand) {
      settings = settingsFor(
        identity: identity,
        relay: _text(_relay)!,
        mailboxUri: _text(_mailbox),
        mailboxDid: _text(_mailboxDid),
        hintsNode: _text(_hints),
      );
    } else {
      final server = _text(_server)!;
      try {
        settings = {...await widget.controller.client.discoverServers(server), 'identity': identity};
      } catch (e) {
        if (mounted) {
          setState(() {
            _failed = s.firstRunServersFailed(server, '$e');
            _busy = false;
          });
        }
        return;
      }
    }
    try {
      final displayName = _origin == Origin.folder || _origin == Origin.join ? null : _text(_name);
      final restore = _origin == Origin.restore ? (_code.text.trim(), _passphrase.text) : null;
      final joinWelcome = _origin == Origin.join ? _welcome.text.trim() : null;
      if (widget.adding case final id?) {
        // a call that came meanwhile is not ended for it
        if (!widget.controller.canChangeAccounts) throw s.accountsInCall;
        await widget.controller.addAccount(
          id: id,
          label: _text(_label)!,
          settings: settings,
          displayName: displayName,
          restore: restore,
          joinWelcome: joinWelcome,
        );
        if (mounted) Navigator.pop(context);
      } else {
        await widget.controller.setUp(settings: settings, displayName: displayName, restore: restore, joinWelcome: joinWelcome);
      }
    } catch (e) {
      if (mounted) setState(() => _failed = Strings.of(context).firstRunFailed('$e'));
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _openFile() async {
    try {
      final text = await openBackupFile();
      if (text != null && mounted) {
        setState(() {
          _code.text = text.trim();
          _failed = null;
        });
      }
    } catch (e) {
      if (mounted) setState(() => _failed = Strings.of(context).firstRunOpenFailed('$e'));
    }
  }

  @override
  Widget build(BuildContext context) {
    final s = Strings.of(context);
    return Scaffold(
      appBar: widget.adding == null ? null : AppBar(title: Text(s.accountAdd)),
      body: Center(
        child: SingleChildScrollView(
          padding: const EdgeInsets.all(24),
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 480),
            child: Form(
              key: _form,
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.stretch,
                children: [
                  if (widget.adding == null) ...[
                    Text(s.firstRunTitle, style: Theme.of(context).textTheme.headlineMedium),
                    const SizedBox(height: 8),
                    Text(s.firstRunIntro),
                  ] else ...[
                    Text(s.accountAddIntro),
                    const SizedBox(height: 16),
                    TextFormField(
                      key: const Key('new-account-label'),
                      controller: _label,
                      decoration: InputDecoration(labelText: s.accountLabel, helperText: s.accountLabelHint),
                      validator: (v) => (v ?? '').trim().isEmpty ? s.accountLabelNeeded : null,
                    ),
                  ],
                  if (widget.controller.setUpAgain) ...[
                    const SizedBox(height: 12),
                    Semantics(
                      liveRegion: true,
                      child: Card(
                        key: const Key('set-up-again'),
                        color: Theme.of(context).colorScheme.secondaryContainer,
                        child: Padding(
                          padding: const EdgeInsets.all(12),
                          child: Text(s.firstRunSetUpAgain, style: TextStyle(color: Theme.of(context).colorScheme.onSecondaryContainer)),
                        ),
                      ),
                    ),
                  ],
                  const SizedBox(height: 16),
                  SegmentedButton<Origin>(
                    segments: [
                      ButtonSegment(value: Origin.make, label: Text(s.firstRunNew)),
                      ButtonSegment(value: Origin.restore, label: Text(s.firstRunRestore)),
                      ButtonSegment(value: Origin.join, label: Text(s.firstRunJoin)),
                      ButtonSegment(value: Origin.folder, label: Text(s.firstRunExisting)),
                    ],
                    selected: {_origin},
                    // the chosen one is shown by its fill; a check mark beside the label only crowds it on a phone
                    showSelectedIcon: false,
                    onSelectionChanged: (v) {
                      setState(() => _origin = v.first);
                      if (v.first == Origin.join && _join == null) _startJoin();
                    },
                  ),
                  const SizedBox(height: 16),
                  if (_origin == Origin.restore) ...[
                    TextFormField(
                      key: const Key('code'),
                      controller: _code,
                      minLines: 2,
                      maxLines: 6,
                      decoration: InputDecoration(labelText: s.firstRunCode, helperText: s.firstRunCodeHint),
                      validator: (v) => (v ?? '').trim().isEmpty ? s.firstRunCodeNeeded : null,
                    ),
                    // a backup saved as a file: its text, as if pasted
                    Align(
                      alignment: AlignmentDirectional.centerStart,
                      child: TextButton.icon(
                        key: const Key('open-file'),
                        icon: const Icon(Icons.file_open_outlined),
                        label: Text(s.firstRunOpenFile),
                        onPressed: _busy ? null : _openFile,
                      ),
                    ),
                    Text(s.firstRunRestoreServers, style: Theme.of(context).textTheme.bodySmall),
                    const SizedBox(height: 12),
                    TextFormField(
                      key: const Key('passphrase'),
                      controller: _passphrase,
                      obscureText: true,
                      decoration: InputDecoration(labelText: s.backupPassphrase),
                      validator: (v) => (v ?? '').isEmpty ? s.backupPassphraseNeeded : null,
                    ),
                    const SizedBox(height: 12),
                  ],
                  if (_origin == Origin.join) ...[
                    Text(s.firstRunJoinIntro),
                    const SizedBox(height: 8),
                    if (_join case (final code, final check)) ...[
                      InputDecorator(
                        decoration: InputDecoration(labelText: s.firstRunJoinCode),
                        child: SelectableText(code, key: const Key('join-code'), style: const TextStyle(fontFamily: 'monospace')),
                      ),
                      const SizedBox(height: 8),
                      Center(child: CodeQr(_joinQr ?? code, key: const Key('join-qr'))),
                      if (_joinQr != null && _received == null) ...[
                        const SizedBox(height: 4),
                        Text(s.firstRunJoinNearby, key: const Key('join-nearby')),
                      ],
                      // not on one network: the code with this device's keys, to paste on the other
                      TextButton.icon(
                        key: const Key('join-copy'),
                        icon: const Icon(Icons.copy_outlined),
                        label: Text(_joinCopied ? s.firstRunJoinCopied : s.firstRunJoinCopy),
                        onPressed: () async {
                          final text = await widget.controller.client.pairingPaste(_dir, code);
                          await Clipboard.setData(ClipboardData(text: text));
                          if (mounted) setState(() => _joinCopied = true);
                        },
                      ),
                      // the device that has the identity has no camera: it shows a code for this one to scan
                      if (_received == null && !_asking) ScanButton(prefix: 'DSIPH', into: _invite, onScanned: _ask),
                      const SizedBox(height: 4),
                      Text(s.firstRunCheckCode(check), key: const Key('check-code'), style: Theme.of(context).textTheme.titleMedium),
                      if (_asking) ...[
                        const SizedBox(height: 4),
                        Text(s.firstRunConfirmThere, key: const Key('confirm-there')),
                        const SizedBox(height: 8),
                        const LinearProgressIndicator(),
                      ],
                    ] else
                      const LinearProgressIndicator(),
                    const SizedBox(height: 12),
                    TextFormField(
                      key: const Key('welcome'),
                      controller: _welcome,
                      // another code: whose it is has not been said
                      onChanged: (_) => setState(() => _received = null),
                      minLines: 2,
                      maxLines: 6,
                      decoration: InputDecoration(labelText: s.firstRunWelcome, helperText: s.firstRunWelcomeHint),
                      validator: (v) => (v ?? '').trim().isEmpty ? s.firstRunWelcomeNeeded : null,
                    ),
                    // from the network: whose it is, before anything joins
                    if (_received case (final name, final identity)) ...[
                      const SizedBox(height: 4),
                      Text(s.firstRunWelcomeReceived(name, identity), key: const Key('welcome-received')),
                    ],
                  ] else if (_origin == Origin.folder)
                    TextFormField(
                      key: const Key('folder'),
                      controller: _folder,
                      decoration: InputDecoration(labelText: s.firstRunFolder, helperText: s.firstRunFolderHint),
                      validator: (v) => (v ?? '').trim().isEmpty ? s.firstRunFolderNeeded : null,
                    )
                  else
                    TextFormField(
                      key: const Key('name'),
                      controller: _name,
                      decoration: InputDecoration(labelText: s.firstRunName, helperText: s.firstRunNameHint),
                      validator: (v) => (v ?? '').trim().isEmpty ? s.firstRunNameNeeded : null,
                    ),
                  const SizedBox(height: 12),
                  if (!_byHand)
                    TextFormField(
                      key: const Key('server'),
                      controller: _server,
                      keyboardType: TextInputType.url,
                      decoration: InputDecoration(
                        labelText: s.firstRunServer,
                        helperText: s.firstRunServerHint,
                        helperMaxLines: 3,
                      ),
                      validator: (v) => (v ?? '').trim().isEmpty ? s.firstRunServerNeeded : null,
                    ),
                  Align(
                    alignment: AlignmentDirectional.centerStart,
                    child: TextButton(
                      key: const Key('by-hand'),
                      onPressed: _busy ? null : () => setState(() => _byHand = !_byHand),
                      child: Text(_byHand ? s.firstRunByServer : s.firstRunByHand),
                    ),
                  ),
                  if (_byHand) ...[
                    TextFormField(
                      key: const Key('relay'),
                      controller: _relay,
                      decoration: InputDecoration(labelText: s.firstRunRelay, hintText: s.firstRunRelayHint),
                      validator: (v) => (v ?? '').trim().startsWith('wss://') ? null : s.firstRunRelayNeeded,
                    ),
                    const SizedBox(height: 12),
                    TextFormField(
                      key: const Key('mailbox'),
                      controller: _mailbox,
                      decoration: InputDecoration(labelText: s.firstRunMailbox, hintText: s.firstRunMailboxHint),
                    ),
                    const SizedBox(height: 12),
                    TextFormField(
                      key: const Key('mailbox-did'),
                      controller: _mailboxDid,
                      decoration: InputDecoration(labelText: s.firstRunMailboxDid),
                      validator: (v) =>
                          _text(_mailbox) != null && (v ?? '').trim().isEmpty ? s.firstRunMailboxDidNeeded : null,
                    ),
                    const SizedBox(height: 12),
                    TextFormField(
                      key: const Key('hints'),
                      controller: _hints,
                      decoration: InputDecoration(labelText: s.firstRunHints, hintText: s.firstRunHintsHint),
                      validator: (v) => hintsCheck(s, v, mailbox: _text(_mailbox)),
                    ),
                  ],
                  const SizedBox(height: 24),
                  if (_failed != null) ...[
                    Text(_failed!, style: TextStyle(color: Theme.of(context).colorScheme.error)),
                    const SizedBox(height: 12),
                  ],
                  FilledButton(onPressed: _busy ? null : _start, child: Text(widget.adding == null ? s.firstRunStart : s.accountAdd)),
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// Whether `v` will do as the hints node: an https address, and present whenever there is a mailbox, since a contact
/// finds a did:dsip identity's mailbox only through its hint (core §8.3), and with none the messages go nowhere.
/// Plain http is taken only for a node on this machine or this network ([plainHttpIsLocal]): across the internet it
/// shows anyone on the path whom this device looks up.
String? hintsCheck(Strings s, String? v, {required String? mailbox}) {
  final h = (v ?? '').trim();
  if (h.isEmpty) return mailbox == null ? null : s.firstRunHintsNeeded;
  if (h.startsWith('https://')) return null;
  if (!h.startsWith('http://')) return s.firstRunHintsBad;
  return plainHttpIsLocal(h) ? null : s.firstRunHintsPlain;
}

/// Whether the http address `url` names this machine or a private network: `localhost`, a loopback address, or an
/// address in 10/8, 172.16/12 or 192.168/16.
bool plainHttpIsLocal(String url) {
  final host = Uri.tryParse(url)?.host ?? '';
  if (host == 'localhost' || host == '::1') return true;
  final p = host.split('.').map(int.tryParse).toList();
  if (p.length != 4 || p.any((n) => n == null || n < 0 || n > 255)) return false;
  final a = p[0]!, b = p[1]!;
  return a == 127 || a == 10 || (a == 192 && b == 168) || (a == 172 && b >= 16 && b <= 31);
}
