// Blocking someone: from a contact, a request and a conversation; the list in Settings, to unblock from and to delete
// what was kept; and in a group, a blocked person's message hidden until asked for, with no alert.

import 'dart:io';

import 'package:dsip_app/src/alerts.dart';
import 'package:dsip_app/src/app.dart';
import 'package:dsip_app/src/controller.dart';
import 'package:dsip_app/src/settings.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

import 'fake_client.dart';

const group = 'MDFNNkVLUlRWRzNDNTVERk1RNDAxRzNNQTk';
const bob = 'did:key:z6MkBob';
const carol = 'did:key:z6MkCarol';
const mallory = 'did:key:z6MkMallory';

class Told implements Alerter {
  final shown = <Alert>[];
  @override
  Future<void> show(int id, Alert alert) async => shown.add(alert);
  @override
  dynamic noSuchMethod(Invocation i) => Future<void>.value();
}

void main() {
  late Directory dir;
  late FakeClient client;
  late Controller controller;
  late Told told;
  late Map<String, dynamic> state;

  setUp(() {
    dir = Directory.systemTemp.createTempSync('dsip-app-test');
    client = FakeClient();
    client.answer = (cmd) => switch (cmd['command']) {
      'thread' => messagesFixture()['thread'] as Map<String, dynamic>,
      _ => {'response': 'ok'},
    };
    told = Told();
    controller = Controller(client, SettingsStore(dir), alerter: told);
    state = fixture()['state'] as Map<String, dynamic>;
  });
  tearDown(() => dir.deleteSync(recursive: true));

  Future<void> open(WidgetTester tester, String tab, {Size size = const Size(1200, 900)}) async {
    tester.view.physicalSize = size;
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.runAsync(() => SettingsStore(dir).save({'identity': '/x', 'relay': 'wss://r/dsip'}));
    await tester.pumpWidget(DsipApp(controller: controller));
    await tester.runAsync(controller.load);
    client.push(state);
    await tester.pumpAndSettle();
    await tester.tap(find.text(tab).last);
    await tester.pumpAndSettle();
  }

  Iterable<Map<String, dynamic>> asked(String command) => client.commands.where((c) => c['command'] == command);

  testWidgets('a contact is blocked once confirmed, and is no contact on the screen then', (tester) async {
    await open(tester, 'Contacts');
    await tester.tap(find.byKey(const Key('contact-menu-$carol')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('contact-block-$carol')));
    await tester.pumpAndSettle();
    expect(find.text('Block Carol Jones?'), findsOneWidget);
    await tester.tap(find.text('Cancel'));
    await tester.pumpAndSettle();
    expect(asked('block'), isEmpty);

    await tester.tap(find.byKey(const Key('contact-menu-$carol')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('contact-block-$carol')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('confirm')));
    await tester.pumpAndSettle();
    expect(asked('block').single['identity'], carol);
    final presence = state['presence'] as Map<String, dynamic>;
    client.push({
      ...state,
      'presence': {...presence, 'again': [carol]},
      'blocked': [
        {'identity': carol, 'since': 1794100000},
      ],
    });
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('contact-$carol')), findsNothing);
    // undone from the notice itself
    await tester.tap(find.widgetWithText(SnackBarAction, 'Unblock'));
    await tester.pumpAndSettle();
    expect(find.text('Unblock Carol Jones?'), findsOneWidget);
    await tester.tap(find.byKey(const Key('unblock-share')));
    await tester.pumpAndSettle();
    expect(asked('unblock').single['identity'], carol);
    expect(asked('share_again').single['identity'], carol);
  });

  testWidgets('a request is blocked with the name it gave', (tester) async {
    await open(tester, 'Messages');
    await tester.tap(find.widgetWithText(TextButton, 'Block'));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('confirm')));
    await tester.pumpAndSettle();
    expect(asked('block').single, containsPair('name', 'Carol'));
    expect(asked('block').single, containsPair('identity', carol));
  });

  testWidgets('a conversation is blocked from its own screen, which closes', (tester) async {
    await open(tester, 'Messages');
    await tester.tap(find.byKey(const Key('conversation-$group')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('block-thread')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('confirm')));
    await tester.pumpAndSettle();
    expect(asked('block').single['identity'], bob);
    expect(find.byKey(const Key('thread-title')), findsNothing);
  });

  Map<String, dynamic> chat({String? called, bool closed = false}) {
    final messaging = state['messaging'] as Map<String, dynamic>;
    final x = (messaging['conversations'] as List).single as Map<String, dynamic>;
    return {
      ...state,
      'messaging': {
        ...messaging,
        'conversations': [
          {...x, 'group': ?called, if (closed) 'closed': true, if (closed) 'members': ['did:key:z6MkAlice']},
        ],
      },
    };
  }

  testWidgets('a chat whose other person left offers to introduce oneself, and can be written in once they allow it', (tester) async {
    await open(tester, 'Messages');
    await tester.tap(find.byKey(const Key('conversation-$group')));
    await tester.pumpAndSettle();
    client.push(chat(closed: true));
    await tester.pumpAndSettle();
    expect(find.text('They left this chat. Introduce yourself to write to them again.'), findsOneWidget);
    expect(find.byKey(const Key('compose')), findsNothing);
    await tester.tap(find.byKey(const Key('thread-introduce')));
    await tester.pumpAndSettle();
    expect(find.widgetWithText(TextField, bob), findsOneWidget);
    await tester.tap(find.text('Cancel'));
    await tester.pumpAndSettle();
    client.push(chat());
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('compose')), findsOneWidget);
  });

  testWidgets('the chat open stays open when it goes on in another conversation', (tester) async {
    await open(tester, 'Messages');
    await tester.tap(find.byKey(const Key('conversation-$group')));
    await tester.pumpAndSettle();
    client.push(chat(called: 'another'));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('thread-title')), findsOneWidget);
    expect(asked('thread').last['conversation'], 'another');
    await tester.enterText(find.byKey(const Key('compose')), 'hello');
    await tester.testTextInput.receiveAction(TextInputAction.done);
    await tester.pumpAndSettle();
    expect(asked('message').single['to'], 'another');
  });

  testWidgets('Contacts lists the blocked too, while there are any', (tester) async {
    await open(tester, 'Contacts', size: const Size(400, 800));
    await tester.tap(find.byKey(const Key('contacts-blocked')));
    await tester.pumpAndSettle();
    expect(find.text('Mallory'), findsOneWidget);
    await tester.tap(find.byKey(const Key('unblock-$mallory')));
    await tester.pumpAndSettle();
    expect(asked('unblock').single['identity'], mallory);
    client.push({...state, 'blocked': <Object>[]});
    await tester.pumpAndSettle();
    expect(find.text('You have not blocked anyone on this device.'), findsOneWidget);
    await tester.tap(find.text('Close'));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('contacts-blocked')), findsNothing);
  });

  testWidgets('what the block withdrew is given back with unblocking, when asked for', (tester) async {
    final presence = state['presence'] as Map<String, dynamic>;
    state = {
      ...state,
      'presence': {...presence, 'again': [mallory]},
    };
    await open(tester, 'Contacts', size: const Size(400, 800));
    await tester.tap(find.byKey(const Key('contacts-blocked')));
    await tester.pumpAndSettle();
    Future<void> answer(Finder button) async {
      await tester.tap(find.byKey(const Key('unblock-$mallory')));
      await tester.pumpAndSettle();
      expect(find.text('Unblock Mallory?'), findsOneWidget);
      await tester.tap(button);
      await tester.pumpAndSettle();
    }

    await answer(find.text('Cancel'));
    expect(asked('unblock'), isEmpty);
    await answer(find.byKey(const Key('unblock-only')));
    expect(asked('unblock').single['identity'], mallory);
    expect(asked('share_again'), isEmpty);
    await answer(find.byKey(const Key('unblock-share')));
    expect(asked('share_again').single['identity'], mallory);
    expect(client.commands.map((c) => c['command']).where(const {'unblock', 'share_again'}.contains), ['unblock', 'unblock', 'share_again']);
    expect(find.text('Mallory can call you and follow your presence again.'), findsOneWidget);
  });

  testWidgets('Settings lists the blocked, to unblock or delete what was kept', (tester) async {
    await open(tester, 'Me', size: const Size(1200, 4000));
    await tester.tap(find.text('Settings'));
    await tester.pumpAndSettle();
    expect(find.text('Mallory'), findsOneWidget);
    await tester.tap(find.byKey(const Key('blocked-delete-$mallory')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('confirm')));
    await tester.pumpAndSettle();
    expect(asked('delete_conversation').single['conversation'], '01M6EKRTVG3C55DFMQ401G3MC1');
    await tester.tap(find.byKey(const Key('unblock-$mallory')));
    await tester.pumpAndSettle();
    expect(asked('unblock').single['identity'], mallory);
  });

  testWidgets('in a group their message is hidden until asked for, and alerts nobody', (tester) async {
    final messaging = state['messaging'] as Map<String, dynamic>;
    final conversation = (messaging['conversations'] as List).single as Map<String, dynamic>;
    state = {
      ...state,
      'messaging': {
        ...messaging,
        'conversations': [
          {...conversation, 'kind': 'group', 'members': [...conversation['members'] as List, mallory]}..remove('peer'),
        ],
      },
    };
    await open(tester, 'Messages');
    await tester.tap(find.byKey(const Key('conversation-$group')));
    await tester.pumpAndSettle();
    controller.foreground = false;
    Map<String, dynamic> message(String id, String from, String text) => {
      'change': 'message',
      'message': {'conversation': group, 'id': id, 'from': from, 'mine': false, 'kind': 'text', 'text': text, 'sent_at': 1790000100},
    };
    client.push(state, message('m-1', mallory, 'look at me'));
    client.push(state, message('m-2', bob, 'lunch?'));
    await tester.pumpAndSettle();
    expect(told.shown.map((a) => a.body), ['lunch?']);
    expect(find.text('look at me'), findsNothing);
    expect(find.text('Message from someone you blocked'), findsOneWidget);
    await tester.tap(find.text('Show'));
    await tester.pumpAndSettle();
    expect(find.text('look at me'), findsOneWidget);
  });
}
