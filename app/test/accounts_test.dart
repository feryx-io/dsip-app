// Several accounts in one app (0.13.0): the settings file that holds them, whose first is what an older app reads; the
// lists of all of them together, each row saying which one it is of, and the filter; every command to the account it is
// for; alerts; adding, naming, muting and removing. With one account, nothing of it shows.

import 'dart:convert';
import 'dart:io';
import 'dart:math';

import 'package:dsip_app/src/accounts.dart';
import 'package:dsip_app/src/app.dart';
import 'package:dsip_app/src/controller.dart';
import 'package:dsip_app/src/screens/accounts.dart';
import 'package:dsip_app/src/settings.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

import 'alerts_test.dart' show FakeAlerter;
import 'eventually.dart';
import 'fake_client.dart';
import 'fake_mobile.dart';
import 'two_accounts.dart';

void main() {
  group('the settings file', () {
    const old = <String, dynamic>{'identity': '/a/identity', 'relay': 'wss://r', 'ring': false, 'push_gateway': 'did:web:p', 'stun': ['stun:s'], 'read_receipts': true};

    test('one from before accounts is one account, and stays as it was when its settings change', () {
      final all = accountsIn(old);
      expect((all.length, all.single.id, all.single.label), (1, firstAccount, ''));
      expect(all.single.settings, old);
      expect(withSettings(old, firstAccount, {...old, 'relay': 'wss://other'}), {...old, 'relay': 'wss://other'});
    });

    test('an account added is beside the first, whose settings stay where an older app reads them', () {
      final file = withAccount(old, 'b2', 'Work', {'identity': '/a/identity-b2', 'relay': 'wss://w', 'ring': true});
      expect({for (final k in old.keys) k: file[k]}, old);
      expect(file['accounts'], [
        // the ring is the install's, not the account's
        {'id': 'b2', 'label': 'Work', 'colour': 1, 'identity': '/a/identity-b2', 'relay': 'wss://w'},
      ]);
      expect(jsonDecode(jsonEncode(file)), file);
      final muted = withLabel(file, 'b2', muted: true);
      expect((accountsIn(muted)[1].muted, accountsIn(muted)[1].label, accountsIn(muted)[0].muted), (true, 'Work', false));
      expect(accountsIn(withSettings(file, 'b2', {'identity': '/a/identity-b2', 'relay': 'wss://new'}))[1].label, 'Work');
    });

    test('the first removed, the next one is what an older app starts as, with the sound of the install', () {
      final two = withAccount(old, 'b2', 'Work', {'identity': '/a/identity-b2', 'relay': 'wss://w'});
      final three = withAccount(two, 'c3', 'Club', {'identity': '/a/identity-c3', 'relay': 'wss://c'});
      final file = withoutAccount(three, firstAccount);
      expect(file, {
        'identity': '/a/identity-b2',
        'relay': 'wss://w',
        'ring': false,
        'push_gateway': 'did:web:p',
        'stun': ['stun:s'],
        'account': {'id': 'b2', 'label': 'Work', 'colour': 1},
        'accounts': [
          {'id': 'c3', 'label': 'Club', 'colour': 2, 'identity': '/a/identity-c3', 'relay': 'wss://c'},
        ],
      });
      // what it told others of its reading was the first's own choice
      expect(file.containsKey('read_receipts'), isFalse);
      expect(withoutAccount(three, 'c3'), {...two, 'account': {'id': firstAccount, 'label': '', 'colour': 0}});
      expect(withoutAccount(old, firstAccount), old, reason: 'the last account stays');
    });

    test('ids are not alike', () {
      final ids = {for (var i = 0; i < 100; i++) newAccountId(Random(i))};
      expect(ids.length, 100);
      expect(ids.every((id) => !id.contains('/') && id.length == 8), isTrue);
    });
  });

  late Directory dir;
  late FakeClient client;
  late FakeAlerter alerter;
  late Controller controller;

  setUp(() {
    dir = Directory.systemTemp.createTempSync('dsip-app-accounts');
    client = FakeClient();
    alerter = FakeAlerter();
    controller = Controller(client, SettingsStore(dir), alerter: alerter);
  });
  tearDown(() {
    controller.dispose();
    dir.deleteSync(recursive: true);
  });

  /// The app with [n] accounts, each with a state; [failed]: the last one did not start.
  Future<void> open(WidgetTester tester, int n, {Size size = const Size(1100, 900), bool failed = false, FakeMobile? mobile}) async {
    tester.view.physicalSize = size;
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    controller = Controller(client, SettingsStore(dir), alerter: alerter, mobile: mobile);
    await tester.runAsync(() => SettingsStore(dir).save(fileOf(n, dir.path)));
    await tester.pumpWidget(DsipApp(controller: controller));
    await tester.runAsync(controller.load);
    for (var i = 0; i < n; i++) {
      final last = i == n - 1;
      failed && last ? client.pushFailed(ids[i], 'the relay is away') : client.pushOf(ids[i], stateOf(i));
    }
    await tester.pumpAndSettle();
  }

  Future<void> tab(WidgetTester tester, String name) async {
    await tester.tap(find.text(name).last);
    await tester.pumpAndSettle();
  }

  /// The list of the screen that shows: what scrolls up and down, not the filter or a field.
  Finder list() => find
      .byWidgetPredicate((w) => w is Scrollable && w.axisDirection == AxisDirection.down)
      .hitTestable(at: Alignment.topCenter)
      .first;

  Future<void> reach(WidgetTester tester, Finder what) async {
    // a list builds only the rows near what shows
    if (what.evaluate().isEmpty) await tester.scrollUntilVisible(what, 150, scrollable: list());
    await tester.ensureVisible(what);
    await tester.pumpAndSettle();
  }

  Future<void> press(WidgetTester tester, String key) async {
    await reach(tester, find.byKey(Key(key)));
    await tester.ensureVisible(find.byKey(Key(key)));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(Key(key)));
    await tester.pumpAndSettle();
  }

  Finder shows(String text) => find.textContaining(text);

  testWidgets('with one account nothing says there could be more, but the way to add one', (tester) async {
    await open(tester, 1);
    client.commands.clear();
    for (final t in ['Calls', 'Messages', 'Contacts', 'Presence', 'Me']) {
      await tab(tester, t);
      for (final bar in ['filter-bar', 'chosen-bar', 'from', 'thread-account']) {
        expect(find.byKey(Key(bar)), findsNothing, reason: '$bar on $t');
      }
    }
    await controller.run({'command': 'accept_request', 'id': 'R'}, account: firstAccount);
    expect(client.commands.last, {'command': 'accept_request', 'id': 'R'}, reason: 'a command names no account');
    await tab(tester, 'Settings');
    await tester.scrollUntilVisible(find.byKey(const Key('account-add')), 300, scrollable: find.byType(Scrollable).first);
    expect(find.byKey(const Key('account-first')), findsNothing);
  });

  for (final (name, size) in [('wide', const Size(1100, 900)), ('narrow', const Size(390, 844))]) {
    for (final n in [2, 5]) {
      testWidgets('$n accounts are listed together, each row with its own, $name', (tester) async {
        await open(tester, n, size: size);
        // the last account's row, under the others': its key is named with it
        final id = ids[n - 1];
        for (final (t, key) in [
          ('Calls', 'history-$id/01M6BTTMQ9QMKY9SYTY8415VZ0'),
          ('Messages', 'conversation-$id/$talk'),
          ('Contacts', 'contact-$id/did:key:z6MkCarol'),
        ]) {
          await tab(tester, t);
          await reach(tester, find.byKey(Key(key)));
          expect(find.descendant(of: find.byKey(Key(key)), matching: find.text(names[n - 1])), findsOneWidget, reason: t);
        }
        for (final t in ['Presence', 'Me']) {
          await tab(tester, t);
          expect(find.byKey(const Key('chosen-bar')), findsOneWidget);
        }
        // a call up is no time to add one
        for (var i = 0; i < n; i++) {
          client.pushOf(ids[i], stateOf(i)..['calls'] = <dynamic>[]);
        }
        await press(tester, 'open-settings');
        for (var i = 0; i < n; i++) {
          await reach(tester, find.byKey(Key('account-${ids[i]}')));
        }
        await reach(tester, find.byKey(const Key('account-add')));
        final add = tester.widget<OutlinedButton>(find.byKey(const Key('account-add')));
        expect(add.onPressed == null, n == maxAccounts, reason: 'no more than $maxAccounts');
      });
    }
  }

  testWidgets('the filter lists one account, and is remembered', (tester) async {
    await open(tester, 2);
    await tab(tester, 'Contacts');
    expect(find.text('Carol Jones'), findsNWidgets(2), reason: 'known to two accounts: two contacts');
    await press(tester, 'filter-b2');
    expect(find.byKey(const Key('contact-b2/did:key:z6MkCarol')), findsOneWidget);
    expect(find.byKey(const Key('contact-did:key:z6MkCarol')), findsNothing);
    await eventually(tester, () => File('${dir.path}/accounts.json').existsSync(), what: 'the filter kept');

    final again = Controller(FakeClient(), SettingsStore(dir));
    await tester.runAsync(again.load);
    expect(again.from, isNull, reason: 'it does not run yet');
    (again.client as FakeClient).pushOf('b2', stateOf(1));
    await eventually(tester, () => again.running.isNotEmpty, what: 'its state');
    expect((again.filter, again.from, again.chosen), ('b2', 'b2', 'b2'));
    again.dispose();
    // an account that is gone filters nothing
    await tester.runAsync(() => SettingsStore(dir).save(fileOf(1, dir.path)));
    final one = Controller(FakeClient(), SettingsStore(dir));
    await tester.runAsync(one.load);
    expect((one.filter, one.from, one.chosen), (null, firstAccount, firstAccount));
    one.dispose();
  });

  testWidgets('a new call goes from the account picked, and from none before one is', (tester) async {
    await open(tester, 2);
    client.answer = (_) => {'response': 'call', 'call': 9};
    await tester.enterText(find.byKey(const Key('call-to')), 'did:dsip:new');
    await tester.pumpAndSettle();
    expect(tester.widget<FilledButton>(find.byKey(const Key('call-button'))).onPressed, isNull);
    expect(find.text('Choose an account'), findsOneWidget);
    await tester.testTextInput.receiveAction(TextInputAction.done);
    expect(client.commands.where((c) => c['command'] == 'call'), isEmpty);

    await press(tester, 'from');
    await press(tester, 'from-b2');
    expect(find.text('Call as Work'), findsOneWidget);
    await press(tester, 'call-button');
    expect(client.commands.last, {'command': 'call', 'to': 'did:dsip:new', 'account': 'b2'});
  });

  testWidgets('what is done to a call goes to the account it is of', (tester) async {
    await open(tester, 2);
    await tab(tester, 'Messages');
    // the second account's: it is said which identity is called
    expect(find.descendant(of: find.byKey(const Key('incoming-call')), matching: shows('For Work')), findsOneWidget);
    await press(tester, 'incoming-decline');
    expect(client.commands.last, {'command': 'decline', 'call': 13, 'account': 'b2'});
    // a call back is from the account that has it in its history
    await tab(tester, 'Calls');
    await press(tester, 'history-b2/01M6BTTMQ9QMKY9SYTY8415VZ0');
    client.answer = (_) => {'response': 'call', 'call': 9};
    await press(tester, 'call-back-b2/01M6BTTMQ9QMKY9SYTY8415VZ0');
    expect(client.commands.last, {'command': 'call', 'to': 'did:key:z6MkBob', 'account': 'b2'});
  });

  testWidgets('answering holds a call of another account, or ends it, and says so', (tester) async {
    await open(tester, 2);
    // Personal is on call 2; 13 rings at Work
    expect(controller.onAnother(controller.live.firstWhere((c) => c.id == 13)), isTrue);
    expect(controller.live.map((c) => c.id), [13, 3, 2], reason: 'the latest first, whichever account');
    expect(find.byKey(const Key('waiting-13')), findsNothing, reason: 'nothing ends');
    client.commands.clear();
    await press(tester, 'end-and-answer-13');
    await tester.tap(find.descendant(of: find.byKey(const Key('call-13')), matching: find.text('Hold & answer')));
    await tester.pumpAndSettle();
    expect(client.commands, [
      {'command': 'answer', 'call': 13, 'account': 'b2'},
      {'command': 'hold_and_answer', 'call': 13, 'account': 'b2'},
    ]);
    // one placed and not answered yet cannot be held: it would end, and that is said
    final calling = stateOf(0);
    (calling['calls'] as List).cast<Map<String, dynamic>>().firstWhere((c) => c['id'] == 2)['state'] = {'state': 'calling'};
    client.pushOf(ids[0], calling);
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('waiting-13')), findsOneWidget);
    expect(find.descendant(of: find.byKey(const Key('call-13')), matching: find.text('End call & answer')), findsOneWidget);
    expect(find.descendant(of: find.byKey(const Key('call-13')), matching: find.text('For Work')), findsOneWidget);
  });

  testWidgets('one conversation of two accounts is two, each read and written as its own', (tester) async {
    await open(tester, 2);
    client.answer = (cmd) => switch (cmd['command']) {
      'thread' => messagesFixture()['thread'] as Map<String, dynamic>,
      'message' => {'response': 'conversation', 'conversation': cmd['to']},
      _ => {'response': 'ok'},
    };
    await tab(tester, 'Messages');
    await press(tester, 'conversation-b2/$talk');
    expect(client.commands.firstWhere((c) => c['command'] == 'thread'), {'command': 'thread', 'conversation': talk, 'account': 'b2'});
    expect(controller.threads.keys, ['b2/$talk']);
    expect(controller.threads['b2/$talk']!.first.conversation, 'b2/$talk');
    expect(find.descendant(of: find.byKey(const Key('thread-account')), matching: find.text('Work')), findsOneWidget);
    expect(find.text('Message as Work'), findsOneWidget);
    await tester.enterText(find.byKey(const Key('compose')), 'hello');
    await tester.tap(find.byTooltip('Send'));
    await tester.pumpAndSettle();
    expect(client.commands.last, {'command': 'message', 'to': talk, 'text': 'hello', 'account': 'b2'});

    // a message in the first account's conversation of that name is not in this one
    final n = controller.threads['b2/$talk']!.length;
    final change = messagesFixture()['message'] as Map<String, dynamic>;
    (change['message'] as Map<String, dynamic>)['id'] = 'NEW';
    client.pushOf(firstAccount, stateOf(0), change);
    await tester.pumpAndSettle();
    expect(controller.threads['b2/$talk'], hasLength(n));
    client.pushOf('b2', stateOf(1), change);
    await tester.pumpAndSettle();
    expect(controller.threads['b2/$talk'], hasLength(n + 1));

    await press(tester, 'conversation-$talk');
    expect(client.commands.where((c) => c['command'] == 'thread').last, {'command': 'thread', 'conversation': talk, 'account': 'first'});
    expect(find.text('Message as Personal'), findsOneWidget);
  });

  testWidgets('the conversation written in last is first, whichever account it is of', (tester) async {
    await open(tester, 2);
    Map<String, dynamic> state(int i, int? lastAt) {
      final s = stateOf(i);
      final c = ((s['messaging'] as Map)['conversations'] as List).first as Map<String, dynamic>;
      c['last_at'] = lastAt;
      // the conversations alone, so that both are on the screen
      (s['messaging'] as Map<String, dynamic>)
        ..['requests'] = <dynamic>[]
        ..['introduced'] = <dynamic>[];
      return s;
    }

    double top(String key) => tester.getTopLeft(find.byKey(Key(key), skipOffstage: false)).dy;
    await tab(tester, 'Messages');
    client.pushOf(firstAccount, state(0, 1790000000));
    client.pushOf('b2', state(1, 1790000001));
    await tester.pumpAndSettle();
    expect(top('conversation-b2/$talk'), lessThan(top('conversation-$talk')));
    client.pushOf(firstAccount, state(0, 1790000002));
    await tester.pumpAndSettle();
    expect(top('conversation-$talk'), lessThan(top('conversation-b2/$talk')));
    // with no message yet: after those with one
    client.pushOf(firstAccount, state(0, null));
    await tester.pumpAndSettle();
    expect(top('conversation-b2/$talk'), lessThan(top('conversation-$talk')));
  });

  testWidgets('a request is answered as the account asked, and a new message is from the one picked', (tester) async {
    await open(tester, 2);
    await tab(tester, 'Messages');
    final request = find.byKey(const Key('request-b2/01M6EKRTVG3C55DFMQ401G3MB0'));
    await reach(tester, request);
    await tester.tap(find.descendant(of: request, matching: find.byTooltip('Decline')));
    await tester.pumpAndSettle();
    expect(client.commands.last, {'command': 'decline_request', 'id': '01M6EKRTVG3C55DFMQ401G3MB0', 'account': 'b2'});

    await tester.scrollUntilVisible(find.text('New message'), -150, scrollable: list());
    await tester.pumpAndSettle();
    await tester.tap(find.text('New message'));
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const Key('field-0')), 'did:dsip:x');
    await tester.enterText(find.byKey(const Key('field-1')), 'hi');
    await tester.pumpAndSettle();
    final send = find.descendant(of: find.byType(AlertDialog), matching: find.widgetWithText(FilledButton, 'Send'));
    expect(tester.widget<FilledButton>(send).onPressed, isNull, reason: 'no account is taken for the user');
    await press(tester, 'from');
    await press(tester, 'from-first');
    await tester.tap(send);
    await tester.pumpAndSettle();
    expect(client.commands.last, {'command': 'message', 'to': 'did:dsip:x', 'text': 'hi', 'account': 'first'});
  });

  testWidgets('an alert says which account it is for, and opens its conversation; a muted one has none', (tester) async {
    final mobile = FakeMobile(client: client)..ownMessages = true;
    await open(tester, 2, mobile: mobile);
    controller.foreground = false;
    final change = messagesFixture()['message'] as Map<String, dynamic>;
    final from = (change['message'] as Map<String, dynamic>)['from'] as String;
    client.pushOf('b2', stateOf(1)..['names'] = <String, dynamic>{from: 'Bob'}, change);
    await tester.pumpAndSettle();
    expect(mobile.messagesTold.single.$1, 'b2/$talk', reason: 'as the bridge names it: Reply goes to that account');
    expect(mobile.messagesTold.single.$3, 'Bob · Work');

    controller.setFilter('first');
    controller.openAlert('conversation:b2/$talk');
    await tester.pumpAndSettle();
    expect(controller.filter, isNull, reason: 'what is opened is listed');
    expect(controller.visibleConversation, 'b2/$talk');
    // the bridge may name the first account's with it too
    controller.openAlert('conversation:first/$talk');
    await tester.pumpAndSettle();
    expect(controller.visibleConversation, talk);

    await tester.runAsync(() => controller.labelAccount('b2', muted: true));
    expect(client.labelled, [('b2', 'Work', true)]);
    client.pushOf('b2', stateOf(1), change);
    await tester.pumpAndSettle();
    expect(mobile.messagesTold, hasLength(1));
    expect(alerter.shown, isEmpty);
    client.pushOf('first', stateOf(0), change);
    await tester.pumpAndSettle();
    expect(mobile.messagesTold, hasLength(2), reason: 'the other account is not muted');
  });

  testWidgets('an account that did not start says why, is tried again, and stops no other', (tester) async {
    final every = Controller.accountRetryEvery;
    addTearDown(() => Controller.accountRetryEvery = every);
    Controller.accountRetryEvery = const Duration(milliseconds: 200);
    await open(tester, 2, failed: true);
    expect(controller.running.map((a) => a.account), ['first']);
    expect(shows('Work did not start: the relay is away'), findsOneWidget);
    expect(find.byKey(const Key('call-to')), findsOneWidget);
    client.retries = 0;
    await press(tester, 'account-retry-b2');
    expect(client.retries, greaterThan(0));
    final asked = client.retries;
    await eventually(tester, () => client.retries > asked + 1, what: 'tried again by itself, and again');

    // its screens say so, and do not show another's; its settings can be put right
    await tab(tester, 'Me');
    await press(tester, 'chosen-b2');
    expect(find.byKey(const Key('account-down-b2')), findsOneWidget);
    expect(find.text('Alice'), findsNothing);

    client.pushOf('b2', stateOf(1));
    await tester.pumpAndSettle();
    expect(controller.failed, isEmpty);
    expect(find.byKey(const Key('account-down-b2')), findsNothing);
    expect(find.text('Alice at work'), findsWidgets);
    final done = client.retries;
    await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 500)));
    expect(client.retries, done, reason: 'nothing left to try');
  });

  testWidgets("one account's settings change that account; the sound is every one's", (tester) async {
    await open(tester, 2);
    // no call: the app starts again for these
    for (var i = 0; i < 2; i++) {
      client.pushOf(ids[i], stateOf(i)..['calls'] = <dynamic>[]);
    }
    await tester.pumpAndSettle();
    controller.setChosen('b2');
    await tester.runAsync(() => controller.setReadReceipts(true));
    final kept = (await tester.runAsync(() => SettingsStore(dir).load()))!;
    expect((kept['read_receipts'], accountsIn(kept)[1].settings['read_receipts']), (null, true));
    expect(accountsIn(kept)[1].label, 'Work');
    for (var i = 0; i < 2; i++) {
      client.pushOf(ids[i], stateOf(i));
    }
    await tester.pumpAndSettle();
    client.commands.clear();
    await tester.runAsync(() => controller.setRing(false));
    expect(client.commands, [
      {'command': 'ring', 'on': false, 'account': 'first'},
      {'command': 'ring', 'on': false, 'account': 'b2'},
    ]);
    expect(controller.settings!['ring'], isFalse);
  });

  /// The app with [n] accounts and no call, in the settings.
  Future<void> settings(WidgetTester tester, int n) async {
    await open(tester, n);
    for (var i = 0; i < n; i++) {
      client.pushOf(ids[i], stateOf(i)..['calls'] = <dynamic>[]);
    }
    await tester.pumpAndSettle();
    controller.showTab(Tabs.settings);
    await tester.pumpAndSettle();
    await tester.scrollUntilVisible(find.byKey(const Key('account-add')), 200, scrollable: find.byType(Scrollable).first);
    await tester.pumpAndSettle();
  }

  testWidgets('a second account is made in a folder of its own, and the app starts again with both', (tester) async {
    await settings(tester, 1);
    client.servers['feryx.io'] = {'relay': 'wss://relay.feryx.io/dsip', 'audio_input': 'x'};
    await press(tester, 'account-add');
    await tester.tap(find.widgetWithText(FilledButton, 'Add an account'));
    await tester.pumpAndSettle();
    expect(find.text('Enter a name for the account.'), findsOneWidget);
    await tester.enterText(find.byKey(const Key('new-account-label')), 'Work');
    await tester.enterText(find.byKey(const Key('name')), 'Alice Ames');
    await tester.ensureVisible(find.widgetWithText(FilledButton, 'Add an account'));
    await tester.runAsync(() => tester.tap(find.widgetWithText(FilledButton, 'Add an account')));
    await eventually(tester, () => client.starts == 2, what: 'the app started again');

    final all = controller.accounts;
    expect(all.map((a) => a.label), ['Alice', 'Work'], reason: 'the first is called by its name from now');
    expect(all[1].identity, '${dir.path}/identity-${all[1].id}');
    expect(all[1].settings.containsKey('audio_input'), isFalse);
    expect(client.identities, [(all[1].identity, 'Alice Ames')]);
    expect(client.started, controller.settings);
    expect(all[0].identity, fileOf(1, dir.path)['identity']);
    client.pushOf('first', stateOf(0));
    client.pushOf(all[1].id, stateOf(1));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('new-account-label')), findsNothing, reason: 'back at the settings');
    expect(controller.from, isNull, reason: 'the user picks which one calls');
  });

  testWidgets('no account on a folder another has', (tester) async {
    await settings(tester, 2);
    await expectLater(
      controller.addAccount(id: 'x', label: 'X', settings: {'identity': '${dir.path}/./identity', 'relay': 'wss://r'}),
      throwsA(isA<StateError>()),
    );
    expect(controller.accounts, hasLength(2));
  });

  testWidgets('an account is named and coloured with nothing started again', (tester) async {
    await settings(tester, 2);
    await press(tester, 'account-menu-b2');
    await tester.tap(find.text('Name and colour'));
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const Key('account-label')), 'Office');
    await tester.tap(find.byKey(const Key('account-colour-3')));
    await tester.pumpAndSettle();
    await tester.runAsync(() => tester.tap(find.byKey(const Key('account-save'))));
    await eventually(tester, () => client.labelled.isNotEmpty, what: 'the bridge told');
    expect(client.labelled, [('b2', 'Office', false)]);
    final a = controller.accountOf('b2')!;
    expect((a.label, a.colour, client.starts), ('Office', 3, 1));
  });

  testWidgets('an account is removed once asked, its folder kept unless the user says so', (tester) async {
    await settings(tester, 2);
    await press(tester, 'account-menu-first');
    await press(tester, 'account-remove-first');
    expect(find.text('Remove Personal?'), findsOneWidget);
    // the backup is that account's
    await press(tester, 'account-backup');
    expect(find.text('Back up your identity'), findsOneWidget);
    await tester.tap(find.descendant(of: find.byType(AlertDialog).last, matching: find.text('Cancel')));
    await tester.pumpAndSettle();
    await tester.runAsync(() => tester.tap(find.byKey(const Key('account-remove-sure'))));
    await eventually(tester, () => client.starts == 2, what: 'the app started again');
    expect(client.deleted, isEmpty);
    // the other is first now, where an app from before accounts looks
    expect(client.started!['identity'], '${dir.path}/identity-b2');
    expect(client.started!.containsKey('accounts'), isFalse);
    expect((controller.several, controller.accounts.single.id), (false, 'b2'));
    // its conversations are named by their group alone from now on
    client.pushOf('b2', stateOf(1));
    await tester.pumpAndSettle();
    expect(controller.conversation(talk), isNotNull);
  });

  testWidgets('an account is deleted from the device only when that is ticked, after it has stopped', (tester) async {
    await settings(tester, 2);
    await press(tester, 'account-menu-b2');
    await press(tester, 'account-remove-b2');
    await press(tester, 'account-delete');
    await tester.runAsync(() => tester.tap(find.byKey(const Key('account-remove-sure'))));
    await eventually(tester, () => client.deleted.isNotEmpty, what: 'the folder deleted');
    expect(client.deleted, ['${dir.path}/identity-b2']);
    expect(client.stops, 1);
    expect(controller.accounts.map((a) => a.id), ['first']);
  });

  testWidgets('a folder the user made is never offered to be deleted', (tester) async {
    await open(tester, 2);
    controller.settings = withSettings(controller.settings!, 'b2', {'identity': '/home/alice/keys', 'relay': 'wss://w'});
    expect((controller.canDeleteFolder('b2'), controller.canDeleteFolder('first')), (false, true));
  });

  testWidgets('no account is added or removed while a call is up', (tester) async {
    await open(tester, 2);
    expect(controller.canChangeAccounts, isFalse);
    await controller.removeAccount('b2');
    expect((client.stops, controller.accounts.length), (0, 2));
  });

  testWidgets('a phone back in front has every account dial, and one that did not start tried again', (tester) async {
    await open(tester, 3, failed: true);
    client.commands.clear();
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
    await tester.pumpAndSettle();
    expect(client.commands.where((c) => c['command'] == 'reconnect').map((c) => c['account']), ['first', 'b2']);
    expect(client.retries, 1);
  });

  // what the other screens are held to (accessibility_test.dart), with as many accounts as there can be
  for (final (form, size) in [('desktop', const Size(1100, 760)), ('phone', const Size(390, 844))]) {
    Future<void> each(WidgetTester tester, Future<void> Function(String screen) check) async {
      for (final t in ['Calls', 'Messages', 'Contacts', 'Presence', 'Me', 'Settings']) {
        controller.showTab(switch (t) {
          'Calls' => Tabs.calls,
          'Messages' => Tabs.messages,
          'Contacts' => Tabs.contacts,
          'Presence' => Tabs.presence,
          'Me' => Tabs.me,
          _ => Tabs.settings,
        });
        await tester.pumpAndSettle();
        await check(t);
      }
    }

    testWidgets('five accounts, $form: tap targets and labels', (tester) async {
      final semantics = tester.ensureSemantics();
      await open(tester, 5, size: size, failed: true);
      await each(tester, (screen) async {
        await expectLater(tester, meetsGuideline(androidTapTargetGuideline), reason: screen);
        await expectLater(tester, meetsGuideline(labeledTapTargetGuideline), reason: screen);
      });
      semantics.dispose();
    });

    testWidgets('five accounts, $form: twice the text size fits, and right to left', (tester) async {
      tester.platformDispatcher.textScaleFactorTestValue = 2;
      addTearDown(tester.platformDispatcher.clearAllTestValues);
      DsipApp.textDirection = TextDirection.rtl;
      addTearDown(() => DsipApp.textDirection = null);
      await open(tester, 5, size: size, failed: true);
      controller.setFrom('b2');
      await each(tester, (screen) async => expect(tester.takeException(), isNull, reason: screen));
      for (final dialog in [AccountDialog(controller: controller, account: 'b2'), RemoveAccountDialog(controller: controller, account: 'b2')]) {
        showDialog<void>(context: tester.element(find.byType(Scaffold).first), builder: (_) => dialog);
        await tester.pumpAndSettle();
        expect(tester.takeException(), isNull);
        await tester.tap(find.text('Cancel'));
        await tester.pumpAndSettle();
      }
    });
  }
}
