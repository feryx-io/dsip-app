// Placing a call whose key is not found, answering a video call with the camera or without, and what a call sent in
// the clear says.

import 'dart:io';

import 'package:dsip_app/src/app.dart';
import 'package:dsip_app/src/controller.dart';
import 'package:dsip_app/src/settings.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

import 'fake_client.dart';

void main() {
  late Directory dir;
  setUp(() => dir = Directory.systemTemp.createTempSync('dsip-app-calls'));
  tearDown(() => dir.deleteSync(recursive: true));

  Future<FakeClient> open(WidgetTester tester, Map<String, dynamic> Function(Map<String, dynamic>) answer) async {
    tester.view.physicalSize = const Size(1200, 1600);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final client = FakeClient()..answer = answer;
    final controller = Controller(client, SettingsStore(dir));
    await tester.runAsync(() => controller.store.save({'identity': '${dir.path}/identity', 'relay': 'wss://r/dsip'}));
    await tester.pumpWidget(DsipApp(controller: controller));
    await tester.runAsync(controller.load);
    client.push(fixture()['state'] as Map<String, dynamic>);
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 100));
    return client;
  }

  testWidgets('a key not found is asked about each time, and giving up is the default', (tester) async {
    final client = await open(tester, (c) => c['command'] == 'call' ? {'response': 'key_not_found', 'to': c['to']} : {'response': 'call', 'call': 9});
    await tester.enterText(find.byKey(const Key('call-to')), 'did:key:z6MkZoe');
    await tester.tap(find.widgetWithText(FilledButton, 'Call'));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('key-not-found')), findsOneWidget);
    expect(client.commands.where((c) => c['command'] == 'call_in_clear'), isEmpty);
    // tried again: asked again
    await tester.tap(find.byKey(const Key('call-again')));
    await tester.pumpAndSettle();
    expect(client.commands.where((c) => c['command'] == 'call').length, 2);
    await tester.tap(find.byKey(const Key('call-cancel')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('key-not-found')), findsNothing);
    expect(client.commands.where((c) => c['command'] == 'call_in_clear'), isEmpty);
    // the choice of the last call says nothing of this one
    await tester.tap(find.widgetWithText(FilledButton, 'Call'));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('call-in-clear')));
    await tester.pumpAndSettle();
    expect(client.commands.last, {'command': 'call_in_clear', 'to': 'did:key:z6MkZoe'});
  });

  testWidgets('a video call ringing here is answered with the camera only when asked', (tester) async {
    final client = await open(tester, (_) => {'response': 'ok'});
    await tester.ensureVisible(find.byKey(const Key('answer-video-3')));
    await tester.tap(find.byKey(const Key('answer-video-3')));
    await tester.pump();
    expect(client.commands.last, {'command': 'hold_and_answer', 'call': 3, 'video': true}, reason: 'the call the user is on is held');
    // the fixture's call 2 went out in the clear, and says so; call 3 did not
    expect(find.byKey(const Key('in-clear-2')), findsOneWidget);
    expect(find.byKey(const Key('in-clear-3')), findsNothing);
  });

  testWidgets('a call ringing in during another can be answered with that one held or ended; one not answered yet can only end', (tester) async {
    final client = await open(tester, (_) => {'response': 'ok'});
    Future<void> show(String two) async {
      final state = fixture()['state'] as Map<String, dynamic>;
      final calls = (state['calls'] as List).cast<Map<String, dynamic>>();
      client.push({
        ...state,
        'calls': [
          {...calls.firstWhere((c) => c['id'] == 2), 'state': {'state': two, if (two == 'answered') 'answered_by': 'user', if (two == 'ended') 'reason': 'user.hangup'}},
          {...calls.firstWhere((c) => c['id'] == 3), 'direction': 'incoming', 'state': {'state': 'ringing'}},
        ],
      });
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 100));
    }

    await show('answered');
    expect(find.byKey(const Key('waiting-3')), findsNothing);
    for (final (label, command) in [('Hold & answer', 'hold_and_answer'), ('End call & answer', 'answer')]) {
      await tester.ensureVisible(find.text(label));
      await tester.tap(find.text(label));
      await tester.pump();
      expect(client.commands.last, {'command': command, 'call': 3});
    }
    await show('calling');
    expect(find.text('Hold & answer'), findsNothing);
    expect(find.byKey(const Key('waiting-3')), findsOneWidget);
    expect(find.text('Answering ends the call you are on.'), findsOneWidget);
    final answer = find.text('End call & answer');
    await tester.ensureVisible(answer);
    await tester.tap(answer);
    await tester.pump();
    expect(client.commands.last, {'command': 'answer', 'call': 3});
    // the other over, it is a call like any
    await show('ended');
    expect(find.byKey(const Key('waiting-3')), findsNothing);
    expect(find.text('Answer'), findsOneWidget);
  });

  testWidgets('a call that reaches nobody yet says so, and rings once it does', (tester) async {
    final client = await open(tester, (_) => {'response': 'ok'});
    Future<void> show(Map<String, dynamic> call) async {
      final state = fixture()['state'] as Map<String, dynamic>;
      final two = (state['calls'] as List).cast<Map<String, dynamic>>().firstWhere((c) => c['id'] == 2);
      client.push({
        ...state,
        'calls': [
          {...two, 'direction': 'outgoing', ...call},
        ],
      });
      await tester.pump();
      await tester.pump(const Duration(milliseconds: 100));
    }

    await show({'state': {'state': 'calling'}});
    expect(find.text('Calling…'), findsOneWidget);
    await show({'state': {'state': 'calling'}, 'waiting': true});
    expect(find.text('Still trying to reach them…'), findsOneWidget);
    await show({'state': {'state': 'ringing'}});
    expect(find.text('Ringing…'), findsOneWidget);
  });
}
