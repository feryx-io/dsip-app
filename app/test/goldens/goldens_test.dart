// Golden screenshots of every screen, light and dark (app plan A3), at a desktop's size and a phone's (A5, `phone-`):
// one set, made on Linux, compared on Linux, Windows and macOS. "The same on every desktop" is this test passing on
// all three; at a phone's size, a screen that does not fit fails it (an overflow is an error in a test).
//
// Drawn with the app's own fonts (Inter, Material Icons), from the fixtures `dsip-app`'s `wire_fixture` test makes, so
// what is shown is what the app sends. Made again after a deliberate change to a screen:
//   flutter test test/goldens --update-goldens

import 'dart:convert';
import 'dart:io';

import 'package:dsip_app/src/app.dart';
import 'package:dsip_app/src/client/models.dart';
import 'package:dsip_app/src/controller.dart';
import 'package:dsip_app/src/settings.dart';
import 'package:dsip_app/src/when.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

import '../fake_client.dart';
import '../two_accounts.dart';
import 'tolerant_comparator.dart';

Map<String, dynamic> _fixture(String name) =>
    jsonDecode(File('test/fixtures/$name.json').readAsStringSync()) as Map<String, dynamic>;

/// The app's fonts, as the bundle declares them: tests otherwise draw text in a placeholder font.
Future<void> loadFonts() async {
  final manifest = json.decode(await rootBundle.loadString('FontManifest.json')) as List;
  for (final family in manifest.cast<Map<String, dynamic>>()) {
    final loader = FontLoader(family['family'] as String);
    for (final font in (family['fonts'] as List).cast<Map<String, dynamic>>()) {
      loader.addFont(rootBundle.load(font['asset'] as String));
    }
    await loader.load();
  }
}

/// The state every screen is drawn from: the fixtures' calls, conversation, request, presence and sound devices.
Map<String, dynamic> seeded() {
  final state = fixture()['state'] as Map<String, dynamic>;
  (state['presence'] as Map<String, dynamic>)['following'] = _fixture('presence')['following'];
  state['audio'] = (_fixture('settings')['audio'] as Map<String, dynamic>)['audio'];
  return state;
}

/// Account [i]'s calls in the pictures: one rings at the second while nothing else is up (an account is added and
/// removed only then), but on the settings' own, none.
List<dynamic> calls(int i) => i == 1 && !quiet ? stateOf(1)['calls'] as List : <dynamic>[];

/// No call at all: what the pictures of the settings need.
bool quiet = false;

