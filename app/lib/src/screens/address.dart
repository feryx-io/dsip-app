import 'dart:async';

import 'package:file_picker/file_picker.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../../l10n/app_localizations.dart';
import '../client/models.dart';
import '../controller.dart';
import 'invite.dart';

/// Copy [did], someone's identity, to the clipboard and say so: to paste where a call is placed, or to share.
Future<void> copyAddress(BuildContext context, String did) async {
  final s = Strings.of(context);
  final messenger = ScaffoldMessenger.of(context);
  await Clipboard.setData(ClipboardData(text: did));
  messenger.showSnackBar(SnackBar(content: Text(s.meCopied)));
}

/// An image file the user picks for a contact's picture: its bytes; null when they go back. Tests set it.
Future<Uint8List?> Function() pickPicture = () async {
  final file = await FilePicker.pickFile(type: FileType.image);
  return file?.readAsBytes();
};

/// Call [to], with video when [video] (asking for the camera first on a phone). When the key the call would be sealed to
/// is not found, the user is asked what to do; nothing is chosen for them, and the choice is for this call alone. It is
/// [account] that calls. The last command's response.
Future<Map<String, dynamic>> placeCall(BuildContext context, Controller controller, String to, {bool video = false, required String account}) async {
  final s = Strings.of(context);
  final messenger = ScaffoldMessenger.maybeOf(context);
  if (video) await controller.mobile?.requestCamera();
  // an invitation link pasted where the call is placed is the identity it names
  final did = identityIn(to);
  // looking someone up takes seconds when what answers is slow or away: said, once it is more than a moment
  Future<Map<String, dynamic>> run(String command) async {
    final said = Timer(const Duration(milliseconds: 800), () {
      messenger?.showSnackBar(SnackBar(content: Text(s.callLookingUp), duration: const Duration(seconds: 20)));
    });
    try {
      return await controller.run({'command': command, 'to': did, if (video) 'video': true}, account: account);
    } finally {
      if (said.isActive) {
        said.cancel();
      } else {
        messenger?.hideCurrentSnackBar();
      }
    }
  }

  var r = await run('call');
  while (r['response'] == 'key_not_found') {
    if (!context.mounted) return r;
    final choice = await _askKeyNotFound(context, controller.stateOf(account)?.nameOf(did) ?? shortDid(did));
    if (choice == null) return r;
    r = await run(choice);
  }
  return r;
}

/// The key of [name] was not found: `call` to try again, `call_in_clear` to call all the same, null to give up.
Future<String?> _askKeyNotFound(BuildContext context, String name) {
  final s = Strings.of(context);
  return showDialog<String>(
    context: context,
    builder: (context) => AlertDialog(
      key: const Key('key-not-found'),
      title: Text(s.keyNotFoundTitle(name)),
      content: Text(s.keyNotFoundBody),
      scrollable: true,
      actions: [
        TextButton(key: const Key('call-in-clear'), onPressed: () => Navigator.pop(context, 'call_in_clear'), child: Text(s.callInClear)),
        TextButton(key: const Key('call-again'), onPressed: () => Navigator.pop(context, 'call'), child: Text(s.tryAgain)),
        FilledButton(key: const Key('call-cancel'), autofocus: true, onPressed: () => Navigator.pop(context), child: Text(s.cancel)),
      ],
    ),
  );
}

/// Whether the window has room for a video button beside the call button in a list's row; a phone's width keeps it
/// in the row's menu.
bool roomForVideoButton(BuildContext context) => MediaQuery.sizeOf(context).width >= 600;
