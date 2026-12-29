import 'package:flutter/material.dart';

import '../../l10n/app_localizations.dart';
import '../client/models.dart';
import '../controller.dart';
import 'messages.dart' show introduce;
import 'reasons.dart';

/// Say why a call placed here ended without an answer: in passing, or, where they have not accepted the user yet (core
/// §19.4), with the way to ask them. [context] is a scaffold's.
Future<void> tellUnanswered(BuildContext context, Controller c, UnansweredCall ended) async {
  final s = Strings.of(context);
  final (:account, :call) = ended;
  final state = c.stateOf(account);
  final name = state?.nameOf(call.peer, offered: call.peerName) ?? shortDid(call.peer);
  if (call.reason != 'policy.first-contact-required') {
    ScaffoldMessenger.of(context).showSnackBar(
      SnackBar(key: const Key('unanswered'), content: Text(s.callUnanswered(c.withAccountName(name, account), endedReason(s, call.reason)))),
    );
    return;
  }
  // one already asked and still to answer is not asked again
  final waiting = state?.messaging.introduced.any((i) => i.to == call.peer && !i.accepted) ?? false;
  final ask = await showDialog<bool>(
    context: context,
    builder: (context) => AlertDialog(
      key: const Key('not-accepted'),
      title: Text(s.notAcceptedTitle(name)),
      content: Text(waiting ? s.notAcceptedWaiting : s.notAcceptedBody),
      actions: [
        TextButton(onPressed: () => Navigator.pop(context, false), child: Text(waiting ? s.inviteClose : s.cancel)),
        if (!waiting)
          FilledButton.icon(
            key: const Key('not-accepted-introduce'),
            onPressed: () => Navigator.pop(context, true),
            icon: const Icon(Icons.waving_hand_outlined),
            label: Text(s.actionIntroduce),
          ),
      ],
    ),
  );
  if (ask != true || !context.mounted) return;
  await introduce(context, c, initial: [call.peer, '', state?.names[call.peer] ?? call.peerName ?? ''], account: account);
}
