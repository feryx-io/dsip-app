import 'dart:convert';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../../l10n/app_localizations.dart';
import '../alerts.dart';
import '../client/client.dart' show errorOf;
import '../client/models.dart';
import '../controller.dart';
import '../log_file.dart';
import 'accounts.dart';
import 'attachments.dart' show pickToSend;
import 'backup_file.dart';
import 'block.dart';
import 'first_run.dart' show hintsCheck;
import 'update.dart';
import 'scan.dart';

/// The settings: the sound devices calls use (chosen at once, kept for the next start), where the app connects (its
/// relay, mailbox, hints node and STUN server: saved, then the app starts again with them), and the identity's backup
/// (A6b).
class SettingsScreen extends StatelessWidget {
  const SettingsScreen({super.key, required this.controller, required this.state});
  final Controller controller;
  final AppState state;

  @override
  Widget build(BuildContext context) {
    final s = Strings.of(context);
    final heading = Theme.of(context).textTheme.titleMedium;
    final sound = [
        // A phone's microphone and speaker follow the call's route (the call's screen), not a list here.
        if (controller.mobile == null) ...[
          Text(s.settingsSound, style: heading),
          const SizedBox(height: 8),
          SoundSettings(controller: controller, audio: controller.audio ?? state.audio),
          const SizedBox(height: 8),
          // a call ringing here rings on the speaker (a phone's system rings for it: no switch there)
          SwitchListTile(
            key: const Key('sound-ring'),
            contentPadding: EdgeInsets.zero,
            title: Text(s.settingsRing),
            subtitle: Text(s.settingsRingHint),
            value: controller.ring,
            onChanged: controller.setRing,
          ),
          const Divider(height: 32),
        ],
    ];
    // what belongs to one identity: the account chosen
    final own = [
        Text(s.settingsCalls, style: heading),
        // §19.4: off, a caller this identity has not accepted (and that has not accepted it) is refused and asked to
        // introduce itself; the app starts again to change it, so not while a call is up
        SwitchListTile(
          key: const Key('calls-from-anyone'),
          contentPadding: EdgeInsets.zero,
          title: Text(s.settingsCallsFromAnyone),
          subtitle: Text(s.settingsCallsFromAnyoneHint),
          value: controller.callsFromAnyone,
          onChanged: controller.inCall || controller.restarting ? null : controller.setCallsFromAnyone,
        ),
        HoldMusicSettings(key: ValueKey('hold-music-${controller.chosen}'), controller: controller, state: state),
        const Divider(height: 32),
        Text(s.blockedTitle, style: heading),
        const SizedBox(height: 8),
        BlockedSettings(controller: controller, state: controller.stateOf(controller.chosen) ?? state),
        const Divider(height: 32),
        Text(s.navMessages, style: heading),
        // M§10.5: what the user reads is theirs to tell; the app starts again to change it
        SwitchListTile(
          key: const Key('read-receipts'),
          contentPadding: EdgeInsets.zero,
          title: Text(s.settingsReadReceipts),
          subtitle: Text(s.settingsReadReceiptsHint),
          value: controller.readReceipts,
          onChanged: controller.inCall || controller.restarting ? null : controller.setReadReceipts,
        ),
        const Divider(height: 32),
        Text(s.settingsConnection, style: heading),
        const SizedBox(height: 8),
        ConnectionSettings(key: ValueKey('connection-${controller.chosen}'), controller: controller),
        const Divider(height: 32),
        Text(s.settingsBackup, style: heading),
        const SizedBox(height: 8),
        BackupSettings(controller: controller),
        const Divider(height: 32),
        Text(s.settingsDevices, style: heading),
        const SizedBox(height: 8),
        DevicesSettings(controller: controller),
        const Divider(height: 32),
        Text(s.settingsWeb, style: heading),
        const SizedBox(height: 8),
        WebSettings(controller: controller),
        const Divider(height: 32),
    ];
    final rest = [
        Text(s.settingsAlerts, style: heading),
        AlertsSettings(controller: controller),
        // the app's own log, to send when something goes wrong; only where the app keeps one
        if (keepsLog(controller.store.dir)) ...[
          const Divider(height: 32),
          Text(s.settingsLog, style: heading),
          const SizedBox(height: 8),
          LogSettings(controller: controller),
        ],
        const Divider(height: 32),
        Text(s.settingsAbout, style: heading),
        const SizedBox(height: 8),
        AboutSettings(controller: controller),
    ];
    final accounts = [
      Text(s.accountsTitle, key: const Key('accounts'), style: heading),
      const SizedBox(height: 8),
      AccountsSettings(controller: controller),
      const Divider(height: 32),
    ];
    return ListView(
      padding: const EdgeInsets.all(16),
      children: controller.several
          ? [
              ...accounts,
              Text(s.settingsOfAccount, style: Theme.of(context).textTheme.titleLarge),
              const SizedBox(height: 8),
              AccountChooser(controller: controller),
              if (controller.failed.containsKey(controller.chosen)) AccountDown(controller: controller, account: controller.chosen),
              ...own,
              Text(s.settingsOfApp, style: Theme.of(context).textTheme.titleLarge),
              const SizedBox(height: 16),
              ...sound,
              ...rest,
            ]
          // with one, the way to a second is after everything that is its own
          : [...sound, ...own, ...accounts, ...rest],
    );
  }
}

