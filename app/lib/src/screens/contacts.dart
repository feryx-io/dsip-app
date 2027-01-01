import 'package:flutter/material.dart';

import '../../l10n/app_localizations.dart';
import '../client/models.dart';
import '../controller.dart';
import 'accounts.dart';
import 'address.dart';
import 'avatar.dart';
import 'block.dart';
import 'confirm.dart';
import 'form_dialog.dart';
import 'invite.dart';
import 'name_dialog.dart';
import 'presence.dart';

/// Contacts: the identities the user gave names to (`set_name`), the app's own address book, kept on this device only.
/// Whoever accepts the user's introduction, and whoever the user accepts, is added. From here, call or message one,
/// rename it, copy its identity, or delete it. A row says who and, when followed, their presence; pressed, it opens to
/// the identity and what they sent of themselves.
class ContactsScreen extends StatefulWidget {
  const ContactsScreen({super.key, required this.controller});
  final Controller controller;

  @override
  State<ContactsScreen> createState() => _ContactsScreenState();
}

class _ContactsScreenState extends State<ContactsScreen> {
  Controller get controller => widget.controller;

  /// The contact whose details are open, as their account's.
  String? _open;

  Future<void> _add(BuildContext context) async {
    final s = Strings.of(context);
    final v = await showDialog<List<String>>(
      context: context,
      builder: (_) => FormDialog(
        title: s.contactAddTitle,
        fields: [s.introduceTo, s.nameField],
        hints: [s.introduceToHint],
        action: s.nameSave,
        accounts: controller,
        scanPrefix: inviteScanPrefix,
        scanLabel: s.inviteScan,
        onScan: (code) {
          final who = parseInvite(code);
          return [who?.did, who?.name];
        },
      ),
    );
    if (v == null) return;
    await controller.run({'command': 'set_name', 'identity': identityIn(v[0]), 'name': v[1]}, account: controller.from);
  }

  Future<void> _message(BuildContext context, AppState state, String did, String name) async {
    final s = Strings.of(context);
    final v = await showDialog<List<String>>(
      context: context,
      builder: (_) => FormDialog(title: s.contactMessageTitle(name), fields: [s.messageHint], action: s.send, lines: 3, accounts: controller, account: state.account),
    );
    if (v == null) return;
    final r = await controller.run({'command': 'message', 'to': did, 'text': v[0]}, account: state.account);
    if (r['response'] == 'conversation') controller.showConversation(r['conversation'] as String);
  }

  Future<void> _call(AppState state, String did, {bool video = false}) async {
    final r = await placeCall(context, controller, did, video: video, account: state.account);
    if (r['response'] == 'call') controller.showTab(Tabs.calls);
  }

  Future<void> _delete(BuildContext context, AppState state, String did, String name) async {
    final s = Strings.of(context);
    if (!await confirm(context, s.contactDeleteConfirm(name), s.deleteAction)) return;
    await controller.run({'command': 'set_name', 'identity': did}, account: state.account);
    // the picture is the person's, on this device: it stays while another account has them as a contact
    if (controller.running.any((a) => a.account != state.account && a.names.containsKey(did))) return;
    await controller.setPicture(did, null);
  }

  /// Share this contact of [state]'s account with another of it: sent in the conversation with them, where they can introduce themselves to it.
  Future<void> _share(BuildContext context, AppState state, String did, String name) async {
    final s = Strings.of(context);
    final others = state.names.entries.where((e) => e.key != did && !state.blocks(e.key)).toList()
      ..sort((a, b) => a.value.toLowerCase().compareTo(b.value.toLowerCase()));
    final to = await showDialog<String>(
      context: context,
      builder: (context) => SimpleDialog(
        title: Text(s.contactShareTitle(name)),
        children: [
          for (final MapEntry(key: other, value: otherName) in others)
            SimpleDialogOption(
              key: Key('contact-share-to-$other'),
              onPressed: () => Navigator.pop(context, other),
              child: Row(
                children: [
                  Avatar(controller: controller, did: other, name: otherName, cardPicture: state.cards[other]?.picture, radius: 16),
                  const SizedBox(width: 12),
                  Flexible(child: Text(otherName, maxLines: 1, overflow: TextOverflow.ellipsis)),
                ],
              ),
            ),
        ],
      ),
    );
    if (to == null) return;
    final r = await controller.run({'command': 'share_contact', 'to': to, 'identity': did, 'name': name}, account: state.account);
    if (r['response'] == 'conversation') controller.showConversation(r['conversation'] as String);
  }

  Future<void> _picture(String did) async {
    final bytes = await pickPicture();
    if (bytes != null) await controller.setPicture(did, bytes);
  }

  /// [text], with the account it is of when there are several.
  Widget _withTag(AppState state, Widget text) => !controller.several
      ? text
      : Wrap(spacing: 10, children: [AccountTag(controller: controller, account: state.account), text]);

