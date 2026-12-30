import 'package:flutter/material.dart';

import '../../l10n/app_localizations.dart';
import '../client/models.dart';
import '../controller.dart';
import '../theme.dart';
import 'accounts.dart';
import 'form_dialog.dart';
import 'name_dialog.dart';

/// Automatic, in the menu: no record (the relay says available while the app is bound); `set_presence` without a state.
const automatic = '';

/// The presence states this device may publish, in the order offered: `dsip-app`'s `PRESENCE_STATES`, the
/// `dsip-presence-state` registry, after [automatic].
const presenceStates = [automatic, 'available', 'busy', 'away', 'dnd', 'offline'];

/// Presence: the state this device publishes, and the identities followed. Following shows once their relay admits
/// us (they must have accepted us); stopping sharing withdraws every grant we gave them.
class PresenceScreen extends StatelessWidget {
  const PresenceScreen({super.key, required this.controller, required this.state});
  final Controller controller;
  final AppState state;

  Future<void> _follow(BuildContext context) async {
    final s = Strings.of(context);
    final v = await showDialog<List<String>>(
      context: context,
      builder: (_) => FormDialog(title: s.presenceFollow, fields: [s.introduceTo], hints: [s.presenceFollowHint], accounts: controller, account: state.account),
    );
    if (v != null) await controller.run({'command': 'watch_presence', 'identity': v[0]}, account: state.account);
  }

  Future<void> _stopSharing(BuildContext context, String identity) async {
    final s = Strings.of(context);
    final yes = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        title: Text(s.presenceStopSharing),
        content: Text(s.presenceStopSharingConfirm(state.nameOf(identity))),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context, false), child: Text(s.cancel)),
          FilledButton(onPressed: () => Navigator.pop(context, true), child: Text(s.presenceStopSharing)),
        ],
      ),
    );
    if (yes != true) return;
    final r = await controller.run({'command': 'revoke_grants', 'identity': identity}, account: state.account);
    if (r['response'] == 'revoked' && context.mounted) {
      ScaffoldMessenger.of(context)
          .showSnackBar(SnackBar(content: Text(s.presenceRevoked(r['count'] as int, state.nameOf(identity)))));
    }
  }

  /// Give back what "stop sharing" withdrew: no one introduces themselves again.
  Future<void> _shareAgain(BuildContext context, String identity) async {
    final s = Strings.of(context);
    final r = await controller.run({'command': 'share_again', 'identity': identity}, account: state.account);
    if (!context.mounted) return;
    final who = state.nameOf(identity);
    ScaffoldMessenger.of(context)
      ..hideCurrentSnackBar()
      ..showSnackBar(
        SnackBar(content: Text(r['response'] == 'ok' ? s.presenceSharedAgain(who) : s.presenceShareAgainFailed(who))),
      );
  }

  @override
  Widget build(BuildContext context) {
    final s = Strings.of(context);
    final p = state.presence;
    final account = state.account;
    return ListView(
      padding: const EdgeInsets.all(16),
      children: [
        AccountChooser(controller: controller),
        Text(s.presenceMine, style: Theme.of(context).textTheme.titleMedium),
        const SizedBox(height: 8),
        Align(
          alignment: Alignment.centerLeft,
          child: DropdownMenu<String>(
            // another account's presence is another menu
            key: Key(state.own('my-presence')),
            initialSelection: p.mine ?? automatic,
            width: 280,
            onSelected: (v) {
              final state = v == automatic ? null : v;
              if (v != null && state != p.mine) controller.run({'command': 'set_presence', 'state': ?state}, account: account);
            },
            dropdownMenuEntries: [
              for (final v in presenceStates)
                DropdownMenuEntry(
                  value: v,
                  label: presenceLabel(s, v == automatic ? null : v),
                  leadingIcon: PresenceDot(v == automatic ? 'available' : v),
                ),
            ],
          ),
        ),
        Padding(padding: const EdgeInsets.symmetric(vertical: 8), child: Text(presenceExplained(s, p.mine))),
        const Divider(height: 32),
        Row(
          children: [
            Expanded(child: Text(s.presenceFollowing, style: Theme.of(context).textTheme.titleMedium)),
            FilledButton.tonalIcon(
              onPressed: () => _follow(context),
              icon: const Icon(Icons.person_add_outlined),
              label: Text(s.presenceFollow),
            ),
          ],
        ),
        if (p.following.isEmpty)
          Padding(padding: const EdgeInsets.symmetric(vertical: 16), child: Text(s.presenceNone)),
        for (final f in p.following)
          ListTile(
            key: Key('following-${f.identity}'),
            leading: PresenceDot(f.state),
            title: Text(state.nameOf(f.identity)),
            subtitle: Text([
              if (state.named(f.identity)) shortDid(f.identity),
              _followed(s, f),
              if (!p.sharing.contains(f.identity)) s.presenceNotShared,
            ].join(' · ')),
            trailing: PopupMenuButton<String>(
              tooltip: s.presenceMore,
              onSelected: (v) => switch (v) {
                'unwatch' => controller.run({'command': 'unwatch_presence', 'identity': f.identity}, account: account),
                'name' => editName(context, controller, state, f.identity),
                'again' => _shareAgain(context, f.identity),
                _ => _stopSharing(context, f.identity),
              },
              itemBuilder: (_) => [
                PopupMenuItem(value: 'name', child: Text(s.nameAction)),
                PopupMenuItem(value: 'unwatch', child: Text(s.presenceUnfollow)),
                if (p.sharing.contains(f.identity)) PopupMenuItem(value: 'revoke', child: Text(s.presenceStopSharing)),
                if (p.again.contains(f.identity)) PopupMenuItem(value: 'again', child: Text(s.presenceShareAgain)),
              ],
            ),
          ),
      ],
    );
  }

  /// What is known of a followed identity: its state (and the raw token, if unregistered), where it comes from, and
  /// how many of its devices are sealed to us.
  static String _followed(Strings s, PresenceView f) {
    if (f.state == null) return s.presenceWaiting;
    return [
      f.token == null ? presenceLabel(s, f.state, theirs: true) : '${presenceLabel(s, f.state, theirs: true)} (${f.token})',
      if (f.source == 'assertion') s.presenceByRelay,
      if (f.unreadable > 0) s.presenceSealed(f.unreadable),
    ].join(' · ');
  }
}

