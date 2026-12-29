import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_localizations/flutter_localizations.dart';

import '../l10n/app_localizations.dart';
import 'client/models.dart';
import 'controller.dart';
import 'tray.dart';
import 'theme.dart';
import 'screens/unanswered.dart';
import 'screens/update.dart';
import 'screens/voice.dart';
import 'screens/accounts.dart';
import 'screens/calls.dart';
import 'screens/contacts.dart';
import 'screens/first_run.dart';
import 'screens/me.dart';
import 'screens/messages.dart';
import 'screens/presence.dart';
import 'screens/settings.dart';

/// The app: the first run until there are settings, then the home screen over the running app's state.
class DsipApp extends StatelessWidget {
  const DsipApp({super.key, required this.controller});
  final Controller controller;

  /// Lay every screen out in this direction whatever the locale: the tests' right-to-left check (A7), as no
  /// right-to-left locale ships yet.
  @visibleForTesting
  static TextDirection? textDirection;

  /// Dark, whatever the system is set to: the palette is a dark one. A test of the light theme sets this.
  @visibleForTesting
  static ThemeMode themeMode = ThemeMode.dark;

  @override
  Widget build(BuildContext context) => MaterialApp(
    debugShowCheckedModeBanner: false,
    builder: (context, child) =>
        textDirection == null ? child! : Directionality(textDirection: textDirection!, child: child!),
    onGenerateTitle: (context) => Strings.of(context).appName,
    localizationsDelegates: const [...Strings.localizationsDelegates, GlobalMaterialLocalizations.delegate],
    supportedLocales: Strings.supportedLocales,
    theme: feryxTheme(Brightness.light),
    darkTheme: feryxTheme(Brightness.dark),
    themeMode: themeMode,
    home: ListenableBuilder(
      listenable: controller,
      builder: (context, _) => switch ((controller.configured, controller.state)) {
        (false, _) => FirstRun(controller: controller),
        (true, final state?) => Home(controller: controller, state: state),
        (true, null) when controller.startError != null => StartFailed(controller: controller),
        _ => const Scaffold(body: Center(child: CircularProgressIndicator())),
      },
    ),
  );
}

/// Saved settings the app did not start from: why, and starting again.
class StartFailed extends StatelessWidget {
  const StartFailed({super.key, required this.controller});
  final Controller controller;

  @override
  Widget build(BuildContext context) {
    final s = Strings.of(context);
    return Scaffold(
      body: SafeArea(
        child: Column(
          children: [
            // a newer release may be what starts: a copy too old for its servers is offered it here, where it stops
            UpdateBanner(controller: controller),
            Expanded(
              child: Center(
                child: SingleChildScrollView(
                  padding: const EdgeInsets.all(24),
                  child: ConstrainedBox(
                    constraints: const BoxConstraints(maxWidth: 480),
                    child: Column(
                      mainAxisSize: MainAxisSize.min,
                      children: [
                        Text(s.startFailedTitle, style: Theme.of(context).textTheme.titleLarge, textAlign: TextAlign.center),
                        const SizedBox(height: 16),
                        SelectableText(
                          // the relay's word for a device its identity removed
                          (controller.startError ?? '').contains('delegation-revoked') ? Strings.of(context).deviceRemovedHere : controller.startError ?? '',
                          key: const Key('start-error'),
                          textAlign: TextAlign.center,
                        ),
                        const SizedBox(height: 24),
                        FilledButton(key: const Key('start-retry'), onPressed: controller.retryStart, child: Text(s.startFailedRetry)),
                      ],
                    ),
                  ),
                ),
              ),
            ),
          ],
        ),
      ),
    );
  }
}

class Home extends StatefulWidget {
  const Home({super.key, required this.controller, required this.state});
  final Controller controller;
  final AppState state;

  @override
  State<Home> createState() => _HomeState();
}

class _HomeState extends State<Home> {
  int get _tab => widget.controller.tab;

  /// Whether the app is in front, for alerts: from the system while it is not, in the app while it is.
  late final AppLifecycleListener _life = AppLifecycleListener(
    onStateChange: (state) {
      widget.controller.foreground = state == AppLifecycleState.resumed;
      // back at a conversation where messages came meanwhile
      widget.controller.readShown();
    },
  );

