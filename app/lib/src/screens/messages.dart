import 'package:flutter/material.dart';
import 'package:flutter/semantics.dart';

import '../../l10n/app_localizations.dart';
import '../client/models.dart';
import '../controller.dart';
import '../theme.dart';
import '../when.dart';
import 'accounts.dart';
import 'address.dart';
import 'attachments.dart';
import 'avatar.dart';
import 'block.dart';
import 'confirm.dart';
import 'form_dialog.dart';
import 'invite.dart';
import 'name_dialog.dart';
import 'presence.dart';
import 'voice.dart';

/// The longest voice message recorded, seconds.
const voiceMaxS = 300;

/// Messages: the requests to answer, the introductions sent, the conversations, and the one open; first contact
/// (introduce yourself), a new message to someone who accepted you, a new group. A message, or a conversation, is
/// deleted on this device from its long press (a right click on a desktop).
class MessagesScreen extends StatefulWidget {
  const MessagesScreen({super.key, required this.controller});
  final Controller controller;

  @override
  State<MessagesScreen> createState() => _MessagesScreenState();
}

class _MessagesScreenState extends State<MessagesScreen> {
  String? _open;

  /// Whom the conversation open is with, and as which account. The chat with someone moves to another conversation when one
  /// of the two blocked the other and writes again later: it stays open.
  (String, String)? _with;

  /// Someone to write to who has no conversation with this one yet (an introduction just accepted): the
  /// account that writes, and their identity.
  (String, String)? _draft;

  Controller get c => widget.controller;

  Future<void> _select(String group) async {
    setState(() {
      _open = group;
      _draft = null;
    });
    await c.openThread(group);
  }

  /// [account]'s direct conversation with [peer], if there is one they have not left.
  ConversationView? _directWith(String account, String peer) {
    final a = c.stateOf(account);
    return a?.messaging.conversations.where((x) => x.kind != 'group' && _peer(x, a.me.identity) == peer && x.members.contains(peer)).firstOrNull;
  }

  /// Go to [account]'s conversation with [peer], an introduction between you accepted: the one there is, or a new one, made
  /// by the first message; its introduction ([text], [theirs] or this one's) on top.
  Future<void> _startWith(String account, String peer, String? text, {required bool theirs}) async {
    if (text != null && text.isNotEmpty) c.introductions[(account, peer)] = (text: text, theirs: theirs);
    final existing = _directWith(account, peer);
    if (existing != null) return _select(existing.group);
    setState(() {
      _open = null;
      _draft = (account, peer);
    });
  }

  Future<void> _accept(AppState a, RequestView r) async {
    final response = await c.run({'command': 'accept_request', 'id': r.id}, account: a.account);
    if (response['response'] == 'ok' && mounted) await _startWith(a.account, r.from, r.purpose, theirs: true);
  }

  @override
  void dispose() {
    c.visibleConversation = null;
    super.dispose();
  }

  @override
  void initState() {
    super.initState();
    _takeRequested();
  }

  @override
  void didUpdateWidget(MessagesScreen old) {
    super.didUpdateWidget(old);
    _takeRequested();
  }

  /// Open the conversation another screen asked for.
  void _takeRequested() {
    final group = c.openRequested;
    if (group == null) return;
    c.openRequested = null;
    _open = group;
    WidgetsBinding.instance.addPostFrameCallback((_) => c.openThread(group));
  }

  Future<void> _deleteConversation(ConversationView x) async {
    final s = Strings.of(context);
    final question = x.kind == 'group' ? s.groupDeleteConfirm : s.conversationDeleteConfirm;
    if (!await confirm(context, question, s.deleteAction)) return;
    if (await c.deleteConversation(x.group) && mounted && _open == x.group) setState(() => _open = null);
  }

  Future<void> _block(AppState a, ConversationView x) async {
    if (await blockIdentity(context, c, a, _peer(x, a.me.identity)!) && mounted && _open == x.group) setState(() => _open = null);
  }

  Future<void> _introduce() => introduce(context, c);

  Future<void> _newMessage() async {
    final s = Strings.of(context);
    final v = await showDialog<List<String>>(
      context: context,
      builder: (_) => FormDialog(title: s.actionNewMessage, fields: [s.newMessageTo, s.messageHint], action: s.send, accounts: c),
    );
    if (v == null) return;
    final r = await c.run({'command': 'message', 'to': identityIn(v[0]), 'text': v[1]}, account: c.from);
    if (r['response'] == 'conversation') await _select(r['conversation'] as String);
  }

  Future<void> _newGroup() async {
    final s = Strings.of(context);
    final v = await showDialog<List<String>>(
      context: context,
      builder: (_) => FormDialog(title: s.actionNewGroup, fields: [s.newGroupMembers], hints: [s.newGroupHint], lines: 4, accounts: c),
    );
    if (v == null) return;
    final members = v[0].split(RegExp(r'\s+')).where((m) => m.isNotEmpty).toList();
    final r = await c.run({'command': 'create_group', 'members': members}, account: c.from);
    if (r['response'] == 'conversation') await _select(r['conversation'] as String);
  }

