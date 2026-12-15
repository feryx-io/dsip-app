import 'package:dsip_app/src/tray.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  testWidgets('a link the runner hands over while the app runs is opened', (tester) async {
    final opened = <String>[];
    Tray.links(opened.add);
    const codec = StandardMethodCodec();
    Future<void> call(String method, Object? arguments) => tester.binding.defaultBinaryMessenger
        .handlePlatformMessage('dsip/tray', codec.encodeMethodCall(MethodCall(method, arguments)), (_) {});

    await call('link', 'dsip:add?i=did%3Adsip%3Aabc&n=Ada');
    // what is not a link's text, and what is not `link`, is passed over
    await call('link', 7);
    await call('other', 'dsip:add?i=did%3Adsip%3Axyz');
    expect(opened, ['dsip:add?i=did%3Adsip%3Aabc&n=Ada']);
  });
}