/// What the other side hears while a call is held, as the account chosen: nothing, the app's own piece, or a file.
class HoldMusicSettings extends StatefulWidget {
  const HoldMusicSettings({super.key, required this.controller, required this.state});
  final Controller controller;
  final AppState state;

  @override
  State<HoldMusicSettings> createState() => _HoldMusicSettingsState();
}

class _HoldMusicSettingsState extends State<HoldMusicSettings> {
  /// A file is being made ready.
  bool _busy = false;
  String? _error;

  /// One more each time the user chose, so that the list shows what is, where they went back from picking a file.
  int _asked = 0;

  Future<void> _choose(String? play) async {
    if (_busy || play == null || play == 'chosen') return;
    final path = play == 'file' ? (await pickToSend())?.$1 : null;
    if (!mounted) return;
    if (play == 'file' && path == null) return setState(() => _asked++);
    setState(() {
      _busy = true;
      _error = null;
    });
    final r = await widget.controller.run({'command': 'hold_music', 'on': play != 'none', 'path': ?path}, account: widget.state.account);
    if (!mounted) return;
    setState(() {
      _asked++;
      _busy = false;
      _error = errorOf(r);
    });
  }

  @override
  Widget build(BuildContext context) {
    final s = Strings.of(context);
    final music = widget.state.holdMusic;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        const SizedBox(height: 8),
        KeyedSubtree(
          key: ValueKey('hold-music-${music.play}-${music.name}-$_asked'),
          child: DropdownMenu<String>(
            key: const Key('hold-music'),
            label: Text(s.settingsHoldMusic),
            width: 420,
            enabled: !_busy,
            initialSelection: music.play == 'file' ? 'chosen' : music.play,
            dropdownMenuEntries: [
              DropdownMenuEntry(value: 'own', label: s.holdMusicOwn),
              DropdownMenuEntry(value: 'none', label: s.holdMusicNone),
              if (music.play == 'file') DropdownMenuEntry(value: 'chosen', label: music.name ?? ''),
              DropdownMenuEntry(value: 'file', label: s.holdMusicFile),
            ],
            onSelected: _choose,
          ),
        ),
        const SizedBox(height: 4),
        Semantics(container: true, child: Text(s.settingsHoldMusicHint, style: Theme.of(context).textTheme.bodyMedium)),
        if (_busy) const SizedBox(width: 420, child: LinearProgressIndicator()),
        if (_error case final e?) Text(e, style: TextStyle(color: Theme.of(context).colorScheme.error)),
      ],
    );
  }
}

/// Which alerts to show: any at all, then messages, requests and calls (all on by default).
class AlertsSettings extends StatelessWidget {
  const AlertsSettings({super.key, required this.controller});
  final Controller controller;

  @override
  Widget build(BuildContext context) {
    final s = Strings.of(context);
    final a = controller.alertSettings;
    Widget kind(String key, String title, bool on, AlertSettings Function(bool) set) => SwitchListTile(
      key: Key(key),
      contentPadding: const EdgeInsetsDirectional.only(start: 16),
      title: Text(title),
      value: a.enabled && on,
      onChanged: a.enabled ? (v) => controller.setAlerts(set(v)) : null,
    );
    return Column(
      children: [
        SwitchListTile(
          key: const Key('alerts-enabled'),
          contentPadding: EdgeInsets.zero,
          title: Text(s.alertsEnabled),
          subtitle: Text(s.alertsEnabledHint),
          value: a.enabled,
          onChanged: (v) => controller.setAlerts(a.copyWith(enabled: v)),
        ),
        kind('alerts-messages', s.alertsMessages, a.messages, (v) => a.copyWith(messages: v)),
        kind('alerts-requests', s.alertsRequests, a.requests, (v) => a.copyWith(requests: v)),
        kind('alerts-calls', s.alertsCalls, a.calls, (v) => a.copyWith(calls: v)),
        if (controller.callScreenOff)
          ListTile(
            key: const Key('alerts-call-screen'),
            contentPadding: EdgeInsets.zero,
            leading: const Icon(Icons.screen_lock_portrait),
            title: Text(s.callScreenOff),
            trailing: TextButton(onPressed: controller.openCallScreenSettings, child: Text(s.callScreenOpen)),
          ),
      ],
    );
  }
}

/// The microphone and speaker: the system's default of each, or one the system offers.
class SoundSettings extends StatelessWidget {
  const SoundSettings({super.key, required this.controller, required this.audio});
  final Controller controller;
  final AudioState audio;