  @override
  Widget build(BuildContext context) {
    final s = Strings.of(context);
    // the accounts the list is of that have a mailbox: without one there are no messages
    final shown = [for (final a in c.shown) if (a.messaging.mailbox != null) a];
    if (shown.isEmpty && !c.several) return Center(child: Padding(padding: const EdgeInsets.all(24), child: Text(s.messagingOff)));
    // the conversation open stays, whichever account the list is of
    var found = c.conversation(_open);
    if (_open != null && found == null) {
      if (_with case (final account, final peer)) {
        final a = c.stateOf(account);
        final moved = a?.messaging.conversations.where((x) => _peer(x, a.me.identity) == peer).firstOrNull;
        if (moved != null) {
          _open = moved.group;
          found = (a!, moved);
          WidgetsBinding.instance.addPostFrameCallback((_) => c.openThread(moved.group));
        }
      }
    }
    if (found case (final a, final x)) _with = switch (_peer(x, a.me.identity)) { final peer? => (a.account, peer), null => null };
    final open = found?.$2;
    // one account of several is said to be the one a banner is about
    String about(AppState a, String text) => c.several ? '${c.labelOf(a.account)}: $text' : text;
    // the draft's conversation made (by either side): it, from now on
    if (_draft case (final account, final peer) when _directWith(account, peer) != null) {
      final group = _directWith(account, peer)!.group;
      WidgetsBinding.instance.addPostFrameCallback((_) => mounted ? _select(group) : null);
    }
    // no alert for a message in the conversation being read
    c.visibleConversation = open?.group;
    if ((open?.unread ?? 0) > 0) WidgetsBinding.instance.addPostFrameCallback((_) => c.readShown());
    final list = ListView(
            children: [
              AccountFilter(controller: c, padding: const EdgeInsets.fromLTRB(8, 8, 8, 0)),
              for (final a in shown) ...[
                if (a.messaging.deviceRemoved)
                  MaterialBanner(
                    key: Key(a.own('device-removed')),
                    leading: const Icon(Icons.block),
                    content: Text(about(a, s.deviceRemovedHere)),
                    actions: const [SizedBox.shrink()],
                  )
                else if (a.messaging.admission case final why?)
                  AdmissionBanner(key: ValueKey(a.own('admission-banner')), why: why, controller: c, state: a)
                else if (!a.messaging.connected)
                  MaterialBanner(content: Text(about(a, s.messagingOffline)), actions: const [SizedBox.shrink()]),
                if (a.messaging.deviceExpires case final at?)
                  MaterialBanner(
                    key: Key(a.own('device-expires')),
                    leading: const Icon(Icons.warning_amber_outlined),
                    content: Text(
                      about(
                        a,
                        at * 1000 <= DateTime.now().millisecondsSinceEpoch
                            ? s.deviceExpired
                            : s.deviceExpires(MaterialLocalizations.of(context).formatMediumDate(DateTime.fromMillisecondsSinceEpoch(at * 1000))),
                      ),
                    ),
                    actions: const [SizedBox.shrink()],
                  ),
              ],
              if (shown.isEmpty) Padding(padding: const EdgeInsets.all(16), child: Text(s.messagingOff)),
              Padding(
                padding: const EdgeInsets.all(8),
                child: Wrap(
                  spacing: 8,
                  runSpacing: 8,
                  children: [
                    FilledButton.tonalIcon(onPressed: _introduce, icon: const Icon(Icons.waving_hand_outlined), label: Text(s.actionIntroduce)),
                    OutlinedButton.icon(onPressed: _newMessage, icon: const Icon(Icons.edit_outlined), label: Text(s.actionNewMessage)),
                    OutlinedButton.icon(onPressed: _newGroup, icon: const Icon(Icons.group_add_outlined), label: Text(s.actionNewGroup)),
                  ],
                ),
              ),
              if (shown.any((a) => a.messaging.requests.isNotEmpty)) ...[
                _Heading(s.requestsTitle),
                for (final (a, r) in [for (final a in shown) for (final r in a.messaging.requests) (a, r)])
                  ListTile(
                    key: Key('request-${a.own(r.id)}'),
                    isThreeLine: r.purpose != null || r.card != null || c.several,
                    // the card they sent with it, shown here only (core §19.4), and said below to be unverified
                    leading: r.card == null
                        ? null
                        : Avatar(controller: c, did: r.from, name: r.card!.name ?? r.name, cardPicture: r.card!.picture, claimBeside: true),
                    title: Text(switch ((a.names[r.from], r.name)) {
                      (final String mine, _) => mine,
                      (null, final String offered) => s.requestFrom(offered),
                      _ => shortDid(r.from),
                    }),
                    // what they say, whole, and who they are, whole: the identity is what the user decides on
                    subtitle: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        // which of the user's identities they ask
                        if (c.several) AccountTag(controller: c, account: a.account, text: s.accountFor(c.labelOf(a.account))),
                        if (r.purpose != null) Text(r.purpose!, key: Key('request-purpose-${r.id}')),
                        SelectableText(r.from, style: Theme.of(context).textTheme.bodySmall),
                        if (r.card != null)
                          Text(
                            cardClaim(s, r.card!),
                            key: Key('request-card-${r.id}'),
                            style: Theme.of(context).textTheme.bodySmall,
                          ),
                        // under the words, not beside them: a third button there leaves the identity no room
                        TextButton.icon(
                          key: Key('request-block-${a.own(r.id)}'),
                          onPressed: () => blockIdentity(context, c, a, r.from, offered: r.name),
                          icon: const Icon(Icons.block, size: 18),
                          label: Text(s.blockAction),
                        ),
                      ],
                    ),
                    trailing: Wrap(
                      spacing: 4,
                      children: [
                        IconButton(
                          tooltip: s.requestAccept,
                          icon: const Icon(Icons.check),
                          onPressed: () => _accept(a, r),
                        ),
                        IconButton(
                          tooltip: s.requestDecline,
                          icon: const Icon(Icons.close),
                          onPressed: () => c.run({'command': 'decline_request', 'id': r.id}, account: a.account),
                        ),
                      ],
                    ),
                  ),
              ],
              _Heading(s.conversationsTitle),
              if (shown.every((a) => a.messaging.conversations.isEmpty)) Padding(padding: const EdgeInsets.all(16), child: Text(s.conversationsNone)),
              for (final (a, x) in _latestFirst(shown))
                ListTile(
                  key: Key('conversation-${x.group}'),
                  selected: x.group == _open,
                  // someone: their picture or initials, as on Contacts; a group: a group
                  leading: switch (_peer(x, a.me.identity)) {
                    final String peer => Avatar(
                      controller: c,
                      did: peer,
                      name: a.names[peer],
                      cardPicture: a.cards[peer]?.picture,
                    ),
                    null => Icon(x.kind == 'group' ? Icons.group_outlined : Icons.person_outline),
                  },
                  title: Text(
                    _title(s, x, a),
                    style: x.unread > 0 ? const TextStyle(fontWeight: FontWeight.bold) : null,
                  ),
                  // waiting here to be sent: the mailbox is out of reach
                  subtitle: switch ((c.several, x.pending > 0)) {
                    (false, false) => null,
                    (false, true) => Signal(icon: Icons.schedule_outlined, label: s.conversationPending(x.pending)),
                    (true, final waits) => Wrap(
                      spacing: 10,
                      children: [
                        AccountTag(controller: c, account: a.account),
                        if (waits) Signal(icon: Icons.schedule_outlined, label: s.conversationPending(x.pending)),
                      ],
                    ),
                  },
                  onTap: () => _select(x.group),
                  onLongPress: () => _deleteConversation(x),
                  trailing: Row(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      if (x.unread > 0)
                        Semantics(
                          key: Key('unread-${x.group}'),
                          label: s.unreadMessages(x.unread),
                          excludeSemantics: true,
                          child: Badge.count(count: x.unread),
                        ),
                      PopupMenuButton<String>(
                        key: Key('conversation-menu-${x.group}'),
                        onSelected: (what) => what == 'block' ? _block(a, x) : _deleteConversation(x),
                        itemBuilder: (_) => [
                          if (_peer(x, a.me.identity) != null)
                            PopupMenuItem(key: Key('conversation-block-${x.group}'), value: 'block', child: Text(s.blockAction)),
                          PopupMenuItem(value: 'delete', child: Text(s.conversationDelete)),
                        ],
                      ),
                    ],
                  ),
                ),
              if (shown.any((a) => a.messaging.introduced.isNotEmpty)) ...[
                _Heading(s.introducedTitle),
                for (final (a, i) in [for (final a in shown) for (final i in a.messaging.introduced.reversed) (a, i)])
                  ListTile(
                    key: Key('introduced-${a.own(i.to)}'),
                    // accepted: write to them
                    onTap: i.accepted ? () => _startWith(a.account, i.to, i.purpose, theirs: false) : null,
                    leading: Icon(i.accepted ? Icons.check_circle_outline : Icons.hourglass_empty),
                    title: Text(a.names[i.to] ?? i.name ?? shortDid(i.to), overflow: TextOverflow.ellipsis),
                    subtitle: Text(
                      [if (c.several) c.labelOf(a.account), i.accepted ? s.introducedAccepted : s.introducedWaiting, i.purpose].join(' · '),
                      maxLines: 2,
                      overflow: TextOverflow.ellipsis,
                    ),
                    trailing: IconButton(
                      key: Key('introduced-forget-${a.own(i.to)}'),
                      tooltip: s.introducedForget,
                      icon: const Icon(Icons.close),
                      onPressed: () => c.run({'command': 'forget_introduction', 'to': i.to}, account: a.account),
                    ),
                  ),
              ],
            ],
          );
    final narrow = MediaQuery.sizeOf(context).width < 600;
    Widget thread(ConversationView open) => _Thread(
      key: ValueKey(open.group),
      controller: c,
      conversation: open,
      state: found!.$1,
      onLeft: () => setState(() => _open = null),
      onBack: narrow ? () => setState(() => _open = null) : null,
      onDelete: () => _deleteConversation(open),
      onBlock: () => _block(found!.$1, open),
    );
    final writes = c.stateOf(_draft?.$1 ?? '');
    final draft = writes == null || open != null
        ? null
        : _Draft(
            key: ValueKey('draft-$_draft'),
            controller: c,
            peer: _draft!.$2,
            state: writes,
            onBack: narrow ? () => setState(() => _draft = null) : null,
            onMade: _select,
          );
    // A phone: the list, or the conversation open over it with a way back. Wider: both, side by side.
    if (narrow) return open != null ? thread(open) : draft ?? list;
    return Row(
      children: [
        SizedBox(width: 340, child: list),
        const VerticalDivider(width: 1),
        Expanded(child: open != null ? thread(open) : draft ?? const SizedBox.shrink()),
      ],
    );
  }
}

