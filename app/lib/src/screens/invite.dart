import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../../l10n/app_localizations.dart';
import '../invite_link.dart';
import 'scan.dart';

export '../invite_link.dart';

/// An invitation: this identity as a link, and the link as a QR code, to send by any means (a text, an email, a
/// screen held up). It carries who to reach and what they call themselves, and grants nothing: whoever has it
/// introduces themselves, and the one who sent it accepts or declines (core §19.4).
///
/// The identity and the name ride in the fragment, which a browser keeps to itself: the page the link opens never
/// tells its server who is being invited.

/// Show the invitation to [did] (who calls themselves [name]): the QR code, the link, and a button that copies it.
Future<void> showInvite(BuildContext context, String did, {String? name}) {
  final link = inviteLink(did, name: name);
  return showDialog<void>(
    context: context,
    builder: (context) {
      final s = Strings.of(context);
      return AlertDialog(
        key: const Key('invite-dialog'),
        title: Text(s.inviteTitle),
        content: SizedBox(
          width: 320,
          child: SingleChildScrollView(
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                Text(s.inviteHint),
                const SizedBox(height: 16),
                CodeQr(link, key: const Key('invite-link-qr'), size: 220),
                const SizedBox(height: 16),
                SelectableText(link, key: const Key('invite-link'), style: Theme.of(context).textTheme.bodySmall),
              ],
            ),
          ),
        ),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context), child: Text(s.inviteClose)),
          FilledButton.icon(
            key: const Key('invite-copy'),
            icon: const Icon(Icons.link),
            label: Text(s.inviteCopy),
            onPressed: () async {
              final messenger = ScaffoldMessenger.of(context);
              await Clipboard.setData(ClipboardData(text: link));
              messenger.showSnackBar(SnackBar(content: Text(s.meCopied)));
            },
          ),
        ],
      );
    },
  );
}