  @override
  Widget build(BuildContext context) {
    final s = Strings.of(context);
    if (audio.host != 'system') {
      return Text(audio.host == 'tone' ? s.settingsSoundTone : s.settingsSoundNone);
    }
    Widget pick(String kind, String label, String? chosen) {
      final devices = audio.devices.where((d) => d.kind == kind).toList();
      // a device chosen and gone shows as the default, which is what the app uses then
      final value = devices.any((d) => d.id == chosen) ? chosen : null;
      return DropdownMenu<String?>(
        key: Key('audio-$kind'),
        label: Text(label),
        width: 420,
        initialSelection: value,
        dropdownMenuEntries: [
          DropdownMenuEntry(value: null, label: s.settingsSoundDefault),
          for (final d in devices)
            DropdownMenuEntry(value: d.id, label: d.isDefault ? s.settingsSoundSystemDefault(d.name) : d.name),
        ],
        onSelected: (id) => controller.chooseAudio(
          input: kind == 'input' ? id : audio.input,
          output: kind == 'output' ? id : audio.output,
        ),
      );
    }

    return Wrap(
      spacing: 16,
      runSpacing: 16,
      crossAxisAlignment: WrapCrossAlignment.center,
      children: [
        // keyed by the choice, so a change from elsewhere (the CLI) shows
        KeyedSubtree(key: ValueKey('in-${audio.input}'), child: pick('input', s.settingsMicrophone, audio.input)),
        KeyedSubtree(key: ValueKey('out-${audio.output}'), child: pick('output', s.settingsSpeaker, audio.output)),
        IconButton(
          tooltip: s.settingsSoundRefresh,
          icon: const Icon(Icons.refresh),
          onPressed: () => controller.run({'command': 'audio_devices'}, account: controller.running.firstOrNull?.account),
        ),
      ],
    );
  }
}

/// The relay, mailbox, hints node and STUN server, from the settings saved; saving them starts the app again.
class ConnectionSettings extends StatefulWidget {
  const ConnectionSettings({super.key, required this.controller});
  final Controller controller;

  @override
  State<ConnectionSettings> createState() => _ConnectionSettingsState();
}

class _ConnectionSettingsState extends State<ConnectionSettings> {
  final _form = GlobalKey<FormState>();
  late final Map<String, dynamic> _saved = widget.controller.accountSettings ?? {};
  late final _relay = TextEditingController(text: _saved['relay'] as String? ?? '');
  late final _mailbox = TextEditingController(text: (_saved['mailbox'] as Map?)?['uri'] as String? ?? '');
  late final _mailboxDid = TextEditingController(text: (_saved['mailbox'] as Map?)?['did'] as String? ?? '');
  late final _hints = TextEditingController(text: _first('hints_nodes'));
  late final _stun = TextEditingController(text: _first('stun'));
  bool _busy = false;

  String _first(String key) => ((_saved[key] as List?) ?? const []).cast<String>().firstOrNull ?? '';

  @override
  void dispose() {
    for (final c in [_relay, _mailbox, _mailboxDid, _hints, _stun]) {
      c.dispose();
    }
    super.dispose();
  }

  String? _text(TextEditingController c) => c.text.trim().isEmpty ? null : c.text.trim();

  /// The settings saved, with what this form edits replaced: the rest (identity, audio, ca, …) kept.
  Map<String, dynamic> _edited() {
    // the settings as they are now: the sound's choices on this screen save on their own, after this form was made
    final s = {...(widget.controller.accountSettings ?? _saved)}..removeWhere((k, _) => const {'relay', 'mailbox', 'hints_nodes', 'stun'}.contains(k));
    final mailbox = _text(_mailbox);
    final hints = _text(_hints);
    final stun = _text(_stun);
    // a second hints node or STUN server (the CLI can set several) is kept behind the one shown
    List<String> rest(String key) => ((_saved[key] as List?) ?? const []).cast<String>().skip(1).toList();
    return {
      ...s,
      'relay': _text(_relay)!,
      if (mailbox != null) 'mailbox': {'uri': mailbox, 'did': _text(_mailboxDid)!},
      if (hints != null) 'hints_nodes': [hints, ...rest('hints_nodes')],
      if (stun != null) 'stun': [stun, ...rest('stun')],
    };
  }