/// The other one in a direct conversation; null in a group.
String? _peer(ConversationView x, String me) =>
    x.kind == 'group' ? null : x.peer ?? x.members.where((m) => m != me).firstOrNull;

String _title(Strings s, ConversationView x, AppState state) {
  final me = state.me.identity;
  return x.kind == 'group'
      ? '${s.conversationGroup(x.members.length)}: ${x.members.where((m) => m != me).map(state.nameOf).join(', ')}'
      : state.nameOf(_peer(x, me) ?? x.group);
}

/// The conversations of the accounts [shown], the one with the latest message first; those with none keep their order,
/// after the others.
List<(AppState, ConversationView)> _latestFirst(Iterable<AppState> shown) {
  final all = [for (final a in shown) for (final x in a.messaging.conversations) (a, x)];
  final at = [for (var i = 0; i < all.length; i++) i]
    ..sort((i, j) {
      final by = (all[j].$2.lastAt ?? 0).compareTo(all[i].$2.lastAt ?? 0);
      return by != 0 ? by : i.compareTo(j);
    });
  return [for (final i in at) all[i]];
}

class _Heading extends StatelessWidget {
  const _Heading(this.text);
  final String text;

  @override
  Widget build(BuildContext context) =>
      Padding(padding: const EdgeInsets.fromLTRB(16, 16, 16, 4), child: Text(text, style: Theme.of(context).textTheme.titleSmall));
}

class _Thread extends StatefulWidget {
  const _Thread({
    super.key,
    required this.controller,
    required this.conversation,
    required this.state,
    required this.onLeft,
    this.onBack,
    required this.onDelete,
    required this.onBlock,
  });
  final Controller controller;
  final ConversationView conversation;
  final AppState state;
  final VoidCallback onLeft;

  /// Back to the list, on a phone (the list is not beside the conversation there).
  final VoidCallback? onBack;

