import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../../l10n/app_localizations.dart';
import 'scan.dart';

/// An invitation: this identity as a link, and the link as a QR code, to send by any means (a text, an email, a
/// screen held up). It carries who to reach and what they call themselves, and grants nothing: whoever has it
/// introduces themselves, and the one who sent it accepts or declines (core §19.4).
///
/// The identity and the name ride in the fragment, which a browser keeps to itself: the page the link opens never
/// tells its server who is being invited.

/// Where an invitation link points.
const inviteBase = 'https://feryx.io/add';

/// What a scanned QR code starts with when it is an invitation (as [ScanPage] compares: in capitals).
const inviteScanPrefix = 'HTTPS://FERYX.IO/ADD#';

/// The link that invites someone to [did], who calls themselves [name].
String inviteLink(String did, {String? name}) {
  final n = name?.trim() ?? '';
  return '$inviteBase#i=${Uri.encodeQueryComponent(did)}${n.isEmpty ? '' : '&n=${Uri.encodeQueryComponent(n)}'}';
}

/// Who [text] names: an identity as typed (`did:…`), or an invitation link, with the name it claims. Null when it is
/// neither.
({String did, String? name})? parseInvite(String text) {
  final t = text.trim();
  if (t.startsWith('did:')) return t.contains(RegExp(r'\s')) ? null : (did: t, name: null);
  final uri = Uri.tryParse(t);
  if (uri == null || uri.scheme.toLowerCase() != 'https' || uri.host.toLowerCase() != 'feryx.io' || uri.path != '/add') return null;
  final Map<String, String> parts;
  try {
    parts = Uri.splitQueryString(uri.fragment);
  } on FormatException {
    return null;
  }
  final did = parts['i']?.trim() ?? '';
  if (!did.startsWith('did:') || did.contains(RegExp(r'\s'))) return null;
  final name = parts['n']?.trim() ?? '';
  return (did: did, name: name.isEmpty ? null : name);
}

/// [text] with an invitation link replaced by the identity it names: what a field that takes an identity sends on.
String identityIn(String text) => parseInvite(text)?.did ?? text.trim();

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