  @override
  void initState() {
    super.initState();
    _life;
  }

  @override
  void dispose() {
    _life.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final s = Strings.of(context);
    widget.controller.strings = s;
    Tray.labels(s);
    // Over a locked phone's lock screen the app is there for its calls: they are all it shows, whatever was open
    // (a dialog, a conversation) is closed, and what waits to be shown waits for the phone to be unlocked.
    if (widget.controller.locked) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (context.mounted) Navigator.of(context).popUntil((r) => r.isFirst);
      });
      return CallKeys(controller: widget.controller, child: Scaffold(
        key: const Key('locked'),
        body: SafeArea(
          child: Column(
            children: [
              Expanded(child: LiveCalls(controller: widget.controller)),
              Padding(
                padding: const EdgeInsets.all(16),
                child: OutlinedButton.icon(
                  key: const Key('unlock'),
                  onPressed: widget.controller.unlock,
                  icon: const Icon(Icons.lock_open_outlined),
                  label: Text(s.lockedUnlock),
                ),
              ),
            ],
          ),
        ),
      ));
    }
    final error = widget.controller.takeError();
    final notice = widget.controller.takeNotice();
    final popup = widget.controller.takePopup();
    // of one of the accounts: its names, and its own name after them when there are several
    final account = notice?['account'] as String? ?? '';
    String who(String did) => widget.controller.withAccountName(widget.controller.stateOf(account)?.nameOf(did) ?? shortDid(did), account);
    final told = switch (notice?['change']) {
      'granted' => s.noticeGranted(who(notice!['by'] as String)),
      'removed' => s.noticeRemoved(who(notice!['by'] as String)),
      _ => null,
    };
    for (final text in [if (error != null) s.commandFailed(error), ?told]) {
      WidgetsBinding.instance.addPostFrameCallback(
        (_) => ScaffoldMessenger.of(context).showSnackBar(SnackBar(content: Text(text))),
      );
    }
    final invite = widget.controller.takeInvite();
    // an invitation the app was opened with: the user is asked, with who it names filled in; their own is passed
    // over, and one from somebody they already talk with opens that conversation, there being nothing to ask
    if (invite != null && !widget.controller.running.any((a) => a.me.identity == invite.did)) {
      final me = widget.state.me.identity;
      // with several accounts the user may know them as one and mean another: asked, which account it is for too
      final known = widget.controller.several
          ? null
          : widget.state.messaging.conversations
                .where((x) => x.kind != 'group' && (x.peer ?? x.members.where((m) => m != me).firstOrNull) == invite.did)
                .firstOrNull;
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (known != null) {
          widget.controller.showConversation(known.group);
        } else if (context.mounted) {
          introduce(context, widget.controller, initial: [invite.did, '', invite.name ?? '']);
        }
      });
    }
    final voicemail = widget.controller.takeVoicemailOffer();
    if (voicemail != null) {
      WidgetsBinding.instance.addPostFrameCallback(
        (_) => showDialog<void>(
          context: context,
          builder: (_) => VoicemailDialog(controller: widget.controller, offer: voicemail),
        ),
      );
    }
    final unanswered = widget.controller.takeUnansweredCall();
    if (unanswered != null) {
      WidgetsBinding.instance.addPostFrameCallback((_) {
        if (context.mounted) tellUnanswered(context, widget.controller, unanswered);
      });
    }
    if (popup != null) {
      WidgetsBinding.instance.addPostFrameCallback(
        (_) => ScaffoldMessenger.of(context).showSnackBar(SnackBar(
          // no key of its own: one with the key of the last would take over its button, pressed already
          content: Text('${popup.title}: ${popup.body}', key: const Key('alert'), maxLines: 3, overflow: TextOverflow.ellipsis),
          persist: false, // Flutter keeps one with a button until it is pressed
          action: SnackBarAction(label: s.alertOpen, onPressed: () => widget.controller.openAlert(popup.payload)),
        )),
      );
    }
    final state = widget.state;
    // what waits on Messages: requests to answer, and conversations with something unread
    final waiting = [
      for (final a in widget.controller.running) a.messaging.requests.length + a.messaging.conversations.where((c) => c.unread > 0).length,
    ].fold(0, (a, b) => a + b);
    final destinations = <(Widget, String)>[
      (const Icon(Icons.call_outlined), s.navCalls),
      (
        Badge(
          isLabelVisible: waiting > 0,
          label: Text('$waiting'),
          child: const Icon(Icons.chat_bubble_outline),
        ),
        s.navMessages,
      ),
      (const Icon(Icons.contacts_outlined), s.navContacts),
      (PresenceDot(state.presence.mine ?? 'available'), s.navPresence),
      (const Icon(Icons.person_outline), s.navMe),
    ];
    // Settings is under Me: its tab is the one lit while they show
    final lit = _tab == Tabs.settings ? Tabs.me : _tab;
    void select(int i) => setState(() => widget.controller.tab = i);
    // a call ringing here is answered from any tab: its own row, with the rest of it, is on the calls tab
    final ringing = _tab == Tabs.calls ? null : widget.controller.live.where((c) => c.ringingHere).firstOrNull;
    final called = ringing == null ? null : widget.controller.ofCall(ringing.id)!;
    final body = Column(
      children: [
        UpdateBanner(controller: widget.controller),
        if (ringing != null)
          MaterialBanner(
            key: const Key('incoming-call'),
            leading: const Icon(Icons.ring_volume),
            content: Text(
              [
                s.alertIncoming(called!.nameOf(ringing.peer, offered: ringing.peerName)),
                if (widget.controller.several) s.accountFor(widget.controller.labelOf(called.account)),
                if (widget.controller.onAnother(ringing) && !widget.controller.canHoldFor(ringing)) s.callSecond,
              ].join('\n'),
            ),
            actions: [
              TextButton(
                key: const Key('incoming-decline'),
                onPressed: () => widget.controller.run({'command': 'decline', 'call': ringing.id}),
                child: Text(s.callDecline),
              ),
              FilledButton(
                key: const Key('incoming-answer'),
                onPressed: () {
                  widget.controller.run({'command': widget.controller.answerOf(ringing), 'call': ringing.id});
                  select(Tabs.calls);
                },
                child: Text(widget.controller.answerLabel(s, ringing)),
              ),
            ],
          ),
        if (widget.controller.microphoneRefused)
          MaterialBanner(
            key: const Key('microphone-refused'),
            leading: const Icon(Icons.mic_off),
            content: Text(s.microphoneRefused),
            actions: const [SizedBox.shrink()],
          ),
        // not while a call is up: it is the call that wants the screen
        if (widget.controller.callScreenOff && !widget.controller.alertSettings.callScreenLater && !widget.controller.inCall)
          MaterialBanner(
            key: const Key('call-screen-off'),
            leading: const Icon(Icons.screen_lock_portrait),
            content: Text(s.callScreenOff),
            actions: [
              TextButton(
                key: const Key('call-screen-later'),
                onPressed: () => widget.controller.setAlerts(widget.controller.alertSettings.copyWith(callScreenLater: true)),
                child: Text(s.callScreenLater),
              ),
              FilledButton(
                key: const Key('call-screen-open'),
                onPressed: widget.controller.openCallScreenSettings,
                child: Text(s.callScreenOpen),
              ),
            ],
          ),
        Expanded(
          child: switch (_tab) {
            Tabs.calls => CallsScreen(controller: widget.controller),
            Tabs.messages => MessagesScreen(controller: widget.controller),
            Tabs.contacts => ContactsScreen(controller: widget.controller),
            // these are of one account: the one chosen, or why it is not there
            Tabs.presence || Tabs.me when widget.controller.failed.containsKey(widget.controller.chosen) => ListView(
              padding: const EdgeInsets.all(16),
              children: [
                AccountChooser(controller: widget.controller),
                AccountDown(controller: widget.controller, account: widget.controller.chosen),
              ],
            ),
            Tabs.presence => PresenceScreen(controller: widget.controller, state: state),
            Tabs.me => MeScreen(controller: widget.controller, state: state),
            _ => Column(
              crossAxisAlignment: CrossAxisAlignment.stretch,
              children: [
                ListTile(
                  contentPadding: const EdgeInsetsDirectional.only(start: 8, end: 16),
                  leading: BackButton(key: const Key('settings-back'), onPressed: () => select(Tabs.me)),
                  title: Semantics(header: true, child: Text(s.navSettings, style: Theme.of(context).textTheme.headlineSmall)),
                ),
                Expanded(child: SettingsScreen(controller: widget.controller, state: state)),
              ],
            ),
          },
        ),
      ],
    );
    // A phone (or a narrow window): the tabs along the bottom, clear of the system's bars; else down the side.
    if (MediaQuery.sizeOf(context).width < 600) {
      return CallKeys(controller: widget.controller, child: Scaffold(
        body: SafeArea(bottom: false, child: body),
        bottomNavigationBar: NavigationBar(
          selectedIndex: lit,
          onDestinationSelected: select,
          destinations: [for (final (icon, label) in destinations) NavigationDestination(icon: icon, label: label)],
        ),
      ));
    }
    return CallKeys(controller: widget.controller, child: Scaffold(
      body: Row(
        children: [
          NavigationRail(
            selectedIndex: lit,
            onDestinationSelected: select,
            labelType: NavigationRailLabelType.all,
            destinations: [
              for (final (icon, label) in destinations) NavigationRailDestination(icon: icon, label: Text(label)),
            ],
          ),
          const VerticalDivider(width: 1),
          Expanded(child: body),
        ],
      ),
    ));
  }
}