  /// Delete the conversation (leaving a group).
  final VoidCallback onDelete;

  /// Block the one a direct conversation is with.
  final VoidCallback onBlock;

  @override
  State<_Thread> createState() => _ThreadState();
}

class _ThreadState extends State<_Thread> {
  final _text = TextEditingController();

  /// The messages of blocked people the user chose to see, by id; hidden again when the conversation is left.
  final _shown = <String>{};

  @override
  void dispose() {
    _text.dispose();
    super.dispose();
  }

  String get group => widget.conversation.group;

  Future<void> _send() async {
    final text = _text.text.trim();
    if (text.isEmpty) return;
    final r = await widget.controller.run({'command': 'message', 'to': group, 'text': text}, account: widget.state.account);
    if (r['response'] == 'conversation') _text.clear();
  }

  /// The file being sent, while it is sealed and uploaded.
  String? _sending;

  Future<void> _attach() async {
    final picked = await pickToSend();
    if (picked == null || !mounted) return;
    final (path, name) = picked;
    setState(() => _sending = name);
    try {
      await widget.controller.run({'command': 'send_file', 'to': group, 'path': path, 'name': name}, account: widget.state.account);
    } finally {
      if (mounted) setState(() => _sending = null);
    }
  }

  /// Record a voice message for this conversation (up to [voiceMaxS]); sent from the bar that shows it.
  Future<void> _record() async {
    widget.controller.recordingFor = group;
    final r = await widget.controller.run({'command': 'record', 'max_s': voiceMaxS}, account: widget.state.account);
    if (r['response'] != 'ok') widget.controller.recordingFor = null;
    if (mounted) setState(() {});
  }

  Future<void> _sendRecording() async {
    setState(() => _sending = Strings.of(context).voiceMessage);
    try {
      await widget.controller.sendRecording(group, account: widget.state.account);
    } finally {
      if (mounted) setState(() => _sending = null);
    }
  }

  Future<void> _dropRecording() async {
    widget.controller.recordingFor = null;
    await widget.controller.run({'command': 'cancel_recording'}, account: widget.state.account);
    if (mounted) setState(() {});
  }

  Future<void> _add() async {
    final s = Strings.of(context);
    final v = await showDialog<List<String>>(
      context: context,
      builder: (_) => FormDialog(title: s.threadAddMember, fields: [s.introduceTo], hints: [s.newGroupHint]),
    );
    if (v != null) await widget.controller.run({'command': 'add_member', 'conversation': group, 'identity': v[0]});
  }

  Future<void> _leave() async {
    final s = Strings.of(context);
    final yes = await showDialog<bool>(
      context: context,
      builder: (context) => AlertDialog(
        content: Text(s.threadLeaveConfirm),
        actions: [
          TextButton(onPressed: () => Navigator.pop(context, false), child: Text(s.cancel)),
          FilledButton(onPressed: () => Navigator.pop(context, true), child: Text(s.threadLeave)),
        ],
      ),
    );
    if (yes != true) return;
    final r = await widget.controller.run({'command': 'leave', 'conversation': group});
    if (r['response'] == 'ok') widget.onLeft();
  }

  /// Call the one this conversation is with, and show the call.
  Future<void> _call(String peer, {bool video = false}) async {
    final r = await placeCall(context, widget.controller, peer, video: video, account: widget.state.account);
    if (r['response'] == 'call') widget.controller.showTab(Tabs.calls);
  }

  Widget _withAccount(Widget signal) => !widget.controller.several
      ? signal
      : Wrap(
          spacing: 10,
          children: [
            AccountTag(key: const Key('thread-account'), controller: widget.controller, account: widget.state.account),
            signal,
          ],
        );

  /// [peer]'s presence as it is shown to us, when we follow them and their relay has said.
  String? _presenceOf(String peer) => widget.state.presence.following.where((f) => f.identity == peer).firstOrNull?.state;