  Future<void> _save() async {
    if (!_form.currentState!.validate()) return;
    final s = Strings.of(context);
    final busy = widget.controller.inCall;
    final go = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(s.settingsRestartTitle),
        content: Text(busy ? s.settingsRestartCalls : s.settingsRestartBody),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context, false), child: Text(s.cancel)),
          FilledButton(onPressed: () => Navigator.pop(context, true), child: Text(s.settingsRestart)),
        ],
      ),
    );
    if (go != true) return;
    setState(() => _busy = true);
    await widget.controller.restartAccount(_edited());
    if (mounted) setState(() => _busy = false);
  }

  @override
  Widget build(BuildContext context) {
    final s = Strings.of(context);
    Widget field(String key, TextEditingController c, String label, {String? hint, String? Function(String?)? check}) =>
        Padding(
          padding: const EdgeInsets.only(bottom: 12),
          child: TextFormField(
            key: Key('settings-$key'),
            controller: c,
            decoration: InputDecoration(labelText: label, hintText: hint),
            validator: check,
          ),
        );
    return Align(
      alignment: Alignment.centerLeft,
      child: ConstrainedBox(
      constraints: const BoxConstraints(maxWidth: 560),
      child: Form(
        key: _form,
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            ListTile(
              contentPadding: EdgeInsets.zero,
              title: Text(s.settingsIdentityFolder),
              subtitle: SelectableText(_saved['identity'] as String? ?? ''),
            ),
            field(
              'relay',
              _relay,
              s.firstRunRelay,
              hint: s.firstRunRelayHint,
              check: (v) => (v ?? '').trim().startsWith('wss://') ? null : s.firstRunRelayNeeded,
            ),
            field('mailbox', _mailbox, s.firstRunMailbox, hint: s.firstRunMailboxHint),
            field(
              'mailbox-did',
              _mailboxDid,
              s.firstRunMailboxDid,
              check: (v) => _text(_mailbox) != null && (v ?? '').trim().isEmpty ? s.firstRunMailboxDidNeeded : null,
            ),
            field(
              'hints',
              _hints,
              s.firstRunHints,
              hint: s.firstRunHintsHint,
              check: (v) => hintsCheck(s, v, mailbox: _text(_mailbox)),
            ),
            field('stun', _stun, s.settingsStun, hint: s.settingsStunHint),
            Align(
              alignment: Alignment.centerLeft,
              child: FilledButton(
                key: const Key('settings-save'),
                onPressed: _busy ? null : _save,
                child: Text(s.settingsSave),
              ),
            ),
          ],
        ),
      ),
      ),
    );
  }
}

/// The identity's backup (A6b): a recovery code made under a passphrase, shown to write down or copy.
class BackupSettings extends StatelessWidget {
  const BackupSettings({super.key, required this.controller});
  final Controller controller;

  @override
  Widget build(BuildContext context) {
    final s = Strings.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(s.settingsBackupIntro),
        const SizedBox(height: 8),
        OutlinedButton.icon(
          key: const Key('backup'),
          icon: const Icon(Icons.key_outlined),
          label: Text(s.settingsBackupMake),
          onPressed: () => showDialog<void>(context: context, builder: (_) => BackupDialog(controller: controller, settings: controller.accountSettings ?? const {})),
        ),
      ],
    );
  }
}

/// The passphrase twice, then the code.
class BackupDialog extends StatefulWidget {
  const BackupDialog({super.key, required this.controller, required this.settings});
  final Controller controller;

  /// The settings of the account backed up: its identity's folder, and the servers a backup keeps.
  final Map<String, dynamic> settings;

  @override
  State<BackupDialog> createState() => _BackupDialogState();
}

class _BackupDialogState extends State<BackupDialog> {
  final _form = GlobalKey<FormState>();
  final _passphrase = TextEditingController();
  final _again = TextEditingController();
  bool _busy = false;
  String? _failed;
  String? _code;

  /// The backup file's text: the code, and the names and identities followed, sealed (when there are any).
  String? _file;

  /// Whose backup it is.
  String? _identity;

  @override
  void dispose() {
    _passphrase.dispose();
    _again.dispose();
    super.dispose();
  }

