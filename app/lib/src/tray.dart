import 'dart:io';

import 'package:flutter/services.dart';

import '../l10n/app_localizations.dart';

/// The app in Windows' notification area (`windows/runner/tray.cpp`): closing the window hides it there, so calls
/// still ring; the icon opens it again, and Quit in the icon's menu ends the app. The runner does it all; from here
/// it only learns its menu's words in the app's language.
class Tray {
  static const _channel = MethodChannel('dsip/tray');
  static String? _told;

  /// Hear the links a desktop opens the app with while it runs, each given to [open] (`link` on the channel). On
  /// Windows and Linux, DSIP started again with a `dsip:` link hands it to the one running
  /// (`windows/runner/main.cpp`, `linux/runner/my_application.cc`), and the link that started the app is its
  /// argument (`main.dart`). macOS gives the app every link itself (`macos/Runner/AppDelegate.swift`), and holds one
  /// that came before this was listening: `takeLink` asks for it.
  static void links(void Function(String link) open) {
    if (!Platform.isWindows && !Platform.isLinux && !Platform.isMacOS) return;
    _channel.setMethodCallHandler((call) async {
      if (call.method == 'link' && call.arguments is String) open(call.arguments as String);
    });
    if (!Platform.isMacOS) return;
    _channel.invokeMethod<String>('takeLink').then((link) {
      if (link != null) open(link);
    })
        // a runner that holds none (a test's)
        .catchError((Object _) {});
  }

  /// Give the runner its words from [s], once a language. Nothing on other systems.
  static void labels(Strings s) {
    if (!Platform.isWindows || _told == s.localeName) return;
    _told = s.localeName;
    _channel
        .invokeMethod<void>('labels', {'open': s.trayOpen, 'quit': s.trayQuit, 'running': s.trayRunning})
        // a runner without a tray (a test's): its own words stay
        .catchError((Object _) {});
  }
}