  @override
  Widget build(BuildContext context) {
    final s = Strings.of(context);
    final x = widget.conversation;
    final me = widget.state.me.identity;
    final messages = widget.controller.threads[group] ?? const <MessageView>[];
    final recording = widget.state.voice.recording;
    final peer = _peer(x, me);
    final introduction = peer == null ? null : _Introduction.of(widget.controller, widget.state, peer);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        ListTile(
          contentPadding: const EdgeInsetsDirectional.only(start: 8, end: 8),
          horizontalTitleGap: 12,
          leading: Row(
            mainAxisSize: MainAxisSize.min,
            children: [
              if (widget.onBack != null) BackButton(key: const Key('thread-back'), onPressed: widget.onBack),
              if (widget.onBack == null) const SizedBox(width: 8),
              // who it is with, and their presence on the circle's edge (said in words under the name)
              if (peer != null)
                Stack(
                  clipBehavior: Clip.none,
                  children: [
                    Avatar(
                      controller: widget.controller,
                      did: peer,
                      name: widget.state.names[peer],
                      cardPicture: widget.state.cards[peer]?.picture,
                    ),
                    if (_presenceOf(peer) case final state?)
                      PositionedDirectional(
                        end: -2,
                        bottom: -2,
                        child: ExcludeSemantics(
                          child: DecoratedBox(
                            decoration: BoxDecoration(shape: BoxShape.circle, color: Theme.of(context).colorScheme.surface),
                            child: Padding(padding: const EdgeInsets.all(1.5), child: PresenceDot(state, size: 12)),
                          ),
                        ),
                      ),
                  ],
                )
              else
                CircleAvatar(
                  radius: 20,
                  backgroundColor: Theme.of(context).colorScheme.secondaryContainer,
                  child: Icon(Icons.group_outlined, color: Theme.of(context).colorScheme.onSecondaryContainer),
                ),
            ],
          ),
          title: Text(_title(s, x, widget.state), key: const Key('thread-title'), maxLines: 1, overflow: TextOverflow.ellipsis),
          // every conversation is end-to-end encrypted (M§5); their presence, when it is shown to us
          // with several accounts, which one it is of comes first
          subtitle: _withAccount(Signal(
            key: const Key('thread-signal'),
            icon: Icons.lock_outline,
            good: true,
            tooltip: s.signalEncrypted,
            // on a phone's width their presence alone, when it is known: the lock says the rest
            label: [
              if (peer != null && _presenceOf(peer) != null) presenceLabel(s, _presenceOf(peer), theirs: true),
              if (roomForVideoButton(context) || peer == null || _presenceOf(peer) == null) s.signalEncrypted,
            ].join(' · '),
          )),
          trailing: x.kind != 'group'
              ? Wrap(
                  spacing: 4,
                  children: [
                    // call the one this conversation is with, without leaving it for Contacts
                    if (peer != null)
                      IconButton(
                        key: const Key('call-thread'),
                        tooltip: s.contactCall,
                        icon: const Icon(Icons.call_outlined),
                        onPressed: () => _call(peer),
                      ),
                    // on a phone's width the name keeps its room: the video call is in the menu
                    if (peer != null && widget.state.video && roomForVideoButton(context))
                      IconButton(
                        key: const Key('video-thread'),
                        tooltip: s.callVideoButton,
                        icon: const Icon(Icons.videocam_outlined),
                        onPressed: () => _call(peer, video: true),
                      ),
                    // on a phone's width the rest is in a menu: the name keeps its room
                    if (roomForVideoButton(context)) ...[
                      if (peer != null)
                        IconButton(
                          key: const Key('name-thread'),
                          tooltip: s.nameAction,
                          icon: const Icon(Icons.edit_outlined),
                          onPressed: () => editName(context, widget.controller, widget.state, peer),
                        ),
                      if (peer != null)
                        IconButton(
                          key: const Key('copy-thread'),
                          tooltip: s.copyAddress,
                          icon: const Icon(Icons.copy_outlined),
                          onPressed: () => copyAddress(context, peer),
                        ),
                      if (peer != null)
                        IconButton(
                          key: const Key('block-thread'),
                          tooltip: s.blockAction,
                          icon: const Icon(Icons.block),
                          onPressed: widget.onBlock,
                        ),
                      IconButton(
                        key: const Key('delete-thread'),
                        tooltip: s.conversationDelete,
                        icon: const Icon(Icons.delete_outline),
                        onPressed: widget.onDelete,
                      ),
                    ] else
                      PopupMenuButton<String>(
                        key: const Key('thread-menu'),
                        onSelected: (what) => switch (what) {
                          'video' => _call(peer!, video: true),
                          'name' => editName(context, widget.controller, widget.state, peer!),
                          'copy' => copyAddress(context, peer!),
                          'block' => widget.onBlock(),
                          _ => widget.onDelete(),
                        },
                        itemBuilder: (_) => [
                          if (peer != null && widget.state.video)
                            PopupMenuItem(key: const Key('video-thread'), value: 'video', child: Text(s.callVideoButton)),
                          if (peer != null) PopupMenuItem(key: const Key('name-thread'), value: 'name', child: Text(s.nameAction)),
                          if (peer != null) PopupMenuItem(key: const Key('copy-thread'), value: 'copy', child: Text(s.copyAddress)),
                          if (peer != null) PopupMenuItem(key: const Key('block-thread'), value: 'block', child: Text(s.blockAction)),
                          PopupMenuItem(key: const Key('delete-thread'), value: 'delete', child: Text(s.conversationDelete)),
                        ],
                      ),
                  ],
                )
              : Wrap(
                  spacing: 4,
                  children: [
                    IconButton(tooltip: s.threadAddMember, icon: const Icon(Icons.person_add_outlined), onPressed: _add),
                    PopupMenuButton<String>(
                      key: const Key('members'),
                      tooltip: s.threadMembers,
                      icon: const Icon(Icons.group_outlined),
                      itemBuilder: (_) => [
                        for (final m in x.members.where((m) => m != me))
                          PopupMenuItem(value: m, child: Text('${s.threadRemove} ${widget.state.nameOf(m)}')),
                      ],
                      onSelected: (m) => widget.controller.run({'command': 'remove_member', 'conversation': group, 'identity': m}),
                    ),
                    IconButton(tooltip: s.threadLeave, icon: const Icon(Icons.logout), onPressed: _leave),
                    IconButton(
                      key: const Key('delete-thread'),
                      tooltip: s.conversationDelete,
                      icon: const Icon(Icons.delete_outline),
                      onPressed: widget.onDelete,
                    ),
                  ],
                ),
        ),
        const Divider(height: 1),
        Expanded(
          child: messages.isEmpty && introduction == null
              ? Center(child: Text(s.threadEmpty))
              // newest at the bottom, and there when the conversation opens and as messages come: the list runs from
              // its end (a few messages still start at the top)
              : Align(
                  alignment: Alignment.topCenter,
                  child: ListView(
                    key: const Key('thread-list'),
                    reverse: true,
                    shrinkWrap: true,
                    padding: const EdgeInsets.all(16),
                    children: [
                      for (final (i, m) in messages.indexed.toList().reversed)
                        if (widget.state.blocks(m.from) && !_shown.contains(m.id))
                          _FromBlocked(key: Key('message-${m.id}'), onShow: () => setState(() => _shown.add(m.id)))
                        else
                        _Bubble(
                          key: Key('message-${m.id}'),
                          message: m,
                          // who sent it, as a circle beside the first of each run of theirs: the picture or
                          // initials the rest of the app shows them by; this identity's own for its own
                          avatar: i > 0 && messages[i - 1].from == m.from
                              ? null
                              : m.mine
                              ? Avatar(
                                  key: Key('message-avatar-${m.id}'),
                                  controller: widget.controller,
                                  did: m.from,
                                  name: widget.state.me.displayName,
                                  cardPicture: widget.state.profile.picture,
                                  claimBeside: true,
                                  radius: 16,
                                )
                              : Avatar(
                                  key: Key('message-avatar-${m.id}'),
                                  controller: widget.controller,
                                  did: m.from,
                                  name: widget.state.names[m.from],
                                  cardPicture: widget.state.cards[m.from]?.picture,
                                  radius: 16,
                                ),
                          controller: widget.controller,
                          state: widget.state,
                          playing: m.path != null && widget.state.voice.playing == m.path,
                          group: x.kind == 'group',
                          from: widget.state.nameOf(m.from),
                          onDelete: () async {
                            final s = Strings.of(context);
                            if (await confirm(context, s.messageDeleteConfirm, s.deleteAction)) {
                              await widget.controller.deleteMessage(group, m.id);
                            }
                          },
                        ),
                      ?introduction,
                    ],
                  ),
                ),
        ),
        const Divider(height: 1),
        if (_sending != null) ...[
          const LinearProgressIndicator(),
          Padding(padding: const EdgeInsets.fromLTRB(12, 4, 12, 0), child: Text(s.attachSending(_sending!))),
        ],
        Padding(
          padding: const EdgeInsets.all(8),
          child: recording != null && widget.controller.recordingFor == group
              ? RecorderBar(
                  recording: recording,
                  onSend: _sending == null ? _sendRecording : () {},
                  onDrop: _dropRecording,
                )
              : x.closed && peer != null
              ? Row(
                  key: const Key('thread-closed'),
                  children: [
                    const SizedBox(width: 8),
                    Expanded(child: Text(s.threadClosed)),
                    const SizedBox(width: 8),
                    FilledButton.tonal(
                      key: const Key('thread-introduce'),
                      onPressed: () => introduce(context, widget.controller, initial: [peer, '', ''], account: widget.state.account),
                      child: Text(s.actionIntroduce),
                    ),
                  ],
                )
              : Row(
            children: [
              IconButton(
                key: const Key('attach'),
                tooltip: s.attachAction,
                icon: const Icon(Icons.attach_file),
                onPressed: _sending == null ? _attach : null,
              ),
              IconButton(
                key: const Key('record'),
                tooltip: s.voiceRecord,
                icon: const Icon(Icons.mic_none),
                onPressed: _sending == null && recording == null && !widget.controller.inCall ? _record : null,
              ),
              Expanded(
                child: TextField(
                  key: const Key('compose'),
                  controller: _text,
                  decoration: composeDecoration(composeHint(s, widget.controller, widget.state)),
                  onSubmitted: (_) => _send(),
                ),
              ),
              IconButton(tooltip: s.send, icon: const Icon(Icons.send_outlined), onPressed: _send),
            ],
          ),
        ),
      ],
    );
  }
}