  Future<void> _make() async {
    if (!_form.currentState!.validate()) return;
    setState(() {
      _busy = true;
      _failed = null;
    });
    try {
      final dir = widget.settings['identity'] as String? ?? '';
      final backup = await widget.controller.client.exportIdentity(
        dir,
        _passphrase.text,
        settings: widget.settings,
      );
      if (mounted) {
        setState(() {
          _code = backup.code;
          _file = backup.file;
          _identity = backup.identity;
        });
      }
    } catch (e) {
      if (mounted) setState(() => _failed = Strings.of(context).backupFailed('$e'));
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  @override
  Widget build(BuildContext context) {
    final s = Strings.of(context);
    final code = _code;
    final withContacts = _file?.contains('DSIPC1-') ?? false;
    if (code != null) {
      return AlertDialog(
        title: Text(s.backupCodeTitle),
        content: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text(s.backupCodeBody),
            const SizedBox(height: 12),
            SelectableText(code, key: const Key('code'), style: const TextStyle(fontFamily: 'monospace')),
            // the names given and the identities followed are in the file's text, sealed, not in the code
            if (withContacts) ...[const SizedBox(height: 12), Text(s.backupContactsBody)],
            if (_identity case final String did when did.startsWith('did:web:')) ...[const SizedBox(height: 12), Text(s.backupWebBody(did))],
          ],
        ),
        actions: [
          // the whole text, the names with it, as a file kept where the person chooses: restored from on the first run
          TextButton(
            key: const Key('save-file'),
            onPressed: () async {
              final messenger = ScaffoldMessenger.maybeOf(context);
              try {
                if (await saveBackupFile(backupFileName(DateTime.now()), _file!)) {
                  messenger?.showSnackBar(SnackBar(content: Text(s.backupSaved)));
                }
              } catch (e) {
                messenger?.showSnackBar(SnackBar(content: Text(s.backupSaveFailed('$e'))));
              }
            },
            child: Text(s.backupSaveFile),
          ),
          if (withContacts)
            TextButton(
              key: const Key('copy-file'),
              onPressed: () async {
                await Clipboard.setData(ClipboardData(text: _file!));
                if (context.mounted) ScaffoldMessenger.maybeOf(context)?.showSnackBar(SnackBar(content: Text(s.backupCopied)));
              },
              child: Text(s.backupCopyFile),
            ),
          TextButton(
            onPressed: () async {
              await Clipboard.setData(ClipboardData(text: code));
              if (context.mounted) ScaffoldMessenger.maybeOf(context)?.showSnackBar(SnackBar(content: Text(s.backupCopied)));
            },
            child: Text(s.backupCopy),
          ),
          FilledButton(onPressed: () => Navigator.pop(context), child: Text(s.backupDone)),
        ],
      );
    }
    return AlertDialog(
      title: Text(s.backupTitle),
      content: Form(
        key: _form,
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            TextFormField(
              key: const Key('passphrase'),
              controller: _passphrase,
              obscureText: true,
              decoration: InputDecoration(labelText: s.backupPassphrase, helperText: s.backupPassphraseHint, helperMaxLines: 3),
              validator: (v) => (v ?? '').characters.length < 10 ? s.backupPassphraseShort : null,
            ),
            const SizedBox(height: 12),
            TextFormField(
              key: const Key('again'),
              controller: _again,
              obscureText: true,
              decoration: InputDecoration(labelText: s.backupPassphraseAgain),
              validator: (v) => v != _passphrase.text ? s.backupPassphraseDiffers : null,
            ),
            if (_failed != null) ...[
              const SizedBox(height: 12),
              Text(_failed!, style: TextStyle(color: Theme.of(context).colorScheme.error)),
            ],
          ],
        ),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.pop(context), child: Text(s.backupCancel)),
        FilledButton(onPressed: _busy ? null : _make, child: Text(s.backupMake)),
      ],
    );
  }
}

/// The identity on a domain of the person's own (A6d): the document to serve, a check of what the domain serves, and
/// the move once it does.
class WebSettings extends StatelessWidget {
  const WebSettings({super.key, required this.controller});
  final Controller controller;

  @override
  Widget build(BuildContext context) {
    final s = Strings.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(s.settingsWebIntro),
        const SizedBox(height: 8),
        OutlinedButton.icon(
          key: const Key('web'),
          icon: const Icon(Icons.language),
          label: Text(s.settingsWebStart),
          onPressed: () => showDialog<void>(context: context, builder: (_) => WebDialog(controller: controller)),
        ),
      ],
    );
  }
}

/// The DID, then the document and its URL, then the check, then the move.
class WebDialog extends StatefulWidget {
  const WebDialog({super.key, required this.controller});
  final Controller controller;

  @override
  State<WebDialog> createState() => _WebDialogState();
}

class _WebDialogState extends State<WebDialog> {
  final _form = GlobalKey<FormState>();
  final _did = TextEditingController();
  Map<String, dynamic>? _plan;
  List<String>? _differs;
  bool _busy = false;
  String? _failed;

  @override
  void dispose() {
    _did.dispose();
    super.dispose();
  }

