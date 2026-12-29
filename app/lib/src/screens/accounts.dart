import 'package:flutter/material.dart';

import '../../l10n/app_localizations.dart';
import '../accounts.dart';
import '../client/models.dart';
import '../controller.dart';
import '../theme.dart';
import 'first_run.dart';
import 'settings.dart' show BackupDialog;

/// Several accounts in one app: what tells them apart on the screens, which one the lists show or a call goes from,
/// and adding, naming, muting and removing them in the settings. With one account none of it shows, but the button
/// that adds a second.

/// An account's colour.
Color accountColour(BuildContext context, Controller controller, String id) {
  final colours = FeryxColors.of(context).accounts;
  return colours[(controller.accountOf(id)?.colour ?? 0) % colours.length];
}

class _Dot extends StatelessWidget {
  const _Dot(this.colour, {this.size = 10});
  final Color colour;
  final double size;

  @override
  Widget build(BuildContext context) => ExcludeSemantics(
    child: Container(width: size, height: size, decoration: BoxDecoration(shape: BoxShape.circle, color: colour)),
  );
}

/// Which account a row is of: its colour and its name (or [text], which says it). Put on a screen only when there are
/// several ([Controller.several]).
class AccountTag extends StatelessWidget {
  const AccountTag({super.key, required this.controller, required this.account, this.text});
  final Controller controller;
  final String account;
  final String? text;

  @override
  Widget build(BuildContext context) => Row(
    mainAxisSize: MainAxisSize.min,
    children: [
      _Dot(accountColour(context, controller, account), size: 8),
      const SizedBox(width: 6),
      Flexible(
        child: Text(
          text ?? controller.labelOf(account),
          maxLines: 1,
          overflow: TextOverflow.ellipsis,
          style: Theme.of(context).textTheme.bodySmall?.copyWith(color: Theme.of(context).colorScheme.onSurfaceVariant),
        ),
      ),
    ],
  );
}

/// The accounts in a row, one of them chosen; with [all], every one of them may be.
class _AccountChips extends StatelessWidget {
  const _AccountChips({required this.controller, required this.name, required this.selected, required this.onSelected, this.all = false});
  final Controller controller;

  /// What its chips' keys begin with.
  final String name;
  final String? selected;
  final void Function(String? id) onSelected;
  final bool all;

  @override
  Widget build(BuildContext context) {
    final s = Strings.of(context);
    Widget chip(String? id, String label, {Widget? avatar}) => Padding(
      padding: const EdgeInsetsDirectional.only(end: 8),
      child: ChoiceChip(
        key: Key('$name-${id ?? 'all'}'),
        avatar: avatar,
        showCheckmark: false,
        label: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 140),
          child: Text(label, maxLines: 1, overflow: TextOverflow.ellipsis),
        ),
        selected: selected == id,
        onSelected: (_) => onSelected(id),
      ),
    );
    return SingleChildScrollView(
      key: Key('$name-bar'),
      scrollDirection: Axis.horizontal,
      child: Row(
        children: [
          if (all) chip(null, s.accountFilterAll),
          for (final a in controller.accounts)
            chip(
              a.id,
              controller.labelOf(a.id),
              avatar: controller.failed.containsKey(a.id)
                  ? Icon(Icons.error_outline, size: 16, color: Theme.of(context).colorScheme.error)
                  : Center(child: _Dot(accountColour(context, controller, a.id))),
            ),
        ],
      ),
    );
  }
}

/// The filter at the top of a list, and under it the accounts of the list that did not start.
class AccountFilter extends StatelessWidget {
  const AccountFilter({super.key, required this.controller, this.padding = const EdgeInsets.only(bottom: 12)});
  final Controller controller;
  final EdgeInsets padding;

  @override
  Widget build(BuildContext context) {
    final c = controller;
    if (!c.several) return const SizedBox.shrink();
    return Padding(
      padding: padding,
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          _AccountChips(controller: c, name: 'filter', selected: c.filter, onSelected: c.setFilter, all: true),
          for (final a in c.accounts)
            if (c.failed.containsKey(a.id) && (c.filter == null || c.filter == a.id)) AccountDown(controller: c, account: a.id),
        ],
      ),
    );
  }
}

/// The account a screen that is about one identity is of, to choose.
class AccountChooser extends StatelessWidget {
  const AccountChooser({super.key, required this.controller});
  final Controller controller;

  @override
  Widget build(BuildContext context) => !controller.several
      ? const SizedBox.shrink()
      : Padding(
          padding: const EdgeInsets.only(bottom: 12),
          child: _AccountChips(
            controller: controller,
            name: 'chosen',
            selected: controller.chosen,
            onSelected: (id) => controller.setChosen(id!),
          ),
        );
}

/// An account that did not start, and why; it is tried again by itself, and when asked.
class AccountDown extends StatelessWidget {
  const AccountDown({super.key, required this.controller, required this.account});
  final Controller controller;
  final String account;