/// What an empty message field says: with several accounts, as which one the user writes.
String composeHint(Strings s, Controller c, AppState state) =>
    c.several ? s.messageHintAs(c.labelOf(state.account)) : s.messageHint;

/// The introduction a new contact came with, on top of the conversation with them.
class _Introduction extends StatelessWidget {
  const _Introduction({required this.peer, required this.text, required this.theirs, required this.name});
  final String peer;
  final String text;

  /// Theirs (a request accepted here), or this one's.
  final bool theirs;

  /// What to call them.
  final String name;

  /// [peer]'s introduction, if one was accepted this run.
  static _Introduction? of(Controller c, AppState state, String peer) => switch (c.introductions[(state.account, peer)]) {
    final i? => _Introduction(peer: peer, text: i.text, theirs: i.theirs, name: state.nameOf(peer)),
    null => null,
  };

  @override
  Widget build(BuildContext context) {
    final s = Strings.of(context);
    return Card(
      key: Key('introduction-$peer'),
      margin: const EdgeInsets.only(bottom: 16),
      child: ListTile(
        leading: const Icon(Icons.waving_hand_outlined),
        title: Text(theirs ? s.introductionTheirs(name) : s.introductionYours),
        subtitle: Text(text),
      ),
    );
  }
}

/// A conversation not made yet, with someone whose introduction was just accepted: their introduction, and the first
/// message, which makes it.
class _Draft extends StatefulWidget {
  const _Draft({super.key, required this.controller, required this.peer, required this.state, this.onBack, required this.onMade});
  final Controller controller;
  final String peer;
  final AppState state;

  /// Back to the list, on a phone.
  final VoidCallback? onBack;

  /// The conversation made, by its group id.
  final void Function(String group) onMade;

  @override
  State<_Draft> createState() => _DraftState();
}

class _DraftState extends State<_Draft> {
  final _text = TextEditingController();

  @override
  void dispose() {
    _text.dispose();
    super.dispose();
  }

  Future<void> _send() async {
    final text = _text.text.trim();
    if (text.isEmpty) return;
    final r = await widget.controller.run({'command': 'message', 'to': widget.peer, 'text': text}, account: widget.state.account);
    if (r['response'] == 'conversation') widget.onMade(r['conversation'] as String);
  }

  /// Call them, and show the call.
  Future<void> _call({bool video = false}) async {
    final r = await placeCall(context, widget.controller, widget.peer, video: video, account: widget.state.account);
    if (r['response'] == 'call') widget.controller.showTab(Tabs.calls);
  }

