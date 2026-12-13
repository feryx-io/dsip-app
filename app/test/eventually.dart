import 'dart:async';

import 'package:flutter_test/flutter_test.dart';

/// Wait for what real IO brings about (a file written, the app started again): [done] is asked every 10 ms of real
/// time, the frame pumped between, for at most five seconds. A fixed wait instead is a guess at how fast the machine
/// running the tests writes a file, and a slow one fails it.
Future<void> eventually(WidgetTester tester, FutureOr<bool> Function() done, {required String what}) async {
  for (var i = 0; i < 500; i++) {
    if (await tester.runAsync(() async => done()) ?? false) return;
    await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 10)));
    await tester.pump();
  }
  fail('$what: not within five seconds');
}