/// A presence state's name. [theirs]: as shown of someone else, whose `offline` is all we know: "Invisible" is the
/// name of our own choice, and on the wire it is `offline`, so it cannot be told from being away from the network.
String presenceLabel(Strings s, String? state, {bool theirs = false}) => switch (state) {
  null => s.presenceAutomatic,
  'available' => s.presenceAvailable,
  'busy' => s.presenceBusy,
  'away' => s.presenceAway,
  'dnd' => s.presenceDnd,
  'offline' => theirs ? s.presenceOfflineTheirs : s.presenceOffline,
  'reachable' => s.presenceReachable,
  final other => other,
};

/// What publishing [mine] shows others.
String presenceExplained(Strings s, String? mine) => switch (mine) {
  null => s.presenceAutomaticExplained,
  'offline' => s.presenceOfflineExplained,
  _ => s.presenceSetExplained,
};

/// A presence state as a coloured dot; hollow when unknown.
class PresenceDot extends StatelessWidget {
  const PresenceDot(this.state, {super.key, this.size = 16});
  final String? state;
  final double size;

  @override
  Widget build(BuildContext context) {
    final color = switch (state) {
      'available' => FeryxColors.of(context).online,
      'busy' || 'dnd' => FeryxColors.of(context).busy,
      'away' => FeryxColors.of(context).away,
      'reachable' => FeryxColors.of(context).online,
      _ => Theme.of(context).colorScheme.outline,
    };
    return Icon(
      // reachable: their app is closed, and a call still rings: available's colour, half full
      state == 'reachable' ? Icons.contrast : state == null || state == 'offline' ? Icons.circle_outlined : Icons.circle,
      color: color,
      size: size,
      semanticLabel: state,
    );
  }
}