  @override
  Widget build(BuildContext context) {
    final s = Strings.of(context);
    final introduction = _Introduction.of(widget.controller, widget.state, widget.peer);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        ListTile(
          leading: widget.onBack == null ? null : BackButton(key: const Key('thread-back'), onPressed: widget.onBack),
          title: Text(widget.state.nameOf(widget.peer)),
          // they may be called before the first message, as from a conversation
          trailing: Wrap(
            spacing: 4,
            children: [
              IconButton(
                key: const Key('call-thread'),
                tooltip: s.contactCall,
                icon: const Icon(Icons.call_outlined),
                onPressed: () => _call(),
              ),
              if (widget.state.video)
                IconButton(
                  key: const Key('video-thread'),
                  tooltip: s.callVideoButton,
                  icon: const Icon(Icons.videocam_outlined),
                  onPressed: () => _call(video: true),
                ),
            ],
          ),
        ),
        const Divider(height: 1),
        Expanded(
          child: ListView(
            padding: const EdgeInsets.all(16),
            children: [?introduction, Center(child: Text(s.threadEmpty))],
          ),
        ),
        const Divider(height: 1),
        Padding(
          padding: const EdgeInsets.all(8),
          child: Row(
            children: [
              Expanded(
                child: TextField(
                  key: const Key('compose'),
                  controller: _text,
                  autofocus: true,
                  decoration: composeDecoration(composeHint(s, widget.controller, widget.state)),
                  onSubmitted: (_) => _send(),
                ),
              ),
              IconButton(tooltip: s.send, icon: const Icon(Icons.send_outlined), onPressed: _send),
            ],
          ),
        ),
      ],
    );
  }
}

/// Ask to introduce the user to someone: the identity, why, and what to call them, each filled in with [initial]
/// when it comes from a shared contact (the user never handles the DID then). As [account], or the one the user picks.
Future<void> introduce(BuildContext context, Controller c, {List<String> initial = const [], String? account}) async {
  final s = Strings.of(context);
  final messenger = ScaffoldMessenger.of(context);
  final v = await showDialog<List<String>>(
    context: context,
    builder: (_) => FormDialog(
      title: s.introduceTitle,
      fields: [s.introduceTo, s.introducePurpose, s.introduceName],
      hints: [s.introduceToHint, s.introducePurposeHint, s.introduceNameHint],
      optionalFields: const {2},
      initial: initial,
      accounts: c,
      account: account,
      scanPrefix: inviteScanPrefix,
      scanLabel: s.inviteScan,
      onScan: (code) {
        final who = parseInvite(code);
        return [who?.did, null, who?.name];
      },
    ),
  );
  if (v == null) return;
  // an invitation link pasted where the identity goes: the identity it names, and its name unless one was typed
  final who = parseInvite(v[0]);
  final name = v[2].isNotEmpty ? v[2] : who?.name ?? '';
  final response = await c.run({'command': 'introduce', 'to': who?.did ?? v[0], 'purpose': v[1], if (name.isNotEmpty) 'name': name}, account: account ?? c.from);
  if (response['response'] == 'ok') messenger.showSnackBar(SnackBar(content: Text(s.introduceSent)));
}

/// A contact someone shared (M§8.2 `contact`): who, as the sender calls them, and the way to them. Sharing grants
/// nothing: the user introduces themselves, and the one shared accepts or declines (§19.4).
class _SharedContact extends StatelessWidget {
  const _SharedContact({required this.message, required this.state, required this.controller, required this.color, required this.from});
  final MessageView message;
  final AppState state;
  final Controller controller;
  final Color color;

  /// What to call who shared it.
  final String from;

  @override
  Widget build(BuildContext context) {
    final s = Strings.of(context);
    final did = message.contact!;
    // the name the user has for them, else the sender's (a claim)
    final name = state.names[did] ?? message.name;
    final asked = state.messaging.introduced.any((i) => i.to == did);
    final known = state.names.containsKey(did) || asked;
    final small = Theme.of(context).textTheme.bodySmall?.copyWith(color: color.withValues(alpha: 0.75));
    return Column(
      key: Key('shared-contact-${message.id}'),
      crossAxisAlignment: CrossAxisAlignment.start,
      children: [
        Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            Avatar(controller: controller, did: did, name: name, cardPicture: state.cards[did]?.picture, radius: 18),
            const SizedBox(width: 10),
            Flexible(
              child: Column(
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Text(name ?? shortDid(did), maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(color: color, fontWeight: FontWeight.w600)),
                  Text(s.sharedContact, style: small),
                ],
              ),
            ),
          ],
        ),
        if (did == state.me.identity)
          Padding(padding: const EdgeInsets.only(top: 6), child: Text(s.sharedContactYou, style: small))
        else if (known)
          Padding(padding: const EdgeInsets.only(top: 6), child: Text(state.names.containsKey(did) ? s.sharedContactKnown : s.sharedContactAsked, key: Key('shared-contact-known-${message.id}'), style: small))
        else if (!message.mine)
          Padding(
            padding: const EdgeInsets.only(top: 8, bottom: 2),
            child: FilledButton.tonalIcon(
              key: Key('shared-contact-introduce-${message.id}'),
              onPressed: () => introduce(context, controller, account: state.account, initial: [did, s.sharedContactPurpose(from), message.name ?? '']),
              icon: const Icon(Icons.waving_hand_outlined),
              label: Text(s.actionIntroduce),
            ),
          ),
      ],
    );
  }
}

/// In a group: a message of someone the user blocked, not shown until they ask.
class _FromBlocked extends StatelessWidget {
  const _FromBlocked({super.key, required this.onShow});
  final VoidCallback onShow;

  @override
  Widget build(BuildContext context) {
    final s = Strings.of(context);
    return Padding(
      padding: const EdgeInsetsDirectional.only(start: 40),
      child: Wrap(
        crossAxisAlignment: WrapCrossAlignment.center,
        spacing: 4,
        children: [
          Text(s.blockedMessage, style: Theme.of(context).textTheme.bodySmall),
          TextButton(onPressed: onShow, child: Text(s.blockedMessageShow)),
        ],
      ),
    );
  }
}

class _Bubble extends StatelessWidget {
  const _Bubble({
    super.key,
    required this.message,
    required this.group,
    required this.from,
    required this.onDelete,
    required this.controller,
    required this.playing,
    required this.state,
    this.avatar,
  });
  final MessageView message;
  final bool group;
  final AppState state;

  /// Its sender's circle, beside the first message of a run of theirs; the others keep its place empty.
  final Widget? avatar;
  final Controller controller;

  /// It is a voice message or voicemail, playing.
  final bool playing;

  /// Delete it on this device: from its long press, or a right click.
  final VoidCallback onDelete;

