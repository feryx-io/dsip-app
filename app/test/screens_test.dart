import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:dsip_app/src/app.dart';
import 'package:dsip_app/src/client/client.dart';
import 'package:dsip_app/src/controller.dart';
import 'package:dsip_app/src/settings.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

import 'fake_client.dart';
import 'package:dsip_app/src/screens/scan.dart';
import 'package:dsip_app/src/screens/backup_file.dart';
import 'package:dsip_app/src/screens/first_run.dart' show plainHttpIsLocal;
import 'eventually.dart';

void main() {
  late Directory dir;
  late FakeClient client;
  late Controller controller;

  setUp(() {
    dir = Directory.systemTemp.createTempSync('dsip-app-test');
    client = FakeClient();
    controller = Controller(client, SettingsStore(dir));
  });
  tearDown(() => dir.deleteSync(recursive: true));

  Future<void> open(WidgetTester tester) async {
    await tester.binding.setSurfaceSize(const Size(1000, 900));
    await tester.pumpWidget(DsipApp(controller: controller));
    await tester.runAsync(controller.load);
    // not settled: until the app's first update a spinner turns
    await tester.pump();
  }

  /// The relay and mailbox typed in rather than found at a server.
  Future<void> byHand(WidgetTester tester) async {
    await tester.ensureVisible(find.byKey(const Key('by-hand')));
    await tester.tap(find.byKey(const Key('by-hand')));
    await tester.pumpAndSettle();
  }

  testWidgets('the first run finds its servers at feryx.io, or at the server the user names', (tester) async {
    client.servers['feryx.io'] = {
      'relay': 'wss://relay1.feryx.io/dsip',
      'mailbox': {'uri': 'wss://mailbox1.feryx.io/dsip', 'did': 'did:web:mailbox1.feryx.io'},
      'hints_nodes': ['https://hints.feryx.io'],
      'stun': ['stun:turn.feryx.io:3478'],
    };
    await open(tester);
    expect(find.byKey(const Key('relay')), findsNothing, reason: 'no addresses to type');
    expect(tester.widget<TextFormField>(find.byKey(const Key('server'))).controller!.text, 'feryx.io');
    await tester.enterText(find.byKey(const Key('name')), 'Alice');

    // a server listing none: said, and nothing started
    await tester.enterText(find.byKey(const Key('server')), 'example.org');
    await tester.runAsync(() => tester.tap(find.text('Start')));
    await eventually(tester, () => shows(find.textContaining('Could not get the servers from example.org')), what: 'the servers could not be had');
    await tester.pumpAndSettle();
    expect(find.textContaining('Could not get the servers from example.org'), findsOneWidget);
    expect(client.started, isNull);
    expect(client.identities, isEmpty);

    await tester.enterText(find.byKey(const Key('server')), ' feryx.io ');
    await tester.runAsync(() => tester.tap(find.text('Start')));
    await eventually(tester, () => client.started != null, what: 'started');
    await tester.pump();
    final identity = SettingsStore(dir).defaultIdentity;
    expect(client.discovered, ['example.org', 'feryx.io']);
    expect(client.identities, [(identity, 'Alice')]);
    expect(client.started, {
      'identity': identity,
      'relay': 'wss://relay1.feryx.io/dsip',
      'mailbox': {'uri': 'wss://mailbox1.feryx.io/dsip', 'did': 'did:web:mailbox1.feryx.io'},
      'hints_nodes': ['https://hints.feryx.io'],
      'stun': ['stun:turn.feryx.io:3478'],
      'server': 'feryx.io',
    });
  });

  testWidgets('the first run makes an identity, saves the settings and starts the app', (tester) async {
    await open(tester);
    expect(find.text('Welcome to DSIP'), findsOneWidget);
    await tester.tap(find.text('Start'));
    await tester.pumpAndSettle();
    expect(find.text('Enter your name.'), findsOneWidget);
    expect(client.started, isNull);

    await tester.enterText(find.byKey(const Key('name')), 'Alice');
    await byHand(tester);
    await tester.enterText(find.byKey(const Key('relay')), 'wss://relay.example.com:8443/dsip');
    await tester.enterText(find.byKey(const Key('mailbox')), 'wss://mailbox.example.com:9443/dsip');
    await tester.tap(find.text('Start'));
    await tester.pumpAndSettle();
    expect(find.text('A mailbox needs its DID too.'), findsOneWidget);
    expect(find.textContaining('Messages need a hints node too'), findsOneWidget, reason: 'nobody finds the mailbox');
    await tester.enterText(find.byKey(const Key('mailbox-did')), 'did:key:z6MkMailbox');
    await tester.enterText(find.byKey(const Key('hints')), 'hints.example.com');
    await tester.tap(find.text('Start'));
    await tester.pumpAndSettle();
    expect(find.textContaining('starting with https://.'), findsOneWidget);
    // plain http across the internet shows whom the device looks up: only for a node on this machine or network
    await tester.enterText(find.byKey(const Key('hints')), 'http://hints.example.com:8090');
    await tester.tap(find.text('Start'));
    await tester.pumpAndSettle();
    expect(find.textContaining('Use an https:// address'), findsOneWidget);
    expect(client.started, isNull);
    for (final local in ['http://localhost:8090', 'http://127.0.0.1:8090', 'http://192.168.1.20:8090', 'http://10.0.0.5', 'http://172.16.0.1:8090', 'http://[::1]:8090']) {
      expect(plainHttpIsLocal(local), isTrue, reason: local);
    }
    for (final far in ['http://203.0.113.7:8090', 'http://172.32.0.1', 'http://hints.example.com', 'http://localhost.example.com', 'http://1.2.3']) {
      expect(plainHttpIsLocal(far), isFalse, reason: far);
    }
    await tester.enterText(find.byKey(const Key('hints')), 'https://hints.example.com');
    await tester.runAsync(() => tester.tap(find.text('Start')));
    await eventually(tester, () => client.started != null, what: 'started');
    await tester.pump();

    final identity = SettingsStore(dir).defaultIdentity;
    expect(client.identities, [(identity, 'Alice')]);
    final settings = {
      'identity': identity,
      'relay': 'wss://relay.example.com:8443/dsip',
      'mailbox': {'uri': 'wss://mailbox.example.com:9443/dsip', 'did': 'did:key:z6MkMailbox'},
      'hints_nodes': ['https://hints.example.com'],
    };
    expect(client.started, settings);
    expect(await tester.runAsync(() => SettingsStore(dir).load()), settings, reason: 'kept for the next start');

    client.push(fixture()['state'] as Map<String, dynamic>);
    await tester.pumpAndSettle();
    expect(find.text('Calls'), findsOneWidget);
  });

  testWidgets('an existing identity folder makes no new identity', (tester) async {
    await open(tester);
    await tester.tap(find.text('Use an identity folder'));
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const Key('folder')), '/home/alice/.dsip/alice');
    await byHand(tester);
    await tester.enterText(find.byKey(const Key('relay')), 'wss://relay.example.com:8443/dsip');
    await tester.runAsync(() => tester.tap(find.text('Start')));
    await eventually(tester, () => client.started != null, what: 'started');
    expect(client.identities, isEmpty);
    expect(client.started?['identity'], '/home/alice/.dsip/alice');
  });

  testWidgets("an identity restored from its recovery code is this install's (A6b)", (tester) async {
    await open(tester);
    await tester.tap(find.text('Restore from a backup'));
    await tester.pumpAndSettle();
    await byHand(tester);
    await tester.enterText(find.byKey(const Key('relay')), 'wss://relay.example.com:8443/dsip');
    await tester.ensureVisible(find.text('Start'));
    await tester.tap(find.text('Start'));
    await tester.pumpAndSettle();
    expect(find.text('Enter the recovery code.'), findsOneWidget);
    expect(find.text('Enter the passphrase.'), findsOneWidget);

    await tester.enterText(find.byKey(const Key('code')), ' DSIP1-AAAAA-BBBBB ');
    await tester.enterText(find.byKey(const Key('passphrase')), 'a long passphrase');
    await tester.enterText(find.byKey(const Key('name')), 'Ann');
    await tester.runAsync(() => tester.tap(find.text('Start')));
    await eventually(tester, () => client.started != null, what: 'started');
    final identity = SettingsStore(dir).defaultIdentity;
    expect(client.restored, [(identity, 'DSIP1-AAAAA-BBBBB', 'a long passphrase', 'Ann')]);
    expect(client.identities, isEmpty, reason: 'restored, not made');
    expect(client.started?['identity'], identity);
  });

  testWidgets('an identity is restored from a backup file: its text, the names with it (A6b)', (tester) async {
    const file = 'DSIP identity backup\n\nDSIP1-AAAAA-BBBBB\n\nDSIPC1-CCCCC-DDDDD\n';
    openBackupFile = () async => file;
    addTearDown(() => openBackupFile = () async => null);
    await open(tester);
    await tester.tap(find.text('Restore from a backup'));
    await tester.pumpAndSettle();
    await tester.runAsync(() => tester.tap(find.byKey(const Key('open-file'))));
    await eventually(tester, () => shows(find.textContaining('DSIP1-AAAAA-BBBBB')), what: 'the file read into the field');
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const Key('passphrase')), 'a long passphrase');
    await tester.enterText(find.byKey(const Key('name')), 'Ann');
    await byHand(tester);
    await tester.enterText(find.byKey(const Key('relay')), 'wss://relay.example.com:8443/dsip');
    await tester.ensureVisible(find.text('Start'));
    await tester.runAsync(() => tester.tap(find.text('Start')));
    await eventually(tester, () => client.restored.isNotEmpty, what: 'restored');
    final identity = SettingsStore(dir).defaultIdentity;
    expect(client.restored, [(identity, file.trim(), 'a long passphrase', 'Ann')]);
  });

  testWidgets('a backup file that keeps its servers starts with them: none typed, none looked up', (tester) async {
    const file = 'DSIP identity backup\n\nDSIP1-AAAAA-BBBBB\n\nDSIPC1-CCCCC-DDDDD\n';
    final kept = {
      'relay': 'wss://relay.example.com:8443/dsip',
      'mailbox': {'uri': 'wss://mailbox.example.com:9443/dsip', 'did': 'did:key:z6MkMailbox'},
      'hints_nodes': ['http://hints.example.com:8090'],
    };
    client.backupServersKept = kept;
    openBackupFile = () async => file;
    addTearDown(() => openBackupFile = () async => null);
    await open(tester);
    await tester.tap(find.text('Restore from a backup'));
    await tester.pumpAndSettle();
    expect(find.textContaining('also brings back the servers'), findsOneWidget);
    await tester.runAsync(() => tester.tap(find.byKey(const Key('open-file'))));
    await eventually(tester, () => shows(find.textContaining('DSIP1-AAAAA-BBBBB')), what: 'the file read into the field');
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const Key('name')), 'Ann');

    // the wrong passphrase: said, and nothing restored
    await tester.enterText(find.byKey(const Key('passphrase')), 'not the passphrase');
    await tester.ensureVisible(find.text('Start'));
    await tester.runAsync(() => tester.tap(find.text('Start')));
    await eventually(tester, () => shows(find.textContaining('does not open')), what: 'the wrong passphrase said');
    await tester.pump();
    expect(find.textContaining('does not open'), findsOneWidget);
    expect(client.restored, isEmpty);

    await tester.enterText(find.byKey(const Key('passphrase')), 'a long passphrase');
    await tester.ensureVisible(find.text('Start'));
    await tester.pumpAndSettle();
    await tester.runAsync(() => tester.tap(find.text('Start')));
    await eventually(tester, () => client.started != null, what: 'started');
    final identity = SettingsStore(dir).defaultIdentity;
    expect(client.restored, [(identity, file.trim(), 'a long passphrase', 'Ann')]);
    expect(client.started, {...kept, 'identity': identity});
    expect(client.discovered, isEmpty, reason: 'the server field (feryx.io) is not asked');
  });

  testWidgets('a file that is not a backup says so, and nothing is restored', (tester) async {
    openBackupFile = () async => throw const FormatException('too large to be a backup');
    addTearDown(() => openBackupFile = () async => null);
    await open(tester);
    await tester.tap(find.text('Restore from a backup'));
    await tester.pumpAndSettle();
    await tester.runAsync(() => tester.tap(find.byKey(const Key('open-file'))));
    await eventually(tester, () => shows(find.textContaining('could not be read as a backup')), what: 'the file refused');
    await tester.pumpAndSettle();
    expect(find.textContaining('could not be read as a backup'), findsOneWidget);
    expect(client.restored, isEmpty);
  });

  testWidgets('another device joins by the codes, without making an identity (A6)', (tester) async {
    await open(tester);
    await tester.runAsync(() => tester.tap(find.text('Join another device')));
    await eventually(tester, () => shows(find.text('DSIPJ3-AAAAA-BBBBB')), what: 'the join code shown');
    await tester.pump();
    expect(find.text('DSIP1-AAAAA-BBBBB'), findsNothing);
    expect(find.text('DSIPJ3-AAAAA-BBBBB'), findsOneWidget);
    expect(find.text('Check code: QX7K-2DSA'), findsOneWidget);
    expect(find.byKey(const Key('join-qr')), findsOneWidget, reason: 'the join code as a QR code too');
    await byHand(tester);
    await tester.enterText(find.byKey(const Key('relay')), 'wss://relay.example.com:8443/dsip');
    await tester.ensureVisible(find.text('Start'));
    await tester.tap(find.text('Start'));
    await tester.pump();
    expect(find.text('Paste the welcome code from the other device.'), findsOneWidget);

    await tester.enterText(find.byKey(const Key('welcome')), ' DSIPW3-abc ');
    await tester.ensureVisible(find.text('Start'));
    await tester.runAsync(() => tester.tap(find.text('Start')));
    await eventually(tester, () => shows(find.textContaining('Received from Ann (did:dsip:ann)')), what: 'whose it is');
    await tester.pumpAndSettle();
    expect(client.finished, isEmpty, reason: 'a code that was pasted: whose it is is said first');
    await tester.ensureVisible(find.text('Start'));
    await tester.runAsync(() => tester.tap(find.text('Start')));
    await eventually(tester, () => client.started != null, what: 'started');
    final identity = SettingsStore(dir).defaultIdentity;
    expect(client.finished, [(identity, 'DSIPW3-abc')]);
    expect(client.identities, isEmpty, reason: 'joined, not made');
    expect(client.started?['identity'], identity);
  });

  testWidgets('the welcome code comes back over the local network: whose it is is said before Start (A6)', (tester) async {
    client.listenQr = 'DSIPJ3-AAAAA-BBBBB/192.168.1.20:40123';
    client.toReceive = const WelcomeReceived(welcome: 'DSIPW3-SENT', identity: 'did:dsip:ann', name: 'Ann');
    await open(tester);
    await tester.runAsync(() => tester.tap(find.text('Join another device')));
    await eventually(tester, () => shows(find.textContaining('Received from Ann (did:dsip:ann)')), what: 'the welcome code received');
    await tester.pump();
    expect(find.text('DSIPJ3-AAAAA-BBBBB'), findsOneWidget, reason: 'the code as text, without the addresses');
    expect(find.textContaining('Received from Ann (did:dsip:ann)'), findsOneWidget);
    expect(client.handoffStopped, isTrue, reason: 'one welcome code, then no more listening');
    expect(client.finished, isEmpty, reason: 'nothing joins until Start');
    await byHand(tester);
    await tester.enterText(find.byKey(const Key('relay')), 'wss://relay.example.com:8443/dsip');
    await tester.ensureVisible(find.text('Start'));
    await tester.runAsync(() => tester.tap(find.text('Start')));
    await eventually(tester, () => client.finished.isNotEmpty, what: 'joined');
    expect(client.finished, [(SettingsStore(dir).defaultIdentity, 'DSIPW3-SENT')]);
  });

  testWidgets('a phone joining scans the code a computer shows, and asks it for its welcome code (A6)', (tester) async {
    scanAvailable = () => true;
    scanCode = (_, prefix) async => prefix == 'DSIPH' ? 'DSIPH2-TOKEN/192.168.1.5:40124' : null;
    addTearDown(() {
      scanAvailable = () => false;
      scanCode = (_, _) async => null;
    });
    client.askGives = const WelcomeReceived(welcome: 'DSIPW3-ASKED', identity: 'did:dsip:ann', name: 'Ann');
    await open(tester);
    await tester.runAsync(() => tester.tap(find.text('Join another device')));
    await eventually(tester, () => shows(find.byKey(const Key('scan-DSIPH'))), what: 'the join screen');
    await tester.pump();
    await tester.ensureVisible(find.byKey(const Key('scan-DSIPH')));
    final confirmed = client.askWaits = Completer<void>();
    await tester.runAsync(() => tester.tap(find.byKey(const Key('scan-DSIPH'))));
    await eventually(tester, () => shows(find.byKey(const Key('confirm-there'))), what: 'the wait for the other device');
    confirmed.complete();
    await eventually(tester, () => shows(find.textContaining('Received from Ann (did:dsip:ann)')), what: 'the welcome code received');
    await tester.pump();
    expect(client.asked, [(SettingsStore(dir).defaultIdentity, 'DSIPH2-TOKEN/192.168.1.5:40124')]);
    expect(find.textContaining('Received from Ann (did:dsip:ann)'), findsOneWidget, reason: 'whose it is, before Start');
    expect(tester.widget<TextField>(find.descendant(of: find.byKey(const Key('welcome')), matching: find.byType(TextField))).controller!.text,
        'DSIPW3-ASKED');
    expect(client.finished, isEmpty, reason: 'nothing joins until Start');
    expect(find.byKey(const Key('scan-DSIPH')), findsNothing, reason: 'it has its welcome code');
  });

  testWidgets('the join code is copied with the device\'s keys, for a device on another network (A6)', (tester) async {
    final copied = <String>[];
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
      if (call.method == 'Clipboard.setData') copied.add((call.arguments as Map)['text'] as String);
      return null;
    });
    addTearDown(() => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null));
    await open(tester);
    await tester.runAsync(() => tester.tap(find.text('Join another device')));
    await eventually(tester, () => shows(find.byKey(const Key('join-copy'))), what: 'the join screen');
    await tester.pump();
    expect(find.byKey(const Key('scan-DSIPW')), findsNothing, reason: 'a welcome code is too long for a QR code: nothing to scan');
    await tester.ensureVisible(find.byKey(const Key('join-copy')));
    await tester.runAsync(() => tester.tap(find.byKey(const Key('join-copy'))));
    await eventually(tester, () => copied.isNotEmpty, what: 'copied');
    await tester.pump();
    expect(copied, ['DSIPJ3-AAAAA-BBBBB/DSIPD2-CARD']);
    expect(find.textContaining('Copied.'), findsOneWidget);
  });

  testWidgets('a call says when its media keys are post-quantum, and only then', (tester) async {
    await tester.runAsync(() => SettingsStore(dir).save({'identity': '/x', 'relay': 'wss://r/dsip'}));
    await open(tester);
    final state = fixture()['state'] as Map<String, dynamic>;
    client.push(state);
    await tester.pumpAndSettle();
    // the fixture's answered call has them; no other call says so
    expect(find.byKey(const Key('call-pq-2')), findsOneWidget);
    expect(find.text('Post-quantum media keys'), findsOneWidget);
    final call = (state['calls'] as List).cast<Map<String, dynamic>>().firstWhere((c) => c['id'] == 2);
    call.remove('pq_media');
    client.push(state);
    await tester.pumpAndSettle();
    expect(find.text('Post-quantum media keys'), findsNothing);
  });

  testWidgets("a mailbox named by its DSIP 1.0 DID is saved under the DID the app bound it by", (tester) async {
    final store = SettingsStore(dir);
    final saved = {'identity': '/x', 'relay': 'wss://r/dsip', 'mailbox': {'uri': 'wss://m/dsip', 'did': 'did:key:z6MkOldMailbox'}};
    await tester.runAsync(() => store.save(saved));
    await open(tester);
    final state = fixture()['state'] as Map<String, dynamic>;
    // bound by a did:key still (a 1.0 pair): nothing to change
    client.push(state);
    await tester.pumpAndSettle();
    expect((await tester.runAsync(store.load))!['mailbox'], saved['mailbox']);
    // the 2.0 mailbox at the same address: its DID is kept, its address as it was
    (state['messaging'] as Map<String, dynamic>)['mailbox'] = 'did:dsip:pdw2ule6imf7afquq7hs4b5bvt5dqpi7nphphbyifah6gbjdvbea';
    client.push(state);
    await tester.pumpAndSettle();
    // the settings are written to a file: waited for, not given a fixed time
    const now = 'did:dsip:pdw2ule6imf7afquq7hs4b5bvt5dqpi7nphphbyifah6gbjdvbea';
    await eventually(tester, () async => ((await store.load())!['mailbox'] as Map)['did'] == now, what: 'the mailbox saved under its DID of today');
    expect((await tester.runAsync(store.load))!['mailbox'], {'uri': 'wss://m/dsip', 'did': now});
  });

  testWidgets('a call says what encrypts it once its keys are in, and only then', (tester) async {
    await tester.runAsync(() => SettingsStore(dir).save({'identity': '/x', 'relay': 'wss://r/dsip'}));
    await open(tester);
    final state = fixture()['state'] as Map<String, dynamic>;
    client.push(state);
    await tester.pumpAndSettle();
    // the fixture's answered call says the cipher and the key exchange; a call still ringing has neither
    expect(find.byKey(const Key('call-encryption-2')), findsOneWidget);
    expect(find.text('Encrypted with AES-256-GCM. Keys agreed by DTLS 1.2 ECDHE-ECDSA-AES256-GCM-SHA384.'), findsOneWidget);
    final call = (state['calls'] as List).cast<Map<String, dynamic>>().firstWhere((c) => c['id'] == 2);
    // a profile this app has no short name for is said by its own
    (call['encryption'] as Map<String, dynamic>)['srtp_profile'] = 'SRTP_NEW_PROFILE';
    client.push(state);
    await tester.pumpAndSettle();
    expect(find.textContaining('Encrypted with SRTP_NEW_PROFILE.'), findsOneWidget);
    call.remove('encryption');
    client.push(state);
    await tester.pumpAndSettle();
    expect(find.textContaining('Encrypted with'), findsNothing);
  });

  testWidgets("a call's sound shows only when a stage stalls or fails", (tester) async {
    await tester.runAsync(() => SettingsStore(dir).save({'identity': '/x', 'relay': 'wss://r/dsip'}));
    await open(tester);
    final state = fixture()['state'] as Map<String, dynamic>;
    final call = (state['calls'] as List).cast<Map<String, dynamic>>().firstWhere((c) => c['id'] == 2);
    // every stage counting, no error: nothing to say
    call['sound'] = {'mic': 250, 'sent': 250, 'heard': 248, 'decoded': 248, 'played': 248, 'ringback': 100};
    client.push(state);
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('call-2')), findsOneWidget);
    expect(find.byKey(const Key('call-sound-2')), findsNothing);
    // the speaker stops taking frames: the counts, and where it stops
    call['sound'] = {...call['sound'] as Map<String, dynamic>, 'stalled': 'played'};
    client.push(state);
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('call-sound-2')), findsOneWidget);
    expect(find.text('Sound stops at: played'), findsOneWidget);
    // a picture received and not shown: the counts, where it stops, and the decoder's own account
    call['pictures'] = {'captured': 60, 'sent': 60, 'received': 60, 'shown': 0, 'stalled': 'shown', 'report': 'leg: 60 frames\nsink: 60 frames'};
    client.push(state);
    await tester.pumpAndSettle();
    expect(find.text('Video stops at: shown'), findsOneWidget);
    expect(find.byKey(const Key('call-pictures-report-2')), findsOneWidget);
    // a camera that would not start stays on the card, with no stage stalled
    call['pictures'] = {'captured': 60, 'sent': 60, 'received': 60, 'shown': 60, 'errors': 'camera: no encoder for the codec'};
    client.push(state);
    await tester.pumpAndSettle();
    expect(find.textContaining('Video stops at'), findsNothing);
    expect(find.byKey(const Key('call-pictures-2')), findsOneWidget);
    expect(find.text('camera: no encoder for the codec'), findsOneWidget);
  });

  testWidgets('a call is held and resumed, and one the other side holds says so', (tester) async {
    await tester.runAsync(() => SettingsStore(dir).save({'identity': '/x', 'relay': 'wss://r/dsip'}));
    await open(tester);
    Map<String, dynamic> state({bool held = false, bool byThem = false, bool second = false}) {
      final s = jsonDecode(jsonEncode(fixture()['state'])) as Map<String, dynamic>;
      final two = (s['calls'] as List).cast<Map<String, dynamic>>().firstWhere((c) => c['id'] == 2);
      s['calls'] = [
        {...two, 'held': held, 'held_by_them': byThem},
        if (second) {...two, 'id': 4},
      ];
      return s;
    }

    Finder on(int call, String text) => find.descendant(of: find.byKey(Key('call-$call')), matching: find.text(text));
    client.push(state());
    await tester.pumpAndSettle();
    client.commands.clear();
    await tester.ensureVisible(on(2, 'Hold'));
    await tester.pumpAndSettle();
    await tester.tap(on(2, 'Hold'));
    client.push(state(held: true));
    await tester.pumpAndSettle();
    expect(on(2, 'On hold'), findsOneWidget);
    for (final gone in ['Mute', 'Unmute', 'Turn camera on', 'Turn camera off']) {
      expect(on(2, gone), findsNothing, reason: gone);
    }
    expect(find.byKey(const Key('video-2')), findsNothing, reason: 'its picture');
    expect(on(2, 'Hang up'), findsOneWidget);
    await tester.tap(on(2, 'Resume'));
    // the keyboard's way to the same
    for (final key in [LogicalKeyboardKey.controlLeft, LogicalKeyboardKey.shiftLeft]) {
      await tester.sendKeyDownEvent(key);
    }
    await tester.sendKeyEvent(LogicalKeyboardKey.keyH);
    for (final key in [LogicalKeyboardKey.shiftLeft, LogicalKeyboardKey.controlLeft]) {
      await tester.sendKeyUpEvent(key);
    }
    client.push(state(held: true, second: true));
    await tester.pumpAndSettle();
    await tester.ensureVisible(on(2, 'Switch to this call'));
    await tester.pumpAndSettle();
    await tester.tap(on(2, 'Switch to this call'));
    expect(client.commands, [
      {'command': 'hold', 'call': 2},
      {'command': 'resume', 'call': 2},
      {'command': 'resume', 'call': 2},
      {'command': 'resume', 'call': 2},
    ]);
    client.push(state(byThem: true));
    await tester.pumpAndSettle();
    expect(on(2, 'They put you on hold'), findsOneWidget);
    expect(on(2, 'Hold'), findsOneWidget, reason: 'each side holds for itself');
    client.push(state(held: true, byThem: true));
    await tester.pumpAndSettle();
    expect(on(2, 'On hold, by both of you'), findsOneWidget);
  });

  testWidgets('with settings saved, the app starts at once and shows its calls', (tester) async {
    await tester.runAsync(() => SettingsStore(dir).save({'identity': '/x', 'relay': 'wss://r/dsip'}));
    await open(tester);
    expect(client.started, {'identity': '/x', 'relay': 'wss://r/dsip'});
    client.push(fixture()['state'] as Map<String, dynamic>);
    await tester.pumpAndSettle();

    // the call ringing here is answered or declined; the answered one hangs up or mutes
    final ringing = find.byKey(const Key('call-3'));
    expect(find.descendant(of: ringing, matching: find.text('Incoming video call')), findsOneWidget);
    await tester.tap(find.descendant(of: ringing, matching: find.text('Hold & answer')));
    final answered = find.byKey(const Key('call-2'));
    expect(find.descendant(of: answered, matching: find.text('In call')), findsOneWidget);
    // its sound counted stage by stage, and where it stopped
    expect(
      find.descendant(of: answered, matching: find.text('Sound: mic 250 · sent 250 · heard 248 · decoded 248 · played 0 · ringback 100')),
      findsOneWidget,
    );
    expect(find.descendant(of: answered, matching: find.text('speaker: stream disconnected')), findsOneWidget);
    expect(find.descendant(of: answered, matching: find.text('Sound stops at: played')), findsOneWidget);
    await tester.tap(find.descendant(of: answered, matching: find.text('Unmute')));
    await tester.tap(find.descendant(of: answered, matching: find.text('Hang up')));
    // why it ended in words, the code in the tooltip (§15); the history is below the calls, which fill the window
    // a line a call: who and when; pressed, it opens to how it went and how long it lasted
    const before = Key('history-01M6BTTMQ9QMKY9SYTY8415VZ0');
    await tester.scrollUntilVisible(find.byKey(before), 100, scrollable: find.byType(Scrollable).first);
    expect(find.textContaining('Ended · '), findsNothing);
    await tester.ensureVisible(find.byKey(before));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(before));
    await tester.pumpAndSettle();
    await tester.ensureVisible(find.byKey(const Key('history-details-01M6BTTMQ9QMKY9SYTY8415VZ0')));
    await tester.pumpAndSettle();
    expect(find.textContaining('Lasted 2:05 · Ended'), findsOneWidget);
    expect(find.byTooltip('Reason code: user.hangup'), findsOneWidget);

    // and back up to where a call is placed
    await tester.drag(find.byType(Scrollable).first, const Offset(0, 5000));
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const Key('call-to')), 'did:key:z6MkCarol');
    await tester.tap(find.text('Call'));
    await tester.pump();
    expect(client.commands, [
      {'command': 'hold_and_answer', 'call': 3},
      {'command': 'unmute', 'call': 2},
      {'command': 'hangup', 'call': 2},
      {'command': 'call', 'to': 'did:key:z6MkCarol'},
    ]);
  });

  testWidgets('a command that fails says why', (tester) async {
    await tester.runAsync(() => SettingsStore(dir).save({'identity': '/x', 'relay': 'wss://r/dsip'}));
    client.answer = (_) => {'response': 'error', 'message': 'no such identity'};
    await open(tester);
    client.push(fixture()['state'] as Map<String, dynamic>);
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const Key('call-to')), 'did:key:nobody');
    await tester.tap(find.text('Call'));
    await tester.pumpAndSettle();
    expect(find.text('no such identity'), findsOneWidget);
  });

  testWidgets('Me shows the identity to give others', (tester) async {
    await tester.runAsync(() => SettingsStore(dir).save({'identity': '/x', 'relay': 'wss://r/dsip'}));
    await open(tester);
    client.push(fixture()['state'] as Map<String, dynamic>);
    await tester.pumpAndSettle();
    await tester.tap(find.text('Me'));
    await tester.pumpAndSettle();
    expect(find.text('did:key:z6MkAlice'), findsOneWidget);
    expect(find.text('did:key:z6MkMailbox · Connected'), findsOneWidget);
  });

  testWidgets('a device that had joined a 1.0 identity, moved aside with nothing made, is set up again', (tester) async {
    // what dsip-app's start leaves of such an install: the folder moved aside, none in its place
    final identity = '${dir.path}/identity';
    await tester.runAsync(() async {
      await Directory('$identity.dsip-1.0').create();
      await File('$identity.dsip-1.0/identity.json').writeAsString('{}');
      await SettingsStore(dir).save({'identity': identity, 'relay': 'wss://r/dsip'});
    });
    client.startFails = 'identity.json: No such file or directory';
    await open(tester);
    expect(find.text('DSIP did not start'), findsNothing);
    expect(find.text('Welcome to DSIP'), findsOneWidget);
    expect(find.byKey(const Key('set-up-again')), findsOneWidget);
    expect(controller.configured, false);

    // an identity that is simply missing, with no 1.0 install beside it, still says why it did not start
    await tester.runAsync(() => Directory('$identity.dsip-1.0').delete(recursive: true));
    controller.setUpAgain = false;
    await tester.runAsync(controller.load);
    await tester.pump();
    expect(find.text('DSIP did not start'), findsOneWidget);
    expect(find.byKey(const Key('set-up-again')), findsNothing);
  });

  testWidgets('a start that failed is tried again without being asked, its reason shown meanwhile', (tester) async {
    final every = Controller.startRetryEvery;
    Controller.startRetryEvery = const Duration(milliseconds: 50);
    addTearDown(() => Controller.startRetryEvery = every);
    await tester.runAsync(() => SettingsStore(dir).save({'identity': '/x', 'relay': 'wss://r/dsip'}));
    // no network for a moment, as when a phone's app starts again while its connection changes
    client.startFails = 'connecting to wss://r/dsip: failed to lookup address information';
    await open(tester);
    expect(find.text('DSIP did not start'), findsOneWidget);
    // still failing: tried again, the reason still there, no spinner in between
    final tried = client.starts;
    await eventually(tester, () => client.starts > tried, what: 'tried again');
    expect(find.text('DSIP did not start'), findsOneWidget);
    expect(find.byType(CircularProgressIndicator), findsNothing);
    // the network is back: it starts by itself
    client.startFails = null;
    await eventually(tester, () => client.started != null, what: 'started by itself');
    expect(client.started, {'identity': '/x', 'relay': 'wss://r/dsip'});
    client.push(fixture()['state'] as Map<String, dynamic>);
    await tester.pumpAndSettle();
    expect(find.text('DSIP did not start'), findsNothing);
  });

  testWidgets('settings the app cannot start from say why, not a spinner, and it starts again when asked', (tester) async {
    await tester.runAsync(() => SettingsStore(dir).save({'identity': '/x', 'relay': 'wss://r/dsip'}));
    client.startFails = 'no key for the identity in this device\'s store';
    await open(tester);
    expect(find.byType(CircularProgressIndicator), findsNothing);
    expect(find.text('DSIP did not start'), findsOneWidget);
    expect(find.text("no key for the identity in this device's store"), findsOneWidget);

    client.startFails = null;
    await tester.tap(find.byKey(const Key('start-retry')));
    await tester.runAsync(() async {});
    await tester.pump();
    expect(client.started, {'identity': '/x', 'relay': 'wss://r/dsip'});
    expect(find.text('DSIP did not start'), findsNothing);
    client.push(fixture()['state'] as Map<String, dynamic>);
    await tester.pumpAndSettle();
    expect(find.text('Calls'), findsWidgets);
  });
}