  @override
  Widget build(BuildContext context) {
    final s = Strings.of(context);
    return ListTile(
      key: Key('account-down-$account'),
      contentPadding: EdgeInsets.zero,
      leading: Icon(Icons.error_outline, color: Theme.of(context).colorScheme.error),
      title: Text(s.accountFailed(controller.labelOf(account), accountWhy(s, controller.failed[account] ?? '')), maxLines: 4, overflow: TextOverflow.ellipsis),
      titleTextStyle: Theme.of(context).textTheme.bodySmall,
      trailing: TextButton(key: Key('account-retry-$account'), onPressed: controller.retryAccounts, child: Text(s.startFailedRetry)),
    );
  }
}

/// Why an account did not start, in words where there are some.
String accountWhy(Strings s, String why) => why.contains('delegation-revoked') ? s.deviceRemovedHere : why;

/// The account something new goes from, shown and changed where it is used: the one used last is offered, and until one
/// was ever picked, none is.
class AccountFrom extends StatelessWidget {
  const AccountFrom({super.key, required this.controller});
  final Controller controller;

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: controller,
    builder: (context, _) {
      final s = Strings.of(context);
      final from = controller.from;
      return Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Text(s.accountFrom, style: Theme.of(context).textTheme.bodySmall),
          const SizedBox(width: 8),
          Flexible(
            child: PopupMenuButton<String>(
              key: const Key('from'),
              tooltip: s.accountFromChoose,
              onSelected: controller.setFrom,
              itemBuilder: (_) => [
                for (final a in controller.running)
                  PopupMenuItem(
                    key: Key('from-${a.account}'),
                    value: a.account,
                    child: AccountTag(controller: controller, account: a.account),
                  ),
              ],
              child: ConstrainedBox(
                constraints: const BoxConstraints(minHeight: 48),
                child: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Flexible(
                      child: from == null
                          ? Text(s.accountFromChoose, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(color: Theme.of(context).colorScheme.primary))
                          : AccountTag(controller: controller, account: from),
                    ),
                    const Icon(Icons.arrow_drop_down),
                  ],
                ),
              ),
            ),
          ),
        ],
      );
    },
  );
}

/// The accounts in the settings: each to name, colour, mute and remove, and the way to add one.
class AccountsSettings extends StatelessWidget {
  const AccountsSettings({super.key, required this.controller});
  final Controller controller;

  @override
  Widget build(BuildContext context) {
    final s = Strings.of(context);
    final c = controller;
    final full = c.accounts.length >= maxAccounts;
    final small = Theme.of(context).textTheme.bodySmall;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        if (!c.several)
          Text(s.accountsIntro)
        else
          for (final a in c.accounts)
            ListTile(
              key: Key('account-${a.id}'),
              contentPadding: EdgeInsets.zero,
              leading: _Dot(accountColour(context, c, a.id), size: 16),
              title: Text(c.labelOf(a.id), maxLines: 1, overflow: TextOverflow.ellipsis),
              subtitle: c.failed[a.id] == null
                  ? Text(
                      [if (a.muted) s.accountMuted, shortDid(c.stateOf(a.id)?.me.identity ?? '')].join(' · '),
                      maxLines: 1,
                      overflow: TextOverflow.ellipsis,
                    )
                  : Text(
                      s.accountFailed(c.labelOf(a.id), accountWhy(s, c.failed[a.id]!)),
                      key: Key('account-failed-${a.id}'),
                      style: small?.copyWith(color: Theme.of(context).colorScheme.error),
                    ),
              trailing: Wrap(
                children: [
                  IconButton(
                    key: Key('account-mute-${a.id}'),
                    tooltip: s.accountMute,
                    isSelected: a.muted,
                    icon: const Icon(Icons.notifications_outlined),
                    selectedIcon: const Icon(Icons.notifications_off_outlined),
                    onPressed: () => c.labelAccount(a.id, muted: !a.muted),
                  ),
                  PopupMenuButton<String>(
                    key: Key('account-menu-${a.id}'),
                    onSelected: (what) => showDialog<void>(
                      context: context,
                      builder: (_) => what == 'change'
                          ? AccountDialog(controller: c, account: a.id)
                          : RemoveAccountDialog(controller: c, account: a.id),
                    ),
                    itemBuilder: (_) => [
                      PopupMenuItem(value: 'change', child: Text(s.accountChange)),
                      PopupMenuItem(key: Key('account-remove-${a.id}'), value: 'remove', enabled: c.canChangeAccounts, child: Text(s.accountRemove)),
                    ],
                  ),
                ],
              ),
            ),
        const SizedBox(height: 8),
        OutlinedButton.icon(
          key: const Key('account-add'),
          icon: const Icon(Icons.add),
          label: Text(s.accountAdd),
          onPressed: full || !c.canChangeAccounts
              ? null
              : () => Navigator.of(context).push(MaterialPageRoute<void>(builder: (_) => FirstRun(controller: c, adding: newAccountId()))),
        ),
        if (full)
          Padding(padding: const EdgeInsets.only(top: 4), child: Text(s.accountsFull(maxAccounts), style: small))
        else if (c.inCall)
          Padding(padding: const EdgeInsets.only(top: 4), child: Text(s.accountsInCall, style: small)),
        if (c.several) ...[const SizedBox(height: 12), Text(s.accountsPrivacy, style: small)],
      ],
    );
  }
}