  /// What to call its sender.
  final String from;

  @override
  Widget build(BuildContext context) {
    final s = Strings.of(context);
    final scheme = Theme.of(context).colorScheme;
    final colors = FeryxColors.of(context);
    final onBubble = message.mine ? colors.onOutgoing : scheme.onSurface;
    // when it was sent, small, under it
    final l = MaterialLocalizations.of(context);
    final sent = shownTime(message.sentAt);
    final time = l.formatTimeOfDay(TimeOfDay.fromDateTime(sent), alwaysUse24HourFormat: MediaQuery.alwaysUse24HourFormatOf(context));
    // one node per bubble, its bounds the bubble's: a screen reader reads each message on its own
    final bubble = Semantics(
        container: true,
        customSemanticsActions: {CustomSemanticsAction(label: s.deleteAction): onDelete},
        child: GestureDetector(
        onLongPress: onDelete,
        onSecondaryTap: onDelete,
        child: Container(
        margin: const EdgeInsets.symmetric(vertical: 2),
        padding: const EdgeInsets.fromLTRB(10, 6, 10, 5),
        // a bubble is a tap target too (its long press deletes it): at least 48 high
        constraints: const BoxConstraints(maxWidth: 480, minHeight: 48),
        decoration: BoxDecoration(
          color: message.mine ? colors.outgoing : colors.incoming,
          borderRadius: BorderRadius.circular(14),
        ),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            if (group && !message.mine)
              Text(from, style: Theme.of(context).textTheme.labelSmall?.copyWith(color: onBubble)),
            if (message.audio && message.waits == null)
              VoiceNote(message: message, playing: playing, controller: controller, color: onBubble)
            else if (message.attachment)
              AttachmentView(message: message, color: onBubble, fetch: () => controller.fetchFile(message))
            else if (message.kind == 'contact' && message.contact != null)
              _SharedContact(message: message, state: state, controller: controller, color: onBubble, from: from)
            else
              Text(message.text ?? s.threadNotText(message.kind), style: TextStyle(color: onBubble)),
            const SizedBox(height: 2),
            Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                Text(
                  time,
                  key: Key('sent-${message.id}'),
                  style: Theme.of(context).textTheme.labelSmall?.copyWith(color: message.mine ? colors.onOutgoingMuted : scheme.onSurfaceVariant),
                ),
                // how far one of ours has got (M§9.2): a clock until its hub has it, one tick sent, two delivered,
                // two lit read
                if (message.status case final status?) ...[
                  const SizedBox(width: 4),
                  Icon(
                    switch (status) {
                      'pending' => Icons.schedule_outlined,
                      'sent' => Icons.check,
                      _ => Icons.done_all,
                    },
                    key: Key('status-${message.id}'),
                    size: 14,
                    color: status == 'read' ? scheme.primary : colors.onOutgoingMuted,
                    semanticLabel: switch (status) {
                      'pending' => s.messagePending,
                      'sent' => s.messageSent,
                      'delivered' => s.messageDelivered,
                      _ => s.messageRead,
                    },
                  ),
                ],
              ],
            ),
          ],
        ),
      ),
      ),
    );
    final who = Padding(
      padding: const EdgeInsets.only(top: 6),
      child: SizedBox(width: 32, child: avatar),
    );
    return Row(
      mainAxisAlignment: message.mine ? MainAxisAlignment.end : MainAxisAlignment.start,
      crossAxisAlignment: CrossAxisAlignment.start,
      children: message.mine
          ? [Flexible(child: bubble), const SizedBox(width: 8), who]
          : [who, const SizedBox(width: 8), Flexible(child: bubble)],
    );
  }
}

/// A dialog of text fields; pops their values, trimmed, once every one is filled.

/// The mailbox enrols only by admission code and does not serve this identity yet (M§4.1, spec-gap 185): why, and a
/// field for the code its operator gave when the user signed up. Until it is accepted nothing is sent or received.
class AdmissionBanner extends StatefulWidget {
  const AdmissionBanner({super.key, required this.why, required this.controller, required this.state});

  /// `required`, `refused`, `rate-limited` or `full`.
  final String why;
  final Controller controller;

  /// The state of the account whose mailbox it is.
  final AppState state;

  @override
  State<AdmissionBanner> createState() => _AdmissionBannerState();
}

class _AdmissionBannerState extends State<AdmissionBanner> {
  final _code = TextEditingController();
  bool _busy = false;

  @override
  void dispose() {
    _code.dispose();
    super.dispose();
  }

  Future<void> _submit() async {
    final code = _code.text.trim();
    if (code.isEmpty || _busy) return;
    setState(() => _busy = true);
    // a refusal is said as every command's is, and the banner then says why (the state's `admission`)
    await widget.controller.run({'command': 'admit', 'code': code}, account: widget.state.account);
    if (mounted) setState(() => _busy = false);
  }

  @override
  Widget build(BuildContext context) {
    final s = Strings.of(context);
    final text = switch (widget.why) {
      'refused' => s.admissionRefused,
      'rate-limited' => s.admissionRateLimited,
      'full' => s.admissionFull,
      _ => s.admissionRequired,
    };
    final canTry = widget.why != 'full';
    return MaterialBanner(
      key: Key(widget.state.own('admission')),
      content: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          if (widget.controller.several) AccountTag(controller: widget.controller, account: widget.state.account),
          Text(text),
          if (canTry) ...[
            const SizedBox(height: 8),
            TextField(
              key: const Key('admission-code'),
              controller: _code,
              enabled: !_busy,
              autocorrect: false,
              enableSuggestions: false,
              decoration: InputDecoration(labelText: s.admissionCode),
              onSubmitted: (_) => _submit(),
            ),
          ],
        ],
      ),
      actions: [
        if (canTry)
          FilledButton(key: const Key('admission-submit'), onPressed: _busy ? null : _submit, child: Text(s.admissionSubmit))
        else
          const SizedBox.shrink(),
      ],
    );
  }
}