void main() {
  setUpAll(() async {
    await loadFonts();
    useTolerantGoldens();
    // the same picture in every time zone
    timesInUtc = true;
    // the day after the fixture's calls: they are under Yesterday whenever this runs
    clock = () => DateTime.utc(2026, 11, 10, 12);
    // light and dark are both drawn: the app follows the test's brightness here
    DsipApp.themeMode = ThemeMode.system;
  });

  late Directory dir;
  setUp(() {
    dir = Directory.systemTemp.createTempSync('dsip-app-golden');
    quiet = false;
  });
  tearDown(() => dir.deleteSync(recursive: true));

  // those of several accounts after all the others: a letter is drawn a shade otherwise after other pictures
  for (final several in [false, true]) {
  for (final (prefix, size) in [('', const Size(1100, 760)), ('phone-', const Size(390, 844))]) {
  for (final brightness in Brightness.values) {
    final theme = brightness.name;

    /// The app on [tab] (by its label; null: the first run), after [arrange], against `<name>-<theme>.png`.
    Future<void> shot(
      WidgetTester tester,
      String name, {
      String? tab,
      Future<void> Function(WidgetTester tester)? arrange,
      UpdateInfo? release,
      bool two = false,
    }) async {
      tester.view.physicalSize = size;
      tester.view.devicePixelRatio = 1;
      tester.platformDispatcher.platformBrightnessTestValue = brightness;
      addTearDown(tester.view.reset);
      addTearDown(tester.platformDispatcher.clearPlatformBrightnessTestValue);
      final client = FakeClient()
        ..answer = (cmd) => switch (cmd['command']) {
          'thread' => _fixture('messages')['thread'] as Map<String, dynamic>,
          _ => {'response': 'ok'},
        };
      client.release = release;
      final controller = Controller(client, SettingsStore(dir));
      if (tab != null) await tester.runAsync(() => SettingsStore(dir).save(two ? fileOf(2, '/home/alice/.local/share/dsip') : _fixture('settings')['settings'] as Map<String, dynamic>));
      await tester.pumpWidget(DsipApp(controller: controller));
      await tester.runAsync(controller.load);
      if (tab != null) {
        if (two) {
          for (var i = 0; i < 2; i++) {
            client.pushOf(ids[i], {...seeded(), ...stateOf(i)}..['calls'] = calls(i));
          }
        } else {
          client.push(seeded());
        }
        await tester.pumpAndSettle();
        if (release != null) await controller.checkForUpdate();
        await tester.tap(find.text(tab).last);
      }
      await tester.pumpAndSettle();
      if (arrange != null) await arrange(tester);
      await tester.pumpAndSettle();
      await expectLater(find.byType(DsipApp), matchesGoldenFile('$prefix$name-$theme.png'));
    }

    if (several) {
      // two accounts: what tells one from the other, and what is only there with several
      final kind = '$theme${prefix.isEmpty ? '' : ', phone'}';
      testWidgets('two accounts, calls, $kind', (tester) => shot(tester, 'two-calls', tab: 'Calls', two: true));

      testWidgets('two accounts, messages, $kind', (tester) async {
        await shot(tester, 'two-messages', tab: 'Messages', two: true, arrange: (tester) async {
          final row = find.byKey(const Key('conversation-b2/$talk'));
          await tester.scrollUntilVisible(row, 150, scrollable: find.byWidgetPredicate((w) => w is Scrollable && w.axisDirection == AxisDirection.down).first);
          await tester.pumpAndSettle();
          // a phone shows the list or the thread: here the list
          if (prefix.isEmpty) await tester.tap(row);
        });
      });

      testWidgets('two accounts, contacts, $kind', (tester) => shot(tester, 'two-contacts', tab: 'Contacts', two: true));

      testWidgets('two accounts, settings, $kind', (tester) {
        quiet = true;
        return shot(tester, 'two-settings', tab: 'Me', two: true, arrange: (t) => t.tap(find.byKey(const Key('open-settings'))));
      });

      testWidgets('two accounts, removing one, $kind', (tester) async {
        quiet = true;
        await shot(tester, 'two-remove', tab: 'Me', two: true, arrange: (tester) async {
          for (final key in ['open-settings', 'account-menu-b2', 'account-remove-b2']) {
            await tester.tap(find.byKey(Key(key)));
            await tester.pumpAndSettle();
          }
        });
      });

      testWidgets('adding an account, $kind', (tester) async {
        quiet = true;
        await shot(tester, 'two-add', tab: 'Me', two: true, arrange: (tester) async {
          for (final key in ['open-settings', 'account-add']) {
            await tester.tap(find.byKey(Key(key)));
            await tester.pumpAndSettle();
          }
        });
      });
      continue;
    }

    testWidgets('first run, $theme${prefix.isEmpty ? '' : ', phone'}', (tester) => shot(tester, 'first_run'));

    testWidgets('calls, $theme${prefix.isEmpty ? '' : ', phone'}', (tester) => shot(tester, 'calls', tab: 'Calls'));

    // the history, below the calls going on: a line a call, the answered one opened to its details
    testWidgets('call history, $theme${prefix.isEmpty ? '' : ', phone'}', (tester) async {
      await shot(
        tester,
        'history',
        tab: 'Calls',
        arrange: (tester) async {
          const answered = Key('history-01M6BTTMQ9QMKY9SYTY8415VZ0');
          await tester.scrollUntilVisible(find.byKey(answered), 200, scrollable: find.byType(Scrollable).first);
          await tester.pumpAndSettle();
          await tester.tap(find.byKey(answered));
          await tester.pumpAndSettle();
          await tester.drag(find.byType(Scrollable).first, const Offset(0, -2000));
        },
      );
    });

    testWidgets('messages, $theme${prefix.isEmpty ? '' : ', phone'}', (tester) async {
      await shot(
        tester,
        'messages',
        tab: 'Messages',
        arrange: (tester) => tester.tap(find.byKey(const Key('conversation-MDFNNkVLUlRWRzNDNTVERk1RNDAxRzNNQTk'))),
      );
    });

    testWidgets('contacts, $theme${prefix.isEmpty ? '' : ', phone'}', (tester) => shot(tester, 'contacts', tab: 'Contacts'));

    testWidgets('presence, $theme${prefix.isEmpty ? '' : ', phone'}', (tester) => shot(tester, 'presence', tab: 'Presence'));

    testWidgets('me, $theme${prefix.isEmpty ? '' : ', phone'}', (tester) => shot(tester, 'me', tab: 'Me'));

    testWidgets('settings, $theme${prefix.isEmpty ? '' : ', phone'}', (tester) => shot(tester, 'settings', tab: 'Me', arrange: (t) => t.tap(find.byKey(const Key('open-settings')))));

    testWidgets('an update, $theme${prefix.isEmpty ? '' : ', phone'}', (tester) async {
      await shot(
        tester,
        'update',
        tab: 'Presence',
        release: const UpdateInfo(
          version: '0.2.0',
          notes: 'https://github.com/feryx-io/dsip-app/releases/tag/v0.2.0',
          canInstall: true,
        ),
      );
    });
  }
  }
  }
}
