import 'dart:convert';
import 'dart:io';

import 'package:flutter/services.dart';

/// The app's own log, for sending when something goes wrong: what the Rust core wrote, the file before it first.
/// A phone keeps it in the app's folder (`dsip.log`, `app/rust/src/logfile.rs`), a Windows desktop in
/// `%LOCALAPPDATA%\dsip` (`app/rust/src/api/app.rs`); elsewhere the core logs to the terminal and there is none.

/// The log files of the app whose folder is [appDir], oldest first; empty where the app keeps none. Tests set it.
List<File> Function(Directory appDir) logFiles = (appDir) {
  final sep = Platform.pathSeparator;
  final dir = Platform.isAndroid
      ? appDir.path
      : Platform.isWindows && Platform.environment['LOCALAPPDATA'] != null
          ? '${Platform.environment['LOCALAPPDATA']}${sep}dsip'
          : null;
  return dir == null ? const [] : [File('$dir${sep}dsip.old.log'), File('$dir${sep}dsip.log')];
};

/// Whether this app keeps a log to send.
bool keepsLog(Directory appDir) => logFiles(appDir).isNotEmpty;

/// The log's text, the older file first; null when nothing was written yet. Bytes that are not UTF-8 (a line cut
/// where a file was set aside) are replaced, not refused.
Future<String?> readLog(Directory appDir) async {
  final parts = <String>[];
  for (final f in logFiles(appDir)) {
    if (await f.exists()) parts.add(const Utf8Codec(allowMalformed: true).decode(await f.readAsBytes()));
  }
  final text = parts.join();
  return text.isEmpty ? null : text;
}

/// The name the log is offered under, for the time [now].
String logFileName(DateTime now) {
  String two(int n) => n.toString().padLeft(2, '0');
  return 'dsip-log-${now.year}-${two(now.month)}-${two(now.day)}-${two(now.hour)}${two(now.minute)}.txt';
}

/// Hand the file at [path] to the system's share sheet (Android: `shareFile`, MainActivity.kt); whether it opened.
/// Tests set it.
Future<bool> Function(String path) shareFile = (path) async =>
    await const MethodChannel('dsip/mobile').invokeMethod<bool>('shareFile', {'path': path, 'type': 'text/plain'}) ?? false;
