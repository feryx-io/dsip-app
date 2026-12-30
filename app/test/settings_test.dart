import 'dart:convert';
import 'dart:io';

import 'package:dsip_app/src/app.dart';
import 'package:dsip_app/src/client/client.dart';
import 'package:dsip_app/src/controller.dart';
import 'package:dsip_app/src/settings.dart';
import 'package:dsip_app/src/screens/settings.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

import 'fake_client.dart';
import 'package:dsip_app/src/screens/attachments.dart' show pickToSend;
import 'package:dsip_app/src/screens/scan.dart';
import 'package:dsip_app/src/screens/backup_file.dart';
import 'eventually.dart';

/// The settings fixture, from `dsip-app`'s `wire_fixture` test: an `audio` change with microphones and speakers (a
/// speaker chosen), and `Settings` with every field the screen edits, which `dsip-app` reads back.
Map<String, dynamic> settingsFixture() =>
    jsonDecode(File('test/fixtures/settings.json').readAsStringSync()) as Map<String, dynamic>;

void main() {
  late Directory dir;
  late FakeClient client;
  late Controller controller;
  late Map<String, dynamic> state;
  late Map<String, dynamic> saved;
  final f = settingsFixture();

  setUp(() {
    dir = Directory.systemTemp.createTempSync('dsip-app-test');
    client = FakeClient();
    controller = Controller(client, SettingsStore(dir));
    state = fixture()['state'] as Map<String, dynamic>;
    state['audio'] = (f['audio'] as Map<String, dynamic>)['audio'];
    saved = {...f['settings'] as Map<String, dynamic>};
  });
  tearDown(() => dir.deleteSync(recursive: true));

  /// The app started from the fixture's settings, on the Settings screen.
  Future<void> open(WidgetTester tester) async {
    await tester.binding.setSurfaceSize(const Size(1200, 1250));
    await tester.runAsync(() => SettingsStore(dir).save(saved));
    await tester.pumpWidget(DsipApp(controller: controller));
    await tester.runAsync(controller.load);
    client.push(state);
    await tester.pumpAndSettle();
    await tester.tap(find.text('Me'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Settings'));
    await tester.pumpAndSettle();
  }

  String shown(WidgetTester tester, String key) =>
      tester.widget<TextField>(find.descendant(of: find.byKey(Key(key)), matching: find.byType(TextField))).controller!.text;

  testWidgets('the devices chosen show, and a new choice is made and kept', (tester) async {
    await open(tester);
    expect(shown(tester, 'audio-input'), "The system's default");
    expect(shown(tester, 'audio-output'), 'USB headset');

    await tester.tap(find.byKey(const Key('audio-input')));
    await tester.pumpAndSettle();
    expect(find.text("Built-in microphone (the system's default)").last, findsOneWidget);
    await tester.runAsync(() => tester.tap(find.widgetWithText(MenuItemButton, 'USB headset').hitTestable().first));
    await eventually(tester, () => client.commands.isNotEmpty, what: 'the device chosen');
    await tester.pumpAndSettle();
    await tester.tap(find.byTooltip('Look for devices again'));
    await tester.pump();

    expect(client.commands, [
      {'command': 'choose_audio', 'input': 'mic-2', 'output': 'spk-2'},
      {'command': 'audio_devices'},
    ]);
    final kept = await tester.runAsync(() => SettingsStore(dir).load());
    expect((kept!['audio_input'], kept['audio_output']), ('mic-2', 'spk-2'));
  });

  testWidgets('the ring for incoming calls is turned on and off, and the choice kept', (tester) async {
    await open(tester);
    // the fixture's settings have it off
    SwitchListTile ring() => tester.widget<SwitchListTile>(find.byKey(const Key('sound-ring')));
    expect(ring().value, isFalse);
    await tester.runAsync(() => tester.tap(find.byKey(const Key('sound-ring'))));
    await eventually(tester, () async => (await SettingsStore(dir).load())?['ring'] == true, what: 'the ring kept in the settings');
    await tester.pumpAndSettle();
    expect(client.commands, [
      {'command': 'ring', 'on': true},
    ]);
    expect(ring().value, isTrue);
    final kept = await tester.runAsync(() => SettingsStore(dir).load());
    expect(kept!['ring'], isTrue);
  });

  testWidgets('others are told what is read only when the user says so', (tester) async {
    state['calls'] = <dynamic>[];
    await open(tester);
    final tile = find.byKey(const Key('read-receipts'));
    expect(tester.widget<SwitchListTile>(tile).value, isFalse);
    await tester.ensureVisible(tile);
    await tester.pumpAndSettle();
    await tester.runAsync(() => tester.tap(tile));
    await eventually(tester, () => client.logged.any((l) => l.startsWith('restart: started')), what: 'started again with the choice');
    expect(client.started!['read_receipts'], isTrue);
    client.push(state);
    await tester.pumpAndSettle();
    expect(tester.widget<SwitchListTile>(tile).value, isTrue);
  });

  testWidgets('hold music: silence, the app\'s tune or a file, at once; what is wrong with a file is said', (tester) async {
    state['hold_music'] = {'play': 'own'};
    await open(tester);
    client.push(state);
    await tester.pumpAndSettle();
    client.commands.clear();
    final menu = find.byKey(const Key('hold-music'));
    String shows() => tester.widget<TextField>(find.descendant(of: menu, matching: find.byType(TextField))).controller!.text;
    Future<void> pick(String label) async {
      await tester.ensureVisible(menu);
      await tester.tap(menu);
      await tester.pumpAndSettle();
      await tester.tap(find.text(label).last);
      await tester.pumpAndSettle();
    }

    expect(shows(), "DSIP's own tune");
    final was = pickToSend;
    addTearDown(() => pickToSend = was);
    await pick('Silence');
    pickToSend = () async => null;
    await pick('Choose a file…');
    expect(shows(), "DSIP's own tune", reason: 'what is');
    pickToSend = () async => ('/m/evening.mp3', 'evening.mp3');
    await pick('Choose a file…');
    expect(client.commands, [
      {'command': 'hold_music', 'on': false},
      {'command': 'hold_music', 'on': true, 'path': '/m/evening.mp3'},
    ], reason: 'going back from the picker changes nothing');
    client.push({...state, 'hold_music': {'play': 'file', 'name': 'evening.mp3'}});
    await tester.pumpAndSettle();
    expect(shows(), 'evening.mp3');
    client.answer = (_) => {'response': 'error', 'message': 'there is no sound in this file'};
    await pick('Choose a file…');
    expect(find.descendant(of: find.byType(HoldMusicSettings), matching: find.text('there is no sound in this file')), findsOneWidget);
  });

  testWidgets('a stranger is refused unless anyone may call: the switch starts the app again with the choice', (tester) async {
    // no call up: the app starts again to change it, so the switch waits for calls to end
    state['calls'] = <dynamic>[];
    // as on a quiet phone: a cancelled stream of updates answers only at the next update, and none comes
    client.cancelWaits = true;
    await open(tester);
    SwitchListTile anyone() => tester.widget<SwitchListTile>(find.byKey(const Key('calls-from-anyone')));
    // settings without the choice: strangers are refused
    expect(saved.containsKey('calls_from_anyone'), isFalse);
    expect(anyone().value, isFalse);
    // the restart writes the settings to a file: waited for, not given a fixed time
    int restarts() => client.logged.where((l) => l.startsWith('restart: started')).length;
    await tester.runAsync(() => tester.tap(find.byKey(const Key('calls-from-anyone'))));
    await eventually(tester, () => restarts() == 1, what: 'started again with the choice');
    expect(client.started!['calls_from_anyone'], isTrue);
    final kept = await tester.runAsync(() => SettingsStore(dir).load());
    expect(kept!['calls_from_anyone'], isTrue);
    expect(kept['relay'], saved['relay'], reason: 'the rest of the settings stay');
    client.push(state);
    await tester.pumpAndSettle();
    expect(anyone().value, isTrue);
    expect(client.stops, 1, reason: 'started again once');
    // the app's log says what was asked and each step of the restart, with the time it took
    expect(client.logged.first, 'setting: calls from anyone on');
    expect(client.logged.map((l) => l.replaceAll(RegExp(r' at \d+ ms$'), '')), containsAllInOrder(['restart: begun', 'restart: stopped', 'restart: settings saved', 'restart: started']));
    // and off again, the same way
    await tester.runAsync(() => tester.tap(find.byKey(const Key('calls-from-anyone'))));
    await eventually(tester, () => restarts() == 2, what: 'started again without it');
    expect(client.started!['calls_from_anyone'], isFalse);
    client.push(state);
    await tester.pumpAndSettle();
    expect(anyone().value, isFalse);
    expect(client.stops, 2);
  });

  testWidgets('in front again, the app dials at once what it lost in the background', (tester) async {
    await open(tester);
    client.commands.clear();
    // a phone's system takes the network from an app in the background: nothing is asked of the app then
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.hidden);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.paused);
    await tester.pump();
    expect(client.commands, isEmpty);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.hidden);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
    await tester.pump();
    expect(client.commands, [
      {'command': 'reconnect'},
    ]);
  });

  testWidgets('settings saved before there was a ring switch ring', (tester) async {
    saved.remove('ring');
    await open(tester);
    expect(tester.widget<SwitchListTile>(find.byKey(const Key('sound-ring'))).value, isTrue);
  });

  testWidgets('back to the default, and a refused choice is not kept', (tester) async {
    await open(tester);
    client.answer = (_) => {'response': 'error', 'message': 'no output device "spk-2"'};
    await tester.tap(find.byKey(const Key('audio-output')));
    await tester.pumpAndSettle();
    await tester.runAsync(() => tester.tap(find.widgetWithText(MenuItemButton, "The system's default").hitTestable().first));
    await eventually(tester, () => shows(find.textContaining('no output device')), what: 'the choice made and refused');
    await tester.pumpAndSettle();
    expect(client.commands, [
      {'command': 'choose_audio'},
    ]);
    expect(find.textContaining('no output device'), findsOneWidget);
    final kept = await tester.runAsync(() => SettingsStore(dir).load());
    expect(kept!['audio_output'], 'spk-2');
  });

  testWidgets('with the tone host there is nothing to choose', (tester) async {
    (state['audio'] as Map<String, dynamic>)['host'] = 'tone';
    await open(tester);
    expect(find.textContaining('test tone'), findsOneWidget);
    expect(find.byKey(const Key('audio-input')), findsNothing);
  });

  testWidgets('the connection is edited, saved, and the app starts again with it', (tester) async {
    await open(tester);
    expect(shown(tester, 'settings-relay'), 'wss://relay.example.com:8443/dsip');
    expect(shown(tester, 'settings-mailbox-did'), 'did:key:z6MkMailbox');
    expect(shown(tester, 'settings-stun'), 'stun:stun.example.com:3478');
    expect(find.text('/home/alice/.local/share/dsip/identity'), findsOneWidget);

    await tester.enterText(find.byKey(const Key('settings-relay')), 'wss://relay.other.example:8443/dsip');
    await tester.enterText(find.byKey(const Key('settings-stun')), '');
    await tester.tap(find.byKey(const Key('settings-save')));
    await tester.pumpAndSettle();
    expect(find.textContaining('Calls in progress end'), findsOneWidget, reason: 'the fixture has a call up');
    await tester.tap(find.text('Restart'));
    // the dialog closes, then the settings file is written (real IO) and the app started
    await eventually(tester, () => client.started?['relay'] == 'wss://relay.other.example:8443/dsip', what: 'started again at the other relay');

    final want = {...saved, 'relay': 'wss://relay.other.example:8443/dsip'}..remove('stun');
    expect(client.stops, 1);
    expect(client.started, want);
    expect(await tester.runAsync(() => SettingsStore(dir).load()), want, reason: 'kept for the next start');
    client.push(state);
    await tester.pumpAndSettle();
    expect(find.text('Sound'), findsOneWidget, reason: 'back on the settings screen');
  });

  testWidgets('a relay that is not wss, or a mailbox without its DID or a hints node, is not saved', (tester) async {
    await open(tester);
    await tester.enterText(find.byKey(const Key('settings-relay')), 'relay.example.com');
    await tester.enterText(find.byKey(const Key('settings-mailbox-did')), '');
    await tester.enterText(find.byKey(const Key('settings-hints')), '');
    await tester.tap(find.byKey(const Key('settings-save')));
    await tester.pumpAndSettle();
    expect(find.text('Enter a relay address starting with wss://.'), findsOneWidget);
    expect(find.text('A mailbox needs its DID too.'), findsOneWidget);
    expect(find.textContaining('Messages need a hints node too'), findsOneWidget);
    expect(find.byType(AlertDialog), findsNothing);
    expect(client.stops, 0);
  });

  testWidgets('cancelled, nothing restarts', (tester) async {
    await open(tester);
    await tester.tap(find.byKey(const Key('settings-save')));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Cancel'));
    await tester.pumpAndSettle();
    expect(client.stops, 0);
  });

  testWidgets('a backup asks for the passphrase twice, then shows the recovery code (A6b)', (tester) async {
    await open(tester);
    await tester.scrollUntilVisible(find.byKey(const Key('backup')), 300, scrollable: find.descendant(of: find.byType(SettingsScreen), matching: find.byType(Scrollable)).first);
    await tester.ensureVisible(find.byKey(const Key('backup')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('backup')));
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const Key('passphrase')), 'short');
    await tester.tap(find.text('Make the code'));
    await tester.pumpAndSettle();
    expect(find.text('Use at least 10 characters.'), findsOneWidget);

    await tester.enterText(find.byKey(const Key('passphrase')), 'a long passphrase');
    await tester.enterText(find.byKey(const Key('again')), 'a long passphrase!');
    await tester.tap(find.text('Make the code'));
    await tester.pumpAndSettle();
    expect(find.text('The two passphrases differ.'), findsOneWidget);
    expect(client.exported, isEmpty);

    await tester.enterText(find.byKey(const Key('again')), 'a long passphrase');
    await tester.runAsync(() => tester.tap(find.text('Make the code')));
    await eventually(tester, () => shows(find.text('Your recovery code')), what: 'the recovery code made');
    await tester.pumpAndSettle();
    expect(client.exported, [(saved['identity'] as String, 'a long passphrase')]);
    expect(client.exportedSettings, [saved], reason: 'the file keeps the servers too');
    expect(find.text('Your recovery code'), findsOneWidget);
    expect(find.text('DSIP1-AAAAA-BBBBB'), findsOneWidget);
    await tester.tap(find.text('Done'));
    await tester.pumpAndSettle();
    expect(find.text('Your recovery code'), findsNothing);
  });

  /// Make a backup with [passphrase] from the settings, up to the code shown.
  Future<void> backUp(WidgetTester tester) async {
    await tester.scrollUntilVisible(find.byKey(const Key('backup')), 300, scrollable: find.descendant(of: find.byType(SettingsScreen), matching: find.byType(Scrollable)).first);
    await tester.ensureVisible(find.byKey(const Key('backup')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('backup')));
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const Key('passphrase')), 'a long passphrase');
    await tester.enterText(find.byKey(const Key('again')), 'a long passphrase');
    await tester.runAsync(() => tester.tap(find.text('Make the code')));
    await eventually(tester, () => shows(find.text('Your recovery code')), what: 'the recovery code made');
    await tester.pumpAndSettle();
  }

  testWidgets('a backup of an identity on a domain says that it does not hold the domain', (tester) async {
    client.backup = const IdentityBackup(identity: 'did:web:ann.example', code: 'DSIP1-AAAAA-BBBBB', file: 'DSIP1-AAAAA-BBBBB\n');
    await open(tester);
    await backUp(tester);
    expect(find.textContaining('move it to did:web:ann.example again'), findsOneWidget);
  });

  testWidgets('a backup with names to keep offers its whole text to copy: the code alone does not hold them', (tester) async {
    const file = 'DSIP identity backup\n\nDSIP1-AAAAA-BBBBB\n\nDSIPC1-CCCCC-DDDDD\n';
    client.backup = const IdentityBackup(identity: 'did:key:z6MkAnn', code: 'DSIP1-AAAAA-BBBBB', file: file);
    String? copied;
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
      if (call.method == 'Clipboard.setData') copied = (call.arguments as Map)['text'] as String;
      return null;
    });
    addTearDown(() => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null));
    await open(tester);
    await backUp(tester);
    expect(find.textContaining('are not in the code'), findsOneWidget);
    await tester.tap(find.byKey(const Key('copy-file')));
    await tester.pumpAndSettle();
    expect(copied, file);
  });

  testWidgets('a backup is saved as a file: its whole text, the names with it, under the day\'s name', (tester) async {
    const file = 'DSIP identity backup\n\nDSIP1-AAAAA-BBBBB\n\nDSIPC1-CCCCC-DDDDD\n';
    client.backup = const IdentityBackup(identity: 'did:key:z6MkAnn', code: 'DSIP1-AAAAA-BBBBB', file: file);
    final saved = <(String, String)>[];
    saveBackupFile = (name, text) async {
      saved.add((name, text));
      return true;
    };
    addTearDown(() => saveBackupFile = (_, _) async => false);
    await open(tester);
    await backUp(tester);
    await tester.tap(find.byKey(const Key('save-file')));
    await tester.pumpAndSettle();
    expect(saved, [(backupFileName(DateTime.now()), file)]);
    expect(find.text('Saved.'), findsOneWidget);
  });

  testWidgets('a backup file not saved says why, and the code is still shown', (tester) async {
    saveBackupFile = (_, _) async => throw Exception('no room');
    addTearDown(() => saveBackupFile = (_, _) async => false);
    await open(tester);
    await backUp(tester);
    await tester.tap(find.byKey(const Key('save-file')));
    await tester.pumpAndSettle();
    expect(find.textContaining('The file was not saved'), findsOneWidget);
    expect(find.text('DSIP1-AAAAA-BBBBB'), findsOneWidget);
  });

  test('a backup file is named for its day, and only text of a backup\'s size is read from one', () {
    expect(backupFileName(DateTime(2026, 3, 7)), 'dsip-backup-2026-03-07.txt');
    expect(backupText(utf8.encode('DSIP1-AAAAA\n')), 'DSIP1-AAAAA\n');
    expect(() => backupText(List.filled(backupFileMax + 1, 0x41)), throwsFormatException);
    expect(() => backupText([0xff, 0xfe, 0x00]), throwsFormatException);
  });

  testWidgets('a backup with no names to keep offers the code only', (tester) async {
    await open(tester);
    await backUp(tester);
    expect(find.byKey(const Key('copy-file')), findsNothing);
    expect(find.textContaining('are not in the code'), findsNothing);
  });

  testWidgets('the identity moves to its own domain once the domain serves its document (A6d)', (tester) async {
    await open(tester);
    await tester.scrollUntilVisible(find.byKey(const Key('web')), 300, scrollable: find.descendant(of: find.byType(SettingsScreen), matching: find.byType(Scrollable)).first);
    await tester.ensureVisible(find.byKey(const Key('web')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('web')));
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const Key('web-did')), 'ann.example.com');
    await tester.tap(find.text('Make the document'));
    await tester.pumpAndSettle();
    expect(find.text('Enter a DID that starts with did:web:'), findsOneWidget);

    await tester.enterText(find.byKey(const Key('web-did')), 'did:web:ann.example.com');
    await tester.runAsync(() => tester.tap(find.text('Make the document')));
    await eventually(tester, () => shows(find.textContaining('Serve this at https://ann.example.com')), what: 'the document made');
    await tester.pumpAndSettle();
    expect(find.text('Serve this at https://ann.example.com/.well-known/did.json, then check.'), findsOneWidget);
    expect(find.text('Move to it'), findsNothing, reason: 'not before the check');

    // the domain does not serve it yet
    client.webDiffers = ['its #key-1 is not this identity\'s key'];
    await tester.runAsync(() => tester.tap(find.text('Check')));
    await eventually(tester, () => shows(find.textContaining('Not yet: its #key-1')), what: 'the check answered');
    await tester.pumpAndSettle();
    expect(find.textContaining('Not yet: its #key-1'), findsOneWidget);
    expect(find.text('Move to it'), findsNothing);

    // it does: moved with the app stopped, then started again
    client.webDiffers = const [];
    await tester.runAsync(() => tester.tap(find.text('Check')));
    await eventually(tester, () => shows(find.text('Your domain serves the document.')), what: 'the check answered');
    await tester.pumpAndSettle();
    expect(find.text('Your domain serves the document.'), findsOneWidget);
    await tester.tap(find.text('Move to it'));
    await tester.pumpAndSettle();
    expect(find.text('Move your identity?'), findsOneWidget);
    final stops = client.stops;
    await tester.runAsync(() => tester.tap(find.byKey(const Key('web-move-sure'))));
    await eventually(tester, () => client.logged.where((l) => l.startsWith('restart: started')).isNotEmpty, what: 'moved and started again');
    await tester.pump(); // a spinner turns until the restarted app's first update: no settling
    expect(client.moves, [('did:web:ann.example.com', true)], reason: 'moved while the app was stopped');
    expect(client.stops, stops + 1);
    expect(client.started, saved, reason: 'started again');
  });

  /// The join code given: the new device's check code is shown, nothing is made, and the person says they match.
  Future<void> matching(WidgetTester tester) async {
    await tester.runAsync(() => tester.tap(find.text('Continue')));
    await eventually(tester, () => shows(find.byKey(const Key('compare'))), what: 'the check code to compare');
    await tester.pumpAndSettle();
    expect(find.textContaining('QX7K-2DSA'), findsOneWidget);
    expect(client.welcomed, isEmpty, reason: 'nothing is made before the person confirms');
    await tester.runAsync(() => tester.tap(find.byKey(const Key('codes-match'))));
  }

  testWidgets('the other devices are listed, and one is removed once the user says why', (tester) async {
    await open(tester);
    final list = find.descendant(of: find.byType(SettingsScreen), matching: find.byType(Scrollable)).first;
    await tester.scrollUntilVisible(find.byKey(const Key('add-device')), 300, scrollable: list);
    await tester.pumpAndSettle();
    expect(find.text("Alice's phone"), findsOneWidget);
    expect(find.textContaining('Check code'), findsOneWidget);
    await tester.ensureVisible(find.byKey(const Key('remove-did:key:z6MkAlicePhone')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('remove-did:key:z6MkAlicePhone')));
    await tester.pumpAndSettle();
    expect(find.text("Remove Alice's phone?"), findsOneWidget);
    await tester.tap(find.text('Cancel'));
    await tester.pumpAndSettle();
    expect(client.commands.where((c) => c['command'] == 'remove_device'), isEmpty);
    await tester.tap(find.byKey(const Key('remove-did:key:z6MkAlicePhone')));
    await tester.pumpAndSettle();
    await tester.runAsync(() => tester.tap(find.byKey(const Key('remove-lost'))));
    await eventually(tester, () => client.commands.any((c) => c['command'] == 'remove_device'), what: 'the device removed');
    await tester.pumpAndSettle();
    expect(client.commands.last, {'command': 'remove_device', 'device': 'did:key:z6MkAlicePhone', 'reason': 'lost'});
  });

  testWidgets('a device that joined adds and removes none: it says where to', (tester) async {
    (state['me'] as Map<String, dynamic>).remove('holds_key');
    state.remove('devices');
    await open(tester);
    final list = find.descendant(of: find.byType(SettingsScreen), matching: find.byType(Scrollable)).first;
    await tester.scrollUntilVisible(find.textContaining("the device that has your identity's key"), 300, scrollable: list);
    expect(find.byKey(const Key('add-device')), findsNothing);
  });

  testWidgets('check codes that differ: nothing is made for the device', (tester) async {
    await open(tester);
    await tester.scrollUntilVisible(find.byKey(const Key('add-device')), 300, scrollable: find.descendant(of: find.byType(SettingsScreen), matching: find.byType(Scrollable)).first);
    await tester.ensureVisible(find.byKey(const Key('add-device')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('add-device')));
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const Key('join')), 'DSIPJ3-AAAAA-BBBBB/DSIPD2-CARD');
    await tester.runAsync(() => tester.tap(find.text('Continue')));
    await eventually(tester, () => shows(find.byKey(const Key('codes-differ'))), what: 'the check code to compare');
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('codes-differ')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('refused')), findsOneWidget);
    expect(client.welcomed, isEmpty);
    expect(client.sent, isEmpty);
  });

  testWidgets('a device is added: its join code in, the welcome code and check code out (A6)', (tester) async {
    await open(tester);
    await tester.scrollUntilVisible(find.byKey(const Key('add-device')), 300, scrollable: find.descendant(of: find.byType(SettingsScreen), matching: find.byType(Scrollable)).first);
    await tester.ensureVisible(find.byKey(const Key('add-device')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('add-device')));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Continue'));
    await tester.pumpAndSettle();
    expect(find.text('Scan the join code the new device shows, or paste what it copies.'), findsOneWidget);
    // pasted whole: the code, and the new device's keys after it
    await tester.enterText(find.byKey(const Key('join')), 'DSIPJ3-AAAAA-BBBBB/DSIPD2-CARD');
    await matching(tester);
    await eventually(tester, () => client.welcomed.isNotEmpty, what: 'the welcome code made');
    await tester.pumpAndSettle();
    expect(client.welcomed, ['DSIPJ3-AAAAA-BBBBB/DSIPD2-CARD']);
    expect(find.byKey(const Key('welcome-code')), findsOneWidget);
    expect(find.byKey(const Key('welcome-qr')), findsNothing, reason: 'a welcome code is too long for a QR code: it is copied');
  });

  testWidgets('on a phone, the join code is scanned from the new device\'s screen (A6)', (tester) async {
    scanAvailable = () => true;
    scanCode = (_, prefix) async => prefix == 'DSIPJ' ? 'DSIPJ3-SCANNED' : null;
    addTearDown(() {
      scanAvailable = () => false;
      scanCode = (_, _) async => null;
    });
    await open(tester);
    await tester.scrollUntilVisible(find.byKey(const Key('add-device')), 300, scrollable: find.descendant(of: find.byType(SettingsScreen), matching: find.byType(Scrollable)).first);
    await tester.ensureVisible(find.byKey(const Key('add-device')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('add-device')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('scan-DSIPJ')));
    await tester.pumpAndSettle();
    await matching(tester);
    await eventually(tester, () => client.welcomed.isNotEmpty, what: 'the welcome code made');
    await tester.pumpAndSettle();
    expect(client.welcomed, ['DSIPJ3-SCANNED/DSIPD2-CARD']);
  });

  testWidgets('a device with no camera shows a code for the new device to scan, and says when it was welcomed (A6)', (tester) async {
    client.inviteQr = 'DSIPH2-TOKEN/192.168.1.5:40124';
    await open(tester);
    await tester.scrollUntilVisible(find.byKey(const Key('add-device')), 300, scrollable: find.descendant(of: find.byType(SettingsScreen), matching: find.byType(Scrollable)).first);
    await tester.ensureVisible(find.byKey(const Key('add-device')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('add-device')));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 50));
    expect(find.byKey(const Key('invite-qr')), findsOneWidget);
    expect(find.byKey(const Key('join')), findsOneWidget, reason: 'the join code is still taken');
    expect(client.handoffStopped, isFalse);
    // the new device scanned it and asked: its check code, to compare
    client.toWelcome = 'QX7K-2DSA';
    await tester.pump(const Duration(milliseconds: 50));
    await tester.pump(const Duration(milliseconds: 50));
    expect(find.textContaining('QX7K-2DSA'), findsOneWidget, reason: 'its check code, to compare');
    expect(client.inviteAnswers, isEmpty);
    expect(client.handoffStopped, isFalse, reason: 'it waits for the answer');
    await tester.tap(find.byKey(const Key('codes-match')));
    await tester.pumpAndSettle();
    expect(client.inviteAnswers, [true]);
    expect(find.byKey(const Key('invited')), findsOneWidget);
    expect(find.byKey(const Key('invite-qr')), findsNothing, reason: 'the token is spent');
    expect(find.byKey(const Key('join')), findsNothing);
    expect(client.handoffStopped, isTrue, reason: 'one device, then no more listening');
  });

  /// Scan [join] from the add-device dialog, then make the welcome code.
  Future<void> scanAndWelcome(WidgetTester tester, String join) async {
    scanAvailable = () => true;
    scanCode = (_, prefix) async => join;
    addTearDown(() {
      scanAvailable = () => false;
      scanCode = (_, _) async => null;
    });
    await open(tester);
    await tester.scrollUntilVisible(find.byKey(const Key('add-device')), 300, scrollable: find.descendant(of: find.byType(SettingsScreen), matching: find.byType(Scrollable)).first);
    await tester.ensureVisible(find.byKey(const Key('add-device')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('add-device')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('scan-DSIPJ')));
    await tester.pumpAndSettle();
    await matching(tester);
    await eventually(tester, () => client.welcomed.isNotEmpty, what: 'the welcome code made');
    await tester.pumpAndSettle();
  }

  testWidgets('a join code scanned with where the new device listens: the welcome code is sent there (A6)', (tester) async {
    client.sendTo = '192.168.1.20:40123';
    await scanAndWelcome(tester, 'DSIPJ3-SCANNED/192.168.1.20:40123');
    expect(find.text('DSIPJ3-SCANNED'), findsNothing, reason: 'the field is gone once the welcome code is made');
    expect(client.looked, ['DSIPJ3-SCANNED/192.168.1.20:40123'], reason: 'with where the new device listens: its keys are asked for there');
    expect(client.sent, [('DSIPJ3-SCANNED/192.168.1.20:40123', 'DSIPW3-q1bKTClKzSvJLM6sUrJSSkzJyy9KTcxRqsoDAA')]);
    expect(find.byKey(const Key('welcome-sent')), findsOneWidget);
    expect(find.byKey(const Key('welcome-qr')), findsNothing, reason: 'nothing to scan: it was sent');
  });

  testWidgets('a welcome code that could not be sent is shown to copy instead (A6)', (tester) async {
    client.sendFails = Exception('no route');
    await scanAndWelcome(tester, 'DSIPJ3-SCANNED/192.168.1.20:40123');
    expect(find.byKey(const Key('welcome-not-sent')), findsOneWidget);
    expect(find.textContaining('no route'), findsOneWidget);
    expect(find.byKey(const Key('welcome-code')), findsOneWidget);
  });

  testWidgets('a join code that carries nowhere to send to: nothing is sent, the welcome code is shown (A6)', (tester) async {
    await scanAndWelcome(tester, 'DSIPJ3-SCANNED');
    expect(client.sent, isEmpty);
    expect(find.byKey(const Key('welcome-code')), findsOneWidget);
  });
}