  Future<void> _step(Future<void> Function() work) async {
    setState(() {
      _busy = true;
      _failed = null;
    });
    try {
      await work();
    } catch (e) {
      if (mounted) setState(() => _failed = Strings.of(context).webFailed('$e'));
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  Future<void> _prepare() async {
    if (!_form.currentState!.validate()) return;
    final settings = widget.controller.accountSettings ?? const {};
    final mailbox = settings['mailbox'] as Map<String, dynamic>?;
    await _step(() async {
      final plan = await widget.controller.client.webPrepare(
        settings['identity'] as String? ?? '',
        _did.text.trim(),
        settings['relay'] as String? ?? '',
        mailboxDid: mailbox?['did'] as String?,
        mailboxUri: mailbox?['uri'] as String?,
      );
      if (mounted) {
        setState(() {
          _plan = plan;
          _differs = null;
        });
      }
    });
  }

  Future<void> _check() => _step(() async {
    final differs = await widget.controller.client.webCheck(_plan!);
    if (mounted) setState(() => _differs = differs);
  });

  Future<void> _move() async {
    final s = Strings.of(context);
    final did = _plan!['did'] as String;
    final sure = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(s.webMoveConfirmTitle),
        content: Text(s.webMoveConfirm(did)),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context, false), child: Text(s.backupCancel)),
          FilledButton(key: const Key('web-move-sure'), onPressed: () => Navigator.pop(context, true), child: Text(s.webMove)),
        ],
      ),
    );
    if (sure != true || !mounted) return;
    final plan = _plan!;
    Navigator.pop(context);
    await widget.controller.moveToWeb(plan);
  }

  @override
  Widget build(BuildContext context) {
    final s = Strings.of(context);
    final plan = _plan;
    final differs = _differs;
    return AlertDialog(
      title: Text(s.webTitle),
      content: SingleChildScrollView(
        child: Form(
          key: _form,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              TextFormField(
                key: const Key('web-did'),
                controller: _did,
                decoration: InputDecoration(labelText: s.webDid, helperText: s.webDidHint),
                validator: (v) => (v ?? '').trim().startsWith('did:web:') ? null : s.webDidNeeded,
                onChanged: (_) => setState(() {
                  _plan = null;
                  _differs = null;
                }),
              ),
              if (plan != null) ...[
                const SizedBox(height: 12),
                Text(s.webServe(plan['url'] as String)),
                const SizedBox(height: 8),
                SelectableText(
                  const JsonEncoder.withIndent('  ').convert(plan['document']),
                  key: const Key('web-document'),
                  style: const TextStyle(fontFamily: 'monospace', fontSize: 12),
                ),
              ],
              if (differs != null) ...[
                const SizedBox(height: 12),
                Text(differs.isEmpty ? s.webServed : s.webDiffers(differs.join('; ')), key: const Key('web-check')),
              ],
              if (_failed != null) ...[
                const SizedBox(height: 12),
                Text(_failed!, style: TextStyle(color: Theme.of(context).colorScheme.error)),
              ],
            ],
          ),
        ),
      ),
      actions: [
        TextButton(onPressed: () => Navigator.pop(context), child: Text(s.backupCancel)),
        if (plan != null)
          TextButton(
            onPressed: () => Clipboard.setData(ClipboardData(text: const JsonEncoder.withIndent('  ').convert(plan['document']))),
            child: Text(s.backupCopy),
          ),
        if (plan == null) FilledButton(onPressed: _busy ? null : _prepare, child: Text(s.webPrepare)),
        if (plan != null && differs?.isEmpty != true) FilledButton(onPressed: _busy ? null : _check, child: Text(s.webCheck)),
        if (plan != null && differs?.isEmpty == true) FilledButton(onPressed: _busy ? null : _move, child: Text(s.webMove)),
      ],
    );
  }
}

/// Another device of this identity (A6): the new device's join code in, the welcome code out, and the check code
/// both show.
/// The app's log, shared or saved as a file ([readLog]): for the person to send when asked what went wrong.
class LogSettings extends StatefulWidget {
  const LogSettings({super.key, required this.controller});
  final Controller controller;

  @override
  State<LogSettings> createState() => _LogSettingsState();
}

class _LogSettingsState extends State<LogSettings> {
  /// What the last press came to, said under the buttons.
  String? _said;

  Future<void> _send({required bool share}) async {
    final s = Strings.of(context);
    final dir = widget.controller.store.dir;
    String said;
    try {
      final text = await readLog(dir);
      if (text == null) {
        said = s.settingsLogEmpty;
      } else if (share) {
        // one file for the sheet, in the app's folder, written over each time
        final file = File('${dir.path}${Platform.pathSeparator}dsip-log.txt');
        await file.writeAsString(text);
        said = await shareFile(file.path) ? '' : s.settingsLogNotShared;
      } else {
        said = await saveBackupFile(logFileName(DateTime.now()), text) ? s.settingsLogSaved : '';
      }
    } catch (e) {
      said = '$e';
    }
    if (mounted) setState(() => _said = said.isEmpty ? null : said);
  }

  @override
  Widget build(BuildContext context) {
    final s = Strings.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(s.settingsLogIntro),
        const SizedBox(height: 8),
        Wrap(
          spacing: 8,
          runSpacing: 8,
          children: [
            // a phone hands it to another app (mail, a message); a desktop saves it where the person chooses
            if (widget.controller.mobile != null)
              FilledButton.tonalIcon(
                key: const Key('log-share'),
                icon: const Icon(Icons.share),
                label: Text(s.settingsLogShare),
                onPressed: () => _send(share: true),
              ),
            OutlinedButton.icon(
              key: const Key('log-save'),
              icon: const Icon(Icons.save_alt),
              label: Text(s.settingsLogSave),
              onPressed: () => _send(share: false),
            ),
          ],
        ),
        if (_said != null) ...[
          const SizedBox(height: 8),
          Text(_said!, key: const Key('log-said'), style: Theme.of(context).textTheme.bodySmall),
        ],
      ],
    );
  }
}

class DevicesSettings extends StatelessWidget {
  const DevicesSettings({super.key, required this.controller});
  final Controller controller;

