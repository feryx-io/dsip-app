import 'package:dsip_app/l10n/app_localizations.dart';
import 'package:dsip_app/src/screens/form_dialog.dart';
import 'package:dsip_app/src/screens/invite.dart';
import 'package:dsip_app/src/screens/scan.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

const did = 'did:dsip:fpc7hbltq2vm3k5xw4yj6n7rzs2a3b4c5d6e7f2g3h4i5j6k7lmq';

Widget app(Widget home) => MaterialApp(
  localizationsDelegates: Strings.localizationsDelegates,
  supportedLocales: Strings.supportedLocales,
  home: Scaffold(body: home),
);

void main() {
  test('a link carries the identity and the name in its fragment, and reads back', () {
    final link = inviteLink(did, name: 'José & Ana');
    final uri = Uri.parse(link);
    expect('${uri.scheme}://${uri.host}${uri.path}', inviteBase);
    // nothing of who is invited is in what a browser sends the server
    expect(uri.query, isEmpty);
    expect(link.substring(0, link.indexOf('#')), inviteBase);
    expect(parseInvite(link), (did: did, name: 'José & Ana'));
    expect(parseInvite(inviteLink(did)), (did: did, name: null));
    expect(parseInvite(inviteLink(did, name: '  ')), (did: did, name: null));
    // what a scanner compares a code with
    expect(link.toUpperCase().startsWith(inviteScanPrefix), isTrue);
  });

  test('the link the system opens the app with names the same, in its query', () {
    final link = inviteAppLink(did, name: 'José & Ana');
    expect(link, startsWith('dsip:add?i='));
    expect(parseInvite(link), (did: did, name: 'José & Ana'));
    expect(parseInvite('DSIP:add?i=$did'), (did: did, name: null));
    // as a browser's page writes it (encodeURIComponent: %20 for a space)
    expect(parseInvite('dsip:add?i=${Uri.encodeComponent(did)}&n=James%20Windows'), (did: did, name: 'James Windows'));
    for (final no in ['dsip:', 'dsip:add', 'dsip:call?i=$did', 'dsip://add?i=$did', 'dsip:add?i=nobody', 'dsip:add?i=$did${'x' * 2048}']) {
      expect(parseInvite(no), isNull, reason: no);
    }
  });

  test('an identity as typed is itself; anything else is not an invitation', () {
    expect(parseInvite('  $did '), (did: did, name: null));
    expect(identityIn(' $did'), did);
    expect(identityIn(inviteLink(did, name: 'Ana')), did);
    expect(identityIn('alice@example.org'), 'alice@example.org');
    for (final no in [
      '',
      'https://feryx.io/add',
      'https://feryx.io/add#i=nobody',
      'https://feryx.io/other#i=$did',
      'https://example.org/add#i=$did',
      'http://feryx.io/add#i=$did',
      'https://feryx.io/add#i=did:dsip:a%20b',
      'https://feryx.io/add#i=%ZZ',
      'did:dsip:a b',
    ]) {
      expect(parseInvite(no), isNull, reason: no);
    }
  });

  testWidgets('the invitation shows the code and the link, and copies the link', (tester) async {
    String? copied;
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
      if (call.method == 'Clipboard.setData') copied = (call.arguments as Map)['text'] as String;
      return null;
    });
    await tester.pumpWidget(app(Builder(
      builder: (context) => TextButton(onPressed: () => showInvite(context, did, name: 'Ana'), child: const Text('go')),
    )));
    await tester.tap(find.text('go'));
    await tester.pumpAndSettle();
    final link = inviteLink(did, name: 'Ana');
    expect(find.byKey(const Key('invite-link-qr')), findsOneWidget);
    expect(tester.widget<SelectableText>(find.byKey(const Key('invite-link'))).data, link);
    await tester.tap(find.byKey(const Key('invite-copy')));
    await tester.pump();
    expect(copied, link);
    expect(find.text('Copied'), findsOneWidget);
  });

  testWidgets('a scanned invitation fills the form; the button is only where the device scans', (tester) async {
    final wasAvailable = scanAvailable;
    final wasScan = scanCode;
    addTearDown(() {
      scanAvailable = wasAvailable;
      scanCode = wasScan;
    });
    String? asked;
    scanCode = (context, prefix) async {
      asked = prefix;
      return inviteLink(did, name: 'Ana');
    };
    List<String>? answer;
    Widget form() => Builder(
      builder: (context) => TextButton(
        child: const Text('go'),
        onPressed: () async => answer = await showDialog<List<String>>(
          context: context,
          builder: (_) => FormDialog(
            title: 'Add',
            fields: const ['Who', 'Name'],
            scanPrefix: inviteScanPrefix,
            onScan: (code) {
              final who = parseInvite(code);
              return [who?.did, who?.name];
            },
          ),
        ),
      ),
    );

    scanAvailable = () => false;
    await tester.pumpWidget(app(form()));
    await tester.tap(find.text('go'));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('form-scan')), findsNothing);
    await tester.tap(find.text('Cancel'));
    await tester.pumpAndSettle();

    scanAvailable = () => true;
    await tester.tap(find.text('go'));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('form-scan')));
    await tester.pumpAndSettle();
    expect(asked, inviteScanPrefix);
    await tester.tap(find.widgetWithText(FilledButton, 'Add'));
    await tester.pumpAndSettle();
    expect(answer, [did, 'Ana']);
  });
}
