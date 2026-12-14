import 'dart:io';

import 'package:dsip_app/src/app.dart';
import 'package:dsip_app/src/controller.dart';
import 'package:dsip_app/src/log_file.dart';
import 'package:dsip_app/src/screens/backup_file.dart';
import 'package:dsip_app/src/screens/settings.dart';
import 'package:dsip_app/src/settings.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

import 'fake_client.dart';
import 'fake_mobile.dart';
import 'eventually.dart';

void main() {
  late Directory dir;
  late FakeClient client;

  setUp(() {
    dir = Directory.systemTemp.createTempSync('dsip-app-test');
    client = FakeClient();
    // an app that keeps its log in its folder, as a phone does
    final real = logFiles;
    logFiles = (d) => [File('${d.path}/dsip.old.log'), File('${d.path}/dsip.log')];
    addTearDown(() => logFiles = real);
  });
  tearDown(() => dir.deleteSync(recursive: true));

  /// The app started, on the Settings screen, the Diagnostics section in view.
  Future<Controller> open(WidgetTester tester, {bool phone = false}) async {
    final controller = Controller(client, SettingsStore(dir), mobile: phone ? FakeMobile(client: client) : null);
    await tester.binding.setSurfaceSize(const Size(1200, 1100));
    await tester.runAsync(() => SettingsStore(dir).save({'identity': '/x', 'relay': 'wss://r/dsip'}));
    await tester.pumpWidget(DsipApp(controller: controller));
    await tester.runAsync(controller.load);
    client.push(fixture()['state'] as Map<String, dynamic>);
    await tester.pumpAndSettle();
    await tester.tap(find.text('Me'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Settings'));
    await tester.pumpAndSettle();
    await tester.scrollUntilVisible(find.byKey(const Key('log-save')), 300, scrollable: find.descendant(of: find.byType(SettingsScreen), matching: find.byType(Scrollable)).first);
    return controller;
  }

  Future<void> press(WidgetTester tester, String key, bool Function() done, String what) async {
    await tester.ensureVisible(find.byKey(Key(key)));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(Key(key)));
    // each file read ends outside the test's clock, and what follows it runs at the next pump
    await eventually(tester, done, what: what);
  }

  test('the log is the file before and then the one being written; none written is no log', () async {
    expect(await readLog(dir), isNull);
    await File('${dir.path}/dsip.log').writeAsString('2026-12-12T18:22:38Z INFO two\n');
    expect(await readLog(dir), '2026-12-12T18:22:38Z INFO two\n');
    await File('${dir.path}/dsip.old.log').writeAsBytes([...'2026-12-12T18:00:00Z INFO one\n'.codeUnits, 0xff, 0x0a]);
    final text = (await readLog(dir))!;
    expect(text, startsWith('2026-12-12T18:00:00Z INFO one\n'));
    expect(text, endsWith('2026-12-12T18:22:38Z INFO two\n'));
    expect(logFileName(DateTime(2026, 12, 2, 8, 5)), 'dsip-log-2026-12-02-0805.txt');
  });

  testWidgets('an app that keeps no log offers none', (tester) async {
    logFiles = (_) => const [];
    final controller = Controller(client, SettingsStore(dir));
    await tester.binding.setSurfaceSize(const Size(1200, 4000));
    await tester.runAsync(() => SettingsStore(dir).save({'identity': '/x', 'relay': 'wss://r/dsip'}));
    await tester.pumpWidget(DsipApp(controller: controller));
    await tester.runAsync(controller.load);
    client.push(fixture()['state'] as Map<String, dynamic>);
    await tester.pumpAndSettle();
    await tester.tap(find.text('Me'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Settings'));
    await tester.pumpAndSettle();
    expect(find.text('Diagnostics'), findsNothing);
    expect(find.byKey(const Key('log-save')), findsNothing);
  });

  testWidgets('a desktop saves its log as a file, and says so; with nothing logged it says that', (tester) async {
    final saved = <String, String>{};
    saveBackupFile = (name, text) async {
      saved[name] = text;
      return true;
    };
    addTearDown(() => saveBackupFile = (_, _) async => false);
    await open(tester);
    expect(find.byKey(const Key('log-share')), findsNothing, reason: 'sharing is a phone\'s');

    await press(tester, 'log-save', () => shows(find.text('There is no log yet.')), 'no log said');
    expect(find.text('There is no log yet.'), findsOneWidget);
    expect(saved, isEmpty);

    await tester.runAsync(() => File('${dir.path}/dsip.log').writeAsString('INFO bound\n'));
    await press(tester, 'log-save', () => saved.isNotEmpty, 'the log saved');
    expect(saved.values.single, 'INFO bound\n');
    expect(saved.keys.single, matches(RegExp(r'^dsip-log-\d{4}-\d\d-\d\d-\d{4}\.txt$')));
    expect(find.text('Saved.'), findsOneWidget);
  });

  testWidgets('a phone shares its log as one file, and says when no app takes it', (tester) async {
    final shared = <String>[];
    var takes = true;
    final real = shareFile;
    shareFile = (path) async {
      shared.add(await File(path).readAsString());
      return takes;
    };
    addTearDown(() => shareFile = real);
    await tester.runAsync(() async {
      await File('${dir.path}/dsip.old.log').writeAsString('INFO one\n');
      await File('${dir.path}/dsip.log').writeAsString('INFO two\n');
    });
    await open(tester, phone: true);

    await press(tester, 'log-share', () => shared.isNotEmpty, 'the log shared');
    final said = find.byKey(const Key('log-said'));
    expect(shared, ['INFO one\nINFO two\n'], reason: said.evaluate().isEmpty ? 'nothing said' : tester.widget<Text>(said).data);
    expect(find.byKey(const Key('log-said')), findsNothing);

    takes = false;
    await press(tester, 'log-share', () => shows(find.text('No app here can take the file. Save it as a file instead.')), 'no app to share with said');
    expect(find.text('No app here can take the file. Save it as a file instead.'), findsOneWidget);
  });
}
