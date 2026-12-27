// Attachments (found on real devices: no way to send a file): a file picked and sent, one received shown as a card to
// open or save once it is here, and the card filled in when its file arrives.

import 'dart:io';

import 'package:dsip_app/l10n/app_localizations.dart';
import 'package:dsip_app/src/app.dart';
import 'package:dsip_app/src/client/models.dart';
import 'package:dsip_app/src/controller.dart';
import 'package:dsip_app/src/screens/attachments.dart';
import 'package:dsip_app/src/settings.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

import 'fake_client.dart';

const group = 'MDFNNkVLUlRWRzNDNTVERk1RNDAxRzNNQTk';
const fileId = '01M6EKRTVG3C55DFMQ401G3MC4';

void main() {
  late Directory dir;
  late FakeClient client;
  late Controller controller;
  late Map<String, dynamic> thread;
  final m = messagesFixture();
  final opened = <String>[];
  final saved = <(String, String)>[];

  setUp(() {
    dir = Directory.systemTemp.createTempSync('dsip-app-test');
    thread = Map<String, dynamic>.from(m['thread'] as Map<String, dynamic>);
    client = FakeClient();
    client.answer = (cmd) => switch (cmd['command']) {
      'thread' => thread,
      'send_file' => m['conversation'] as Map<String, dynamic>,
      _ => {'response': 'ok'},
    };
    controller = Controller(client, SettingsStore(dir));
    opened.clear();
    saved.clear();
    openAttachment = (path, type) async {
      opened.add(path);
      return true;
    };
    saveAttachment = (name, path) async {
      saved.add((name, path));
      return true;
    };
  });
  tearDown(() => dir.deleteSync(recursive: true));

  Future<void> open(WidgetTester tester) async {
    await tester.binding.setSurfaceSize(const Size(1200, 900));
    await tester.runAsync(() => SettingsStore(dir).save({'identity': '/x', 'relay': 'wss://r/dsip'}));
    await tester.pumpWidget(DsipApp(controller: controller));
    await tester.runAsync(controller.load);
    client.push(fixture()['state'] as Map<String, dynamic>);
    await tester.pumpAndSettle();
    await tester.tap(find.text('Messages'));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('conversation-$group')));
    await tester.pumpAndSettle();
  }

  test('sizes for people', () {
    expect([sizeText(512), sizeText(48213), sizeText(3 * 1024 * 1024 + 200000)], ['512 B', '47 KB', '3.2 MB']);
  });

  test('only pictures, sound, video, PDF and text are opened from the app; a long name keeps its ending', () {
    for (final p in ['/m/a.pdf', '/m/b.JPG', r'C:\m\c.txt', '/m/d.tar.mp4']) {
      expect(opensDirectly(p), isTrue, reason: p);
    }
    for (final p in ['/m/a.exe', '/m/b.pdf.lnk', '/m/Invoice.pdf${' ' * 80}.exe', '/m/c.desktop', '/m/noending', '/m/.pdf', '/m/d.pdf ']) {
      expect(opensDirectly(p), p == '/m/d.pdf ', reason: p);
    }
    final long = shownName('Invoice 2026.pdf${' ' * 80}.exe');
    expect(long, 'Invoice 2026.pdf .exe');
    final name = shownName('${'a' * 60}.pdf.lnk');
    expect(name.length, 40);
    expect(name.endsWith('.pdf.lnk'), isTrue);
  });

  testWidgets('a file received is a card with its name and size, opened or saved', (tester) async {
    await open(tester);
    final card = find.byKey(const Key('message-$fileId'));
    expect(find.descendant(of: card, matching: find.text('plan.pdf')), findsOneWidget);
    expect(find.descendant(of: card, matching: find.text('47 KB')), findsOneWidget);
    await tester.tap(find.byKey(const Key('open-$fileId')));
    await tester.tap(find.byKey(const Key('save-$fileId')));
    await tester.pumpAndSettle();
    const path = '/home/alice/.local/share/dsip/media/$fileId-plan.pdf';
    expect(opened, [path]);
    expect(saved, [('plan.pdf', path)]);
    expect(find.text('Saved.'), findsOneWidget);
  });

  testWidgets('a contact shared is a card: introduce yourself from it, the identity filled in', (tester) async {
    const id = '01M6EKRTVG3C55DFMQ401G3MC6';
    // the fixture shares Carol, who is a contact already: no way to ask again
    await open(tester);
    final card = find.byKey(const Key('shared-contact-$id'));
    expect(find.descendant(of: card, matching: find.text('Carol Jones')), findsOneWidget);
    expect(find.byKey(const Key('shared-contact-known-$id')), findsOneWidget);
    expect(find.byKey(const Key('shared-contact-introduce-$id')), findsNothing);
  });

  testWidgets('a shared contact not known yet is asked from its card, without handling its identity', (tester) async {
    const id = '01M6EKRTVG3C55DFMQ401G3MC6';
    final messages = [for (final x in thread['messages'] as List) Map<String, dynamic>.from(x as Map)];
    messages.firstWhere((x) => x['id'] == id)
      ..['contact'] = 'did:key:z6MkZed'
      ..['name'] = 'Zed';
    thread['messages'] = messages;
    await open(tester);
    expect(find.descendant(of: find.byKey(const Key('shared-contact-$id')), matching: find.text('Zed')), findsOneWidget);
    await tester.ensureVisible(find.byKey(const Key('shared-contact-introduce-$id')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('shared-contact-introduce-$id')));
    await tester.pumpAndSettle();
    // filled in: who, why (who shared it), and what to call them
    await tester.tap(find.descendant(of: find.byType(AlertDialog), matching: find.byType(FilledButton)));
    await tester.pumpAndSettle();
    final sent = client.commands.last;
    expect((sent['command'], sent['to'], sent['name']), ('introduce', 'did:key:z6MkZed', 'Zed'));
    expect(sent['purpose'], endsWith('shared your contact with me'));
  });

  testWidgets('a file not here yet says so, and is filled in when it arrives', (tester) async {
    final messages = [for (final x in thread['messages'] as List) Map<String, dynamic>.from(x as Map)];
    messages.firstWhere((x) => x['id'] == fileId).remove('path');
    thread = {...thread, 'messages': messages};
    await open(tester);
    expect(find.text('Downloading…'), findsOneWidget);
    expect(find.byKey(const Key('open-$fileId')), findsNothing);
    client.push(fixture()['state'] as Map<String, dynamic>, m['message_file'] as Map<String, dynamic>);
    await tester.pumpAndSettle();
    expect(find.text('Downloading…'), findsNothing);
    expect(find.byKey(const Key('open-$fileId')), findsOneWidget);
  });

  testWidgets('a message of ours says how far it has got: delivered, then read', (tester) async {
    await open(tester);
    const mine = '01M6EKRTVG3C55DFMQ401G3MC1';
    Icon status() => tester.widget<Icon>(find.byKey(const Key('status-$mine')));
    expect((status().icon, status().semanticLabel), (Icons.done_all, 'Delivered'));
    expect(find.byKey(const Key('status-$fileId')), findsNothing, reason: 'one that came in says nothing of it');
    client.push(fixture()['state'] as Map<String, dynamic>, m['message_status'] as Map<String, dynamic>);
    await tester.pumpAndSettle();
    expect(status().semanticLabel, 'Read');
  });

  testWidgets('a file picked is sent to the conversation open', (tester) async {
    pickToSend = () async => ('/tmp/photo.jpg', 'photo.jpg');
    await open(tester);
    await tester.tap(find.byKey(const Key('attach')));
    await tester.pumpAndSettle();
    expect(client.commands.last, {'command': 'send_file', 'to': group, 'path': '/tmp/photo.jpg', 'name': 'photo.jpg'});

    pickToSend = () async => null;
    final before = client.commands.length;
    await tester.tap(find.byKey(const Key('attach')));
    await tester.pumpAndSettle();
    expect(client.commands.length, before, reason: 'nothing picked, nothing sent');
  });

  testWidgets('an attachment that waits says where it is and how large, and is fetched only when asked', (tester) async {
    await open(tester);
    const id = '01M6EKRTVG3C55DFMQ401G3MC7';
    expect(find.text('70.0 MB at files.example.net'), findsOneWidget);
    expect(client.commands.where((c) => c['command'] == 'fetch_file'), isEmpty);
    await tester.ensureVisible(find.byKey(const Key('fetch-$id')));
    await tester.tap(find.byKey(const Key('fetch-$id')));
    await tester.pump();
    expect(client.commands.last, {'command': 'fetch_file', 'conversation': group, 'id': id});
    expect(find.byKey(const Key('fetch-$id')), findsNothing, reason: 'on its way');
    // it could not be had: it waits again
    client.push(fixture()['state'] as Map<String, dynamic>, m['file_waits'] as Map<String, dynamic>);
    await tester.pump();
    await tester.pump();
    expect(find.byKey(const Key('fetch-$id')), findsOneWidget);
  });

  testWidgets('a picture is shown only when the core says it may be', (tester) async {
    final file = File('${dir.path}/p.png')..writeAsBytesSync([0]);
    MessageView picture(bool showable) => MessageView(
      conversation: group, id: 'P', from: 'did:key:z6MkBob', mine: false, kind: 'image', sentAt: 1, name: 'p.png', path: file.path, showable: showable,
    );
    for (final showable in [false, true]) {
      await tester.pumpWidget(MaterialApp(
        localizationsDelegates: Strings.localizationsDelegates,
        home: Scaffold(body: AttachmentView(key: ValueKey(showable), message: picture(showable), color: Colors.black)),
      ));
      expect(find.byType(Image), showable ? findsOneWidget : findsNothing);
      expect(find.text('p.png'), findsWidgets);
      tester.takeException();
    }
  });
}