/// What an account is called, and its colour.
class AccountDialog extends StatefulWidget {
  const AccountDialog({super.key, required this.controller, required this.account});
  final Controller controller;
  final String account;

  @override
  State<AccountDialog> createState() => _AccountDialogState();
}

class _AccountDialogState extends State<AccountDialog> {
  late final _label = TextEditingController(text: widget.controller.labelOf(widget.account));
  late int _colour = widget.controller.accountOf(widget.account)?.colour ?? 0;

  @override
  void dispose() {
    _label.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final s = Strings.of(context);
    final colours = FeryxColors.of(context).accounts;
    return AlertDialog(
      title: Text(s.accountChange),
      scrollable: true,
      content: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          TextField(
            key: const Key('account-label'),
            controller: _label,
            onChanged: (_) => setState(() {}),
            decoration: InputDecoration(labelText: s.accountLabel, helperText: s.accountLabelHint),
          ),
          const SizedBox(height: 16),
          Text(s.accountColour, style: Theme.of(context).textTheme.bodySmall),
          Wrap(
            children: [
              for (final (i, colour) in colours.indexed)
                IconButton(
                  key: Key('account-colour-$i'),
                  tooltip: s.accountColourNumber(i + 1),
                  isSelected: _colour == i,
                  icon: Icon(Icons.circle, color: colour),
                  selectedIcon: Icon(Icons.check_circle, color: colour),
                  onPressed: () => setState(() => _colour = i),
                ),
            ],
          ),
        ],
      ),
      actions: [
        TextButton(onPressed: () => Navigator.pop(context), child: Text(s.cancel)),
        FilledButton(
          key: const Key('account-save'),
          onPressed: _label.text.trim().isEmpty
              ? null
              : () {
                  widget.controller.labelAccount(widget.account, label: _label.text.trim(), colour: _colour);
                  Navigator.pop(context);
                },
          child: Text(s.nameSave),
        ),
      ],
    );
  }
}

/// Before an account is removed: what is lost, the backup of its identity, and whether its folder goes too.
class RemoveAccountDialog extends StatefulWidget {
  const RemoveAccountDialog({super.key, required this.controller, required this.account});
  final Controller controller;
  final String account;

  @override
  State<RemoveAccountDialog> createState() => _RemoveAccountDialogState();
}

class _RemoveAccountDialogState extends State<RemoveAccountDialog> {
  bool _delete = false;

  @override
  Widget build(BuildContext context) {
    final s = Strings.of(context);
    final c = widget.controller;
    final settings = c.accountOf(widget.account)?.settings ?? const {};
    final folder = settings['identity'] as String? ?? '';
    // on a device that joined the identity, its key is elsewhere: there is nothing here to back up
    final holdsKey = c.stateOf(widget.account)?.me.holdsKey ?? true;
    return AlertDialog(
      title: Text(s.accountRemoveTitle(c.labelOf(widget.account))),
      scrollable: true,
      content: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text(s.accountRemoveBody),
          const SizedBox(height: 12),
          Text(holdsKey ? s.accountRemoveBackup : s.accountRemoveElsewhere),
          if (holdsKey)
            TextButton.icon(
              key: const Key('account-backup'),
              icon: const Icon(Icons.key_outlined),
              label: Text(s.accountBackUpFirst),
              onPressed: () => showDialog<void>(context: context, builder: (_) => BackupDialog(controller: c, settings: settings)),
            ),
          const SizedBox(height: 12),
          if (c.canDeleteFolder(widget.account))
            CheckboxListTile(
              key: const Key('account-delete'),
              contentPadding: EdgeInsets.zero,
              controlAffinity: ListTileControlAffinity.leading,
              title: Text(s.accountRemoveDelete),
              subtitle: Text(s.accountRemoveKept(folder)),
              value: _delete,
              onChanged: (v) => setState(() => _delete = v ?? false),
            )
          else
            Text(s.accountRemoveUntouched(folder), style: Theme.of(context).textTheme.bodySmall),
        ],
      ),
      actions: [
        TextButton(onPressed: () => Navigator.pop(context), child: Text(s.cancel)),
        FilledButton(
          key: const Key('account-remove-sure'),
          style: FilledButton.styleFrom(
            backgroundColor: Theme.of(context).colorScheme.error,
            foregroundColor: Theme.of(context).colorScheme.onError,
          ),
          onPressed: () {
            Navigator.pop(context);
            c.removeAccount(widget.account, delete: _delete);
          },
          child: Text(s.accountRemove),
        ),
      ],
    );
  }
}