  @override
  Widget build(BuildContext context) {
    final s = Strings.of(context);
    final state = controller.stateOf(controller.chosen);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        // the identity key adds devices and removes them: a device that joined does not hold it
        Text(state == null || state.me.holdsKey ? s.settingsDevicesIntro : s.settingsDevicesElsewhere),
        for (final d in state?.devices ?? const <DeviceView>[])
          ListTile(
            key: Key('device-${d.device}'),
            contentPadding: EdgeInsets.zero,
            leading: const Icon(Icons.devices_outlined),
            title: Text(d.name ?? s.deviceUnnamed),
            subtitle: Text(
              s.deviceAdded(
                MaterialLocalizations.of(context).formatMediumDate(DateTime.fromMillisecondsSinceEpoch(d.addedAt * 1000)),
                d.check,
              ),
            ),
            trailing: TextButton(
              key: Key('remove-${d.device}'),
              onPressed: () => _remove(context, d),
              child: Text(s.deviceRemove),
            ),
          ),
        const SizedBox(height: 8),
        if (state == null || state.me.holdsKey)
          OutlinedButton.icon(
            key: const Key('add-device'),
            icon: const Icon(Icons.add),
            label: Text(s.settingsAddDevice),
            onPressed: () => showDialog<void>(context: context, builder: (_) => AddDeviceDialog(controller: controller)),
          ),
      ],
    );
  }

  Future<void> _remove(BuildContext context, DeviceView d) async {
    final s = Strings.of(context);
    final name = d.name ?? s.deviceUnnamed;
    final web = controller.stateOf(controller.chosen)?.me.identity.startsWith('did:web:') ?? false;
    final reason = await showDialog<String>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(s.deviceRemoveTitle(name)),
        content: Text([s.deviceRemoveWhat, if (web) s.deviceRemoveWeb].join('\n\n')),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context), child: Text(s.cancel)),
          TextButton(key: const Key('remove-unused'), onPressed: () => Navigator.pop(context, 'retired'), child: Text(s.deviceRemoveUnused)),
          FilledButton(key: const Key('remove-lost'), onPressed: () => Navigator.pop(context, 'lost'), child: Text(s.deviceRemoveLost)),
        ],
      ),
    );
    if (reason == null) return;
    final r = await controller.run({'command': 'remove_device', 'device': d.device, 'reason': reason});
    if (r['response'] == 'ok' && context.mounted) {
      ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(s.deviceRemoved(name))));
    }
  }
}

class AddDeviceDialog extends StatefulWidget {
  const AddDeviceDialog({super.key, required this.controller});
  final Controller controller;

  @override
  State<AddDeviceDialog> createState() => _AddDeviceDialogState();
}

class _AddDeviceDialogState extends State<AddDeviceDialog> {
  final _form = GlobalKey<FormState>();
  final _join = TextEditingController();

  /// The device looked at, waiting for the person to compare its check code: that, and its join code with its keys;
  /// null for the join code when it asked through the invitation.
  ({String check, String? join})? _asking;
  String? _welcome;
  bool _refused = false;
  bool _busy = false;
  String? _failed;

  /// The join code as scanned, in its QR form with where the new device listens (the handoff); the field holds the
  /// code alone.
  String? _scanned;

  /// Where the welcome code was sent, or why it was not.
  String? _sentTo;
  String? _notSent;

  /// The invitation this device shows for the new device to scan (a desktop has no camera to scan a join code
  /// with); null when it cannot listen. Whether the device that asked was welcomed.
  String? _inviteQr;
  bool _invited = false;
  bool _inviting = false;

  @override
  void initState() {
    super.initState();
    _invite();
  }

  Future<void> _invite() async {
    final client = widget.controller.client;
    try {
      final qr = await client.pairingInvite(widget.controller.accountSettings?['identity'] as String? ?? '');
      if (!mounted || qr == null) return;
      setState(() => _inviteQr = qr);
      _inviting = true;
      while (mounted && _inviting) {
        final check = await client.pairingInviteAsked(const Duration(seconds: 1));
        if (check == null || !mounted || !_inviting) continue;
        // it waits on its connection: the invitation is stopped once it is answered
        setState(() => _asking = (check: check, join: null));
        return;
      }
    } catch (e) {
      if (mounted) setState(() => _failed = Strings.of(context).webFailed('$e'));
    }
  }

  void _stopInviting() {
    if (!_inviting) return;
    _inviting = false;
    widget.controller.client.pairingStop();
  }

  @override
  void dispose() {
    _stopInviting();
    _join.dispose();
    super.dispose();
  }

  /// Run [step], with what it throws said under the form.
  Future<void> _do(Future<void> Function() step) async {
    setState(() {
      _busy = true;
      _failed = null;
    });
    try {
      await step();
    } catch (e) {
      if (mounted) setState(() => _failed = Strings.of(context).webFailed('$e'));
    } finally {
      if (mounted) setState(() => _busy = false);
    }
  }