/// The calls from the keyboard, wherever the app is (A7): Ctrl+Enter answers the call ringing in, Ctrl+Backspace
/// declines it or hangs up the call in progress, Ctrl+M mutes or unmutes it; Cmd in place of Ctrl on a Mac. A text
/// field being typed in keeps its own keys (Ctrl+Backspace deletes a word there).
class CallKeys extends StatelessWidget {
  const CallKeys({super.key, required this.controller, required this.child});
  final Controller controller;
  final Widget child;

  static final answer = [
    const SingleActivator(LogicalKeyboardKey.enter, control: true),
    const SingleActivator(LogicalKeyboardKey.enter, meta: true),
  ];
  static final end = [
    const SingleActivator(LogicalKeyboardKey.backspace, control: true),
    const SingleActivator(LogicalKeyboardKey.backspace, meta: true),
  ];
  static final hold = [
    const SingleActivator(LogicalKeyboardKey.keyH, control: true, shift: true),
    const SingleActivator(LogicalKeyboardKey.keyH, meta: true, shift: true),
  ];
  static final mute = [
    const SingleActivator(LogicalKeyboardKey.keyM, control: true),
    const SingleActivator(LogicalKeyboardKey.keyM, meta: true),
  ];

  @override
  Widget build(BuildContext context) {
    final live = controller.live;
    final ringing = live.where((c) => c.ringingHere).firstOrNull;
    // the call talked on; one held only when there is no other
    final held = live.where((c) => c.held).firstOrNull;
    final up = live.where((c) => c.state.answered && !c.held).firstOrNull;
    void run(String command, int call) => controller.run({'command': command, 'call': call});
    return CallbackShortcuts(
      bindings: {
        for (final k in answer) k: () => ringing == null ? null : run(controller.answerOf(ringing), ringing.id),
        for (final k in end) k: () => switch ((ringing, up ?? live.where((c) => !c.held).firstOrNull ?? held)) {
          (final r?, _) => run('decline', r.id),
          (null, final c?) => run('hangup', c.id),
          _ => null,
        },
        for (final k in hold) k: () => switch ((up, held)) {
          (final c?, _) => run('hold', c.id),
          (null, final c?) => run('resume', c.id),
          _ => null,
        },
        for (final k in mute) k: () => up == null ? null : run(up.muted ? 'unmute' : 'mute', up.id),
      },
      child: Focus(autofocus: true, child: child),
    );
  }
}