  @override
  Widget build(BuildContext context) {
    final s = Strings.of(context);
    // someone two accounts know is two contacts: nothing proves to the app that they are to be one
    final contacts = [for (final a in controller.shown) for (final e in a.names.entries) if (!a.blocks(e.key)) (a, e.key, e.value)]
      ..sort((a, b) => a.$3.toLowerCase().compareTo(b.$3.toLowerCase()));
    final following = {
      for (final a in controller.shown) a.account: {for (final p in a.presence.following) p.identity: p.state},
    };
    return ListView(
      padding: const EdgeInsets.all(16),
      children: [
        AccountFilter(controller: controller),
        Align(
          alignment: AlignmentDirectional.centerStart,
          child: Wrap(
            spacing: 8,
            runSpacing: 8,
            children: [
              FilledButton.tonalIcon(
                key: const Key('contact-add'),
                onPressed: () => _add(context),
                icon: const Icon(Icons.person_add_outlined),
                label: Text(s.contactAdd),
              ),
              if (controller.shown.any((a) => a.blocked.isNotEmpty))
                TextButton.icon(
                  key: const Key('contacts-blocked'),
                  onPressed: () => showBlocked(context, controller),
                  icon: const Icon(Icons.block),
                  label: Text(s.blockedTitle),
                ),
            ],
          ),
        ),
        const SizedBox(height: 8),
        if (contacts.isEmpty) Padding(padding: const EdgeInsets.all(24), child: Text(s.contactsNone)),
        for (final (state, did, name) in contacts) ...[
          Semantics(
            expanded: _open == state.own(did),
            child: ListTile(
            key: Key('contact-${state.own(did)}'),
            contentPadding: EdgeInsets.zero,
            onTap: () => setState(() => _open = _open == state.own(did) ? null : state.own(did)),
            // their picture or initials; their presence, when followed, on its corner
            leading: Stack(
              clipBehavior: Clip.none,
              children: [
                Avatar(controller: controller, did: did, name: name, cardPicture: state.cards[did]?.picture, claimBeside: true),
                if (following[state.account]!.containsKey(did))
                  PositionedDirectional(
                    end: -2,
                    bottom: -2,
                    child: DecoratedBox(
                      decoration: BoxDecoration(shape: BoxShape.circle, color: Theme.of(context).colorScheme.surface),
                      child: PresenceDot(following[state.account]![did]),
                    ),
                  ),
              ],
            ),
            title: Text(name, maxLines: 1, overflow: TextOverflow.ellipsis),
            // their presence when followed; the identity and their card are in the details
            // and, with several accounts, whose contact it is
            subtitle: following[state.account]![did] == null
                ? (controller.several ? AccountTag(controller: controller, account: state.account) : null)
                : _withTag(state, Text(presenceLabel(s, following[state.account]![did], theirs: true), key: Key('contact-presence-${state.own(did)}'), maxLines: 1, overflow: TextOverflow.ellipsis)),
            trailing: Wrap(
              children: [
                IconButton(
                  key: Key('contact-call-${state.own(did)}'),
                  tooltip: s.contactCall,
                  icon: const Icon(Icons.call_outlined),
                  onPressed: () => _call(state, did),
                ),
                // audio or video; on a phone's width the video call is in the menu
                if (state.video && roomForVideoButton(context))
                  IconButton(
                    key: Key('contact-video-${state.own(did)}'),
                    tooltip: s.callVideoButton,
                    icon: const Icon(Icons.videocam_outlined),
                    onPressed: () => _call(state, did, video: true),
                  ),
                if (state.messaging.mailbox != null)
                  IconButton(
                    key: Key('contact-message-${state.own(did)}'),
                    tooltip: s.contactMessage,
                    icon: const Icon(Icons.chat_bubble_outline),
                    onPressed: () => _message(context, state, did, name),
                  ),
                PopupMenuButton<String>(
                  key: Key('contact-menu-${state.own(did)}'),
                  onSelected: (what) => switch (what) {
                    'rename' => editName(context, controller, state, did),
                    'copy' => copyAddress(context, did),
                    'share' => _share(context, state, did, name),
                    'video' => _call(state, did, video: true),
                    'picture' => _picture(did),
                    'no-picture' => controller.setPicture(did, null),
                    'block' => blockIdentity(context, controller, state, did),
                    _ => _delete(context, state, did, name),
                  },
                  itemBuilder: (context) => [
                    if (state.video && !roomForVideoButton(context))
                      PopupMenuItem(key: Key('contact-video-${state.own(did)}'), value: 'video', child: Text(s.callVideoButton)),
                    PopupMenuItem(value: 'rename', child: Text(s.contactRename)),
                    PopupMenuItem(key: Key('contact-picture-${state.own(did)}'), value: 'picture', child: Text(s.contactPicture)),
                    if (controller.pictures.has(did))
                      PopupMenuItem(key: Key('contact-no-picture-${state.own(did)}'), value: 'no-picture', child: Text(s.contactPictureRemove)),
                    PopupMenuItem(key: Key('contact-copy-${state.own(did)}'), value: 'copy', child: Text(s.copyAddress)),
                    if (state.messaging.mailbox != null && state.names.length > 1)
                      PopupMenuItem(key: Key('contact-share-${state.own(did)}'), value: 'share', child: Text(s.contactShare)),
                    PopupMenuItem(key: Key('contact-block-${state.own(did)}'), value: 'block', child: Text(s.blockAction)),
                    PopupMenuItem(value: 'delete', child: Text(s.deleteAction)),
                  ],
                ),
              ],
            ),
            ),
          ),
          if (_open == state.own(did))
            Padding(
              key: Key('contact-details-${state.own(did)}'),
              padding: const EdgeInsetsDirectional.only(start: 56, bottom: 12),
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  // selectable, like the user's own on Me: to copy a part, or all of it with the menu's entry
                  SelectableText(did, key: Key('contact-address-${state.own(did)}'), style: Theme.of(context).textTheme.bodySmall),
                  // what they sent of themselves is their claim (core §19.4): said so, beside the identity
                  if (state.cards[did] != null)
                    Padding(
                      padding: const EdgeInsets.only(top: 4),
                      child: Text(cardClaim(s, state.cards[did]!), key: Key('contact-card-${state.own(did)}'), style: Theme.of(context).textTheme.bodySmall),
                    ),
                ],
              ),
            ),
        ],
      ],
    );
  }
}