  /// The join code given: the device it is of, and its check code to compare. Nothing is made for it yet.
  Future<void> _look() async {
    if (!_form.currentState!.validate()) return;
    await _do(() async {
      _stopInviting();
      final (join, check) = await widget.controller.client.pairingLook(_scannedJoin ?? _join.text.trim());
      if (mounted) setState(() => _asking = (check: check, join: join));
    });
  }

  /// The join code as scanned, when the field still holds that one: it says where the new device listens.
  String? get _scannedJoin => _scanned != null && _scanned!.split('/').first.trim() == _join.text.trim() ? _scanned : null;

  /// The person compared the check codes.
  Future<void> _answer(bool matches) => _do(() async {
    final client = widget.controller.client;
    final join = _asking!.join;
    setState(() => _asking = null);
    if (join == null) {
      try {
        await client.pairingInviteAnswer(matches);
        if (matches) await widget.controller.run({'command': 'device_added'});
        if (mounted) setState(() => matches ? _invited = true : _refused = true);
      } catch (_) {
        if (mounted) setState(() => _refused = true);
        rethrow;
      } finally {
        _stopInviting();
      }
      return;
    }
    if (!matches) {
      setState(() => _refused = true);
      return;
    }
    final welcome = await client.pairingWelcome(widget.controller.accountSettings?['identity'] as String? ?? '', join);
    await widget.controller.run({'command': 'device_added'});
    if (mounted) setState(() => _welcome = welcome);
    // scanned with where the new device listens: sent there, and shown in case it does not arrive
    if (_scannedJoin case final scanned?) {
      try {
        final to = await client.pairingSend(scanned, welcome);
        if (mounted) setState(() => _sentTo = to);
      } catch (e) {
        if (mounted) setState(() => _notSent = '$e');
      }
    }
  });

  @override
  Widget build(BuildContext context) {
    final s = Strings.of(context);
    final welcome = _welcome;
    final entering = _asking == null && !_refused && !_invited && welcome == null;
    return AlertDialog(
      title: Text(s.addDeviceTitle),
      content: SingleChildScrollView(
        child: Form(
          key: _form,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              if (_asking case (:final check, join: _)) ...[
                Text(s.addDeviceCompare(check), key: const Key('compare'), style: Theme.of(context).textTheme.titleMedium),
                const SizedBox(height: 8),
                Text(s.addDeviceCompareWhy),
              ] else if (_refused)
                Text(s.addDeviceRefused, key: const Key('refused'))
              else if (_invited)
                Text(s.addDeviceInvited, key: const Key('invited'))
              else if (entering)
                TextFormField(
                  key: const Key('join'),
                  controller: _join,
                  minLines: 2,
                  maxLines: 4,
                  decoration: InputDecoration(labelText: s.addDeviceJoin),
                  validator: (v) => (v ?? '').trim().isEmpty ? s.addDeviceJoinNeeded : null,
                ),
              if (entering)
                ScanButton(
                  prefix: 'DSIPJ',
                  into: _join,
                  onScanned: () => setState(() {
                    // the QR form: the code, then where the new device listens
                    final text = _join.text.trim();
                    _scanned = text.contains('/') ? text : null;
                    _join.text = text.split('/').first;
                  }),
                )
              else if (welcome != null && _sentTo != null)
                Text(s.addDeviceSent, key: const Key('welcome-sent'))
              else if (welcome != null) ...[
                if (_notSent != null) ...[Text(s.addDeviceNotSent(_notSent!), key: const Key('welcome-not-sent')), const SizedBox(height: 8)],
                Text(s.addDeviceWelcome),
                const SizedBox(height: 8),
                SelectableText(welcome, key: const Key('welcome-code'), style: const TextStyle(fontFamily: 'monospace', fontSize: 12)),
              ],
              // no camera here to scan the new device's join code with: the new device scans this instead
              if (entering && _inviteQr != null) ...[
                const SizedBox(height: 12),
                Text(s.addDeviceInvite),
                const SizedBox(height: 8),
                Center(child: CodeQr(_inviteQr!, key: const Key('invite-qr'))),
              ],
              if (_failed != null) ...[
                const SizedBox(height: 12),
                Text(_failed!, style: TextStyle(color: Theme.of(context).colorScheme.error)),
              ],
            ],
          ),
        ),
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.pop(context),
          child: Text(entering || _asking != null ? s.backupCancel : s.backupDone),
        ),
        if (welcome != null)
          TextButton(onPressed: () => Clipboard.setData(ClipboardData(text: welcome)), child: Text(s.backupCopy)),
        if (entering) FilledButton(onPressed: _busy ? null : _look, child: Text(s.addDeviceNext)),
        if (_asking != null) ...[
          TextButton(key: const Key('codes-differ'), onPressed: _busy ? null : () => _answer(false), child: Text(s.addDeviceDiffer)),
          FilledButton(key: const Key('codes-match'), onPressed: _busy ? null : () => _answer(true), child: Text(s.addDeviceMatch)),
        ],
      ],
    );
  }
}
