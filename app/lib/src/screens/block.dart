import 'package:flutter/material.dart';

import '../../l10n/app_localizations.dart';
import '../client/models.dart';
import '../controller.dart';
import '../when.dart';
import 'accounts.dart';
import 'avatar.dart';
import 'confirm.dart';

/// Ask, then block [did] for [state]'s account ([offered]: the name it gives itself). Whether it was done.
Future<bool> blockIdentity(BuildContext context, Controller controller, AppState state, String did, {String? offered}) async {
  final s = Strings.of(context);
  final who = state.nameOf(did, offered: offered);
  final messenger = ScaffoldMessenger.of(context);
  final navigator = Navigator.of(context, rootNavigator: true);
  final yes = await showDialog<bool>(
    context: context,
    builder: (context) => AlertDialog(
      title: Text(s.blockTitle(who)),
      content: SingleChildScrollView(child: Text(s.blockConfirm)),
      actions: [
        TextButton(onPressed: () => Navigator.pop(context, false), child: Text(s.cancel)),
        FilledButton(key: const Key('confirm'), onPressed: () => Navigator.pop(context, true), child: Text(s.blockAction)),
      ],
    ),
  );
  if (yes != true) return false;
  final r = await controller.run({'command': 'block', 'identity': did, 'name': ?offered}, account: state.account);
  if (r['response'] != 'ok') return false;
  messenger
    ..hideCurrentSnackBar()
    ..showSnackBar(SnackBar(
      content: Text(s.blockDone(who)),
      duration: const Duration(seconds: 8),
      persist: false, // Flutter keeps one with a button until it is pressed
      action: SnackBarAction(
        label: s.unblockAction,
        onPressed: () {
          // the screen it was blocked from may be gone by now
          if (navigator.mounted) unblockIdentity(navigator.context, controller, state.account, did, offered: offered);
        },
      ),
    ));
  return true;
}

/// Unblock [did] for [account]. What the block withdrew can be given back with it: asked, where there is any.
Future<void> unblockIdentity(BuildContext context, Controller controller, String account, String did, {String? offered}) async {
  final s = Strings.of(context);
  final state = controller.stateOf(account);
  if (state == null) return;
  final who = state.nameOf(did, offered: offered);
  final messenger = ScaffoldMessenger.of(context);
  var share = false;
  if (state.presence.again.contains(did)) {
    final answer = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(s.unblockTitle(who)),
        content: SingleChildScrollView(child: Text(s.unblockAsk)),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context), child: Text(s.cancel)),
          TextButton(key: const Key('unblock-only'), onPressed: () => Navigator.pop(context, false), child: Text(s.unblockAction)),
          FilledButton(key: const Key('unblock-share'), onPressed: () => Navigator.pop(context, true), child: Text(s.unblockAndShare)),
        ],
      ),
    );
    if (answer == null) return;
    share = answer;
  }
  final r = await controller.run({'command': 'unblock', 'identity': did}, account: account);
  if (!share || r['response'] != 'ok') return;
  final again = await controller.run({'command': 'share_again', 'identity': did}, account: account);
  messenger
    ..hideCurrentSnackBar()
    ..showSnackBar(SnackBar(content: Text(again['response'] == 'ok' ? s.presenceSharedAgain(who) : s.presenceShareAgainFailed(who))));
}

/// The people blocked by the accounts shown, over the screen it is opened from: the same lists as in Settings.
Future<void> showBlocked(BuildContext context, Controller controller) => showDialog<void>(
  context: context,
  builder: (context) {
    final s = Strings.of(context);
    return AlertDialog(
      key: const Key('blocked-people'),
      title: Text(s.blockedTitle),
      content: SizedBox(
        width: 480,
        child: SingleChildScrollView(
          child: ListenableBuilder(
            listenable: controller,
            builder: (context, _) {
              final some = [for (final a in controller.shown) if (a.blocked.isNotEmpty) a];
              return Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                mainAxisSize: MainAxisSize.min,
                children: [
                  if (some.isEmpty) Text(s.blockedNone),
                  for (final a in some) ...[
                    if (controller.several)
                      Padding(padding: const EdgeInsets.symmetric(vertical: 8), child: AccountTag(controller: controller, account: a.account)),
                    BlockedSettings(controller: controller, state: a),
                  ],
                ],
              );
            },
          ),
        ),
      ),
      actions: [TextButton(onPressed: () => Navigator.pop(context), child: Text(s.blockedClose))],
    );
  },
);

/// The people the chosen account blocked: unblock one, or delete the messages kept of the conversation left.
class BlockedSettings extends StatelessWidget {
  const BlockedSettings({super.key, required this.controller, required this.state});
  final Controller controller;
  final AppState state;

  Future<void> _deleteMessages(BuildContext context, BlockedView b) async {
    final s = Strings.of(context);
    if (!await confirm(context, s.conversationDeleteConfirm, s.deleteAction)) return;
    for (final group in b.conversations) {
      await controller.deleteConversation(state.own(group));
    }
  }

  @override
  Widget build(BuildContext context) {
    final s = Strings.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Text(state.blocked.isEmpty ? s.blockedNone : s.blockedIntro),
        for (final b in state.blocked.reversed)
          ListTile(
            key: Key('blocked-${b.identity}'),
            contentPadding: EdgeInsets.zero,
            leading: Avatar(controller: controller, did: b.identity, name: state.names[b.identity] ?? b.name),
            title: Text(state.nameOf(b.identity, offered: b.name), maxLines: 1, overflow: TextOverflow.ellipsis),
            subtitle: Text(
              s.blockedSince(MaterialLocalizations.of(context).formatMediumDate(shownTime(b.since))),
            ),
            trailing: Wrap(
              crossAxisAlignment: WrapCrossAlignment.center,
              children: [
                TextButton(
                  key: Key('unblock-${b.identity}'),
                  onPressed: () => unblockIdentity(context, controller, state.account, b.identity, offered: b.name),
                  child: Text(s.unblockAction),
                ),
                if (b.conversations.isNotEmpty)
                  IconButton(
                    key: Key('blocked-delete-${b.identity}'),
                    tooltip: s.conversationDelete,
                    icon: const Icon(Icons.delete_outline),
                    onPressed: () => _deleteMessages(context, b),
                  ),
              ],
            ),
          ),
      ],
    );
  }
}
