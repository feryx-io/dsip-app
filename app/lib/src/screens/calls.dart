import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/semantics.dart';

import '../../l10n/app_localizations.dart';
import '../client/models.dart';
import '../controller.dart';
import '../mobile/calls.dart';
import '../mobile/platform.dart';
import '../theme.dart';
import '../when.dart';
import 'accounts.dart';
import 'address.dart';
import 'avatar.dart';
import 'block.dart';
import 'confirm.dart';
import 'name_dialog.dart';
import 'reasons.dart';
import 'video_full_screen.dart';
import 'video_tile.dart';

/// Calls: place one to an identity, answer or decline one ringing here, hang up, mute; the history below, a line a
/// call, each opening to how it went and to call back, name or delete.
class CallsScreen extends StatefulWidget {
  const CallsScreen({super.key, required this.controller});
  final Controller controller;

  @override
  State<CallsScreen> createState() => _CallsScreenState();
}

class _CallsScreenState extends State<CallsScreen> {
  final _to = TextEditingController();

  /// The call in the history whose details show (its session id, as its account's), if one does.
  String? _open;

  @override
  void dispose() {
    _to.dispose();
    super.dispose();
  }

  /// Call who is typed in, with video when [video] (asking for the camera first on a phone).
  Future<void> _call({bool video = false}) async {
    final (to, from) = (_to.text.trim(), widget.controller.from);
    if (to.isEmpty || from == null) return;
    final r = await placeCall(context, widget.controller, to, video: video, account: from);
    if (r['response'] == 'call') _to.clear();
  }

  Future<void> _clear() async {
    final s = Strings.of(context);
    final c = widget.controller;
    final question = switch (c.filter) {
      _ when !c.several => s.callsClearConfirm,
      null => s.callsClearConfirmAll,
      final one => s.callsClearConfirmOf(c.labelOf(one)),
    };
    final shown = [for (final a in c.shown) a.account];
    if (!await confirm(context, question, s.deleteAction)) return;
    for (final a in shown) {
      await c.run({'command': 'clear_history'}, account: a);
    }
  }

  /// When [c] ended, as its line says it: the time of day, after the day unless that is today.
  String _when(BuildContext context, Strings s, CallRecord c) {
    final l = MaterialLocalizations.of(context);
    final at = shownTime(c.endedAt);
    final time = l.formatTimeOfDay(TimeOfDay.fromDateTime(at), alwaysUse24HourFormat: MediaQuery.alwaysUse24HourFormatOf(context));
    return switch (daysAgo(c.endedAt)) {
      0 => time,
      1 => '${s.dayYesterday} $time',
      _ => '${l.formatShortDate(at)} $time',
    };
  }

  /// Which way [c] went, in a word.
  String _way(Strings s, CallRecord c) => c.missed ? s.callMissed : (c.direction == Direction.incoming ? s.callIncoming : s.callOutgoing);

  /// [seconds] as minutes and seconds, with hours when there are any: 2:05, 1:02:05.
  static String lasted(int seconds) {
    final (h, m, sec) = (seconds ~/ 3600, seconds % 3600 ~/ 60, seconds % 60);
    final ss = sec.toString().padLeft(2, '0');
    return h > 0 ? '$h:${m.toString().padLeft(2, '0')}:$ss' : '$m:$ss';
  }

  /// The rest of [a]'s call [c], under its line: what kind it was, how it ended, how long it lasted, and what can be done
  /// with it.
  Widget _details(BuildContext context, Strings s, AppState a, CallRecord c) => Padding(
    key: Key('history-details-${a.own(c.session)}'),
    // under the name, past the arrow
    padding: const EdgeInsetsDirectional.only(start: 28, bottom: 8),
    child: Row(
      children: [
        Avatar(
          controller: widget.controller,
          did: c.peer,
          name: a.names[c.peer] ?? c.peerName,
          cardPicture: a.cards[c.peer]?.picture,
        ),
        const SizedBox(width: 12),
        Expanded(
          child: Tooltip(
            message: s.callEndedCode(c.reason),
            child: Text(
              [
                _way(s, c),
                c.video ? s.callKindVideo : s.callKindAudio,
                if (c.durationS case final d?) s.callDuration(lasted(d)),
                if (!c.missed) s.callEnded(endedReason(s, c.reason)),
              ].join(' · '),
              style: Theme.of(context).textTheme.bodySmall,
              maxLines: 3,
              overflow: TextOverflow.ellipsis,
            ),
          ),
        ),
        IconButton(
          key: Key('call-back-${a.own(c.session)}'),
          tooltip: s.callBack,
          icon: const Icon(Icons.call_outlined),
          onPressed: () => placeCall(context, widget.controller, c.peer, account: a.account),
        ),
        // audio or video, whichever the call was; on a phone's width the video one is in the menu
        if (a.video && roomForVideoButton(context))
          IconButton(
            key: Key('call-back-video-${a.own(c.session)}'),
            tooltip: s.callBackVideo,
            icon: const Icon(Icons.videocam_outlined),
            onPressed: () => placeCall(context, widget.controller, c.peer, video: true, account: a.account),
          ),
        PopupMenuButton<String>(
          key: Key('history-menu-${a.own(c.session)}'),
          onSelected: (what) => switch (what) {
            'name' => editName(context, widget.controller, a, c.peer),
            'video' => placeCall(context, widget.controller, c.peer, video: true, account: a.account),
            'copy' => copyAddress(context, c.peer),
            'block' => blockIdentity(context, widget.controller, a, c.peer, offered: c.peerName),
            _ => widget.controller.run({'command': 'forget_call', 'session': c.session}, account: a.account),
          },
          itemBuilder: (context) => [
            if (a.video && !roomForVideoButton(context))
              PopupMenuItem(key: Key('call-back-video-${a.own(c.session)}'), value: 'video', child: Text(s.callBackVideo)),
            PopupMenuItem(key: Key('name-call-${a.own(c.session)}'), value: 'name', child: Text(s.nameAction)),
            PopupMenuItem(key: Key('copy-call-${a.own(c.session)}'), value: 'copy', child: Text(s.copyAddress)),
            if (!a.blocks(c.peer)) PopupMenuItem(key: Key('block-call-${a.own(c.session)}'), value: 'block', child: Text(s.blockAction)),
            PopupMenuItem(value: 'forget', child: Text(s.callForget)),
          ],
        ),
      ],
    ),
  );

  @override
  Widget build(BuildContext context) {
    final s = Strings.of(context);
    final controller = widget.controller;
    // a call going on shows whichever account the list is of
    final live = controller.live;
    final video = controller.running.any((a) => a.video);
    final ended = [for (final a in controller.shown) for (final c in a.history.reversed) (a, c)];
    // one account's are in order already
    if (controller.shown.length > 1) ended.sort((a, b) => b.$2.endedAt.compareTo(a.$2.endedAt));
    final from = controller.from;
    final to = TextField(
      key: const Key('call-to'),
      controller: _to,
      decoration: InputDecoration(labelText: s.callTo, hintText: s.callToHint),
      onSubmitted: (_) => _call(),
    );
    final buttons = [
      FilledButton.icon(
        key: const Key('call-button'),
        onPressed: from == null ? null : _call,
        icon: const Icon(Icons.call_outlined),
        label: Text(controller.several && from != null ? s.callButtonAs(controller.labelOf(from)) : s.callButton, maxLines: 1, overflow: TextOverflow.ellipsis),
      ),
      // on a phone's width the address keeps its room: the camera alone says what it is
      if (video)
        MediaQuery.sizeOf(context).width < 600
            ? IconButton.outlined(
                key: const Key('video-call'),
                tooltip: s.callVideoButton,
                onPressed: from == null ? null : () => _call(video: true),
                icon: const Icon(Icons.videocam_outlined),
              )
            : OutlinedButton.icon(
                key: const Key('video-call'),
                onPressed: from == null ? null : () => _call(video: true),
                icon: const Icon(Icons.videocam_outlined),
                label: Text(s.callVideoButton),
              ),
    ];
    return ListView(
      padding: const EdgeInsets.all(16),
      children: [
        AccountFilter(controller: controller),
        if (!controller.several)
          Row(children: [Expanded(child: to), const SizedBox(width: 12), buttons.first, for (final b in buttons.skip(1)) ...[const SizedBox(width: 8), b]])
        else ...[
          // a new address: which account calls is picked and shown here, and said on the button
          to,
          const SizedBox(height: 8),
          // on a phone the buttons are a line of their own, so that none is left alone on the next
          if (!roomForVideoButton(context)) Align(alignment: AlignmentDirectional.centerStart, child: AccountFrom(controller: controller)),
          Wrap(
            spacing: 12,
            runSpacing: 4,
            crossAxisAlignment: WrapCrossAlignment.center,
            children: [if (roomForVideoButton(context)) AccountFrom(controller: controller), ...buttons],
          ),
        ],
        const SizedBox(height: 16),
        if (live.isEmpty && ended.isEmpty) Padding(padding: const EdgeInsets.all(24), child: Text(s.callsNone)),
        for (final c in live) _LiveCall(call: c, controller: controller, state: controller.ofCall(c.id)!),
        if (ended.isNotEmpty) ...[
          const SizedBox(height: 16),
          Row(
            children: [
              Expanded(child: Text(s.callsRecent, style: Theme.of(context).textTheme.titleMedium)),
              TextButton(key: const Key('calls-clear'), onPressed: _clear, child: Text(s.callsClear)),
            ],
          ),
          for (final (a, c) in ended) ...[
            // a call on one line: which way it went, who, and when; pressed, it opens to the rest
            Semantics(
              expanded: _open == a.own(c.session),
              child: InkWell(
                key: Key('history-${a.own(c.session)}'),
                onTap: () => setState(() => _open = _open == a.own(c.session) ? null : a.own(c.session)),
                child: ConstrainedBox(
                  // a finger's height on a phone
                  constraints: BoxConstraints(minHeight: roomForVideoButton(context) ? 36 : 48),
                  child: Row(
                    children: [
                      Icon(
                        c.missed ? Icons.call_missed : (c.direction == Direction.incoming ? Icons.call_received : Icons.call_made),
                        size: 18,
                        semanticLabel: _way(s, c),
                        color: c.missed ? Theme.of(context).colorScheme.error : Theme.of(context).colorScheme.onSurfaceVariant,
                      ),
                      const SizedBox(width: 10),
                      Expanded(
                        child: Column(
                          crossAxisAlignment: CrossAxisAlignment.start,
                          children: [
                            Text(
                              a.nameOf(c.peer, offered: c.peerName),
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: c.missed ? TextStyle(color: Theme.of(context).colorScheme.error) : null,
                            ),
                            // a phone's line has no room for it beside the name
                            if (controller.several && !roomForVideoButton(context)) AccountTag(controller: controller, account: a.account),
                          ],
                        ),
                      ),
                      const SizedBox(width: 12),
                      if (controller.several && roomForVideoButton(context)) ...[
                        ConstrainedBox(
                          constraints: const BoxConstraints(maxWidth: 160),
                          child: AccountTag(controller: controller, account: a.account),
                        ),
                        const SizedBox(width: 12),
                      ],
                      Text(
                        _when(context, s, c),
                        key: Key('history-when-${a.own(c.session)}'),
                        style: Theme.of(context).textTheme.bodySmall?.copyWith(color: Theme.of(context).colorScheme.onSurfaceVariant),
                      ),
                    ],
                  ),
                ),
              ),
            ),
            if (_open == a.own(c.session)) _details(context, s, a, c),
          ],
        ],
      ],
    );
  }
}

/// The calls there are now and nothing else: what the app shows over a locked phone's lock screen.
class LiveCalls extends StatelessWidget {
  const LiveCalls({super.key, required this.controller});
  final Controller controller;

  @override
  Widget build(BuildContext context) => ListView(
    padding: const EdgeInsets.all(16),
    children: [for (final c in controller.live) _LiveCall(call: c, controller: controller, state: controller.ofCall(c.id)!)],
  );
}

class _LiveCall extends StatelessWidget {
  const _LiveCall({required this.call, required this.controller, required this.state});
  final CallView call;
  final Controller controller;

  /// The state of the account it is of.
  final AppState state;

  String _status(Strings s) => switch (call.state.name) {
    'calling' => call.waiting ? s.callWaiting : s.callCalling,
    'ringing' when call.direction == Direction.incoming => call.videoOffered ? s.callRingingHereVideo : s.callRingingHere,
    'ringing' => s.callRingingThere,
    'answered' when call.held => call.heldByThem ? s.callHeldBoth : s.callHeld,
    'answered' when call.heldByThem => s.callHeldByThem,
    'answered' => call.state.answeredBy == null || call.state.answeredBy == 'user'
        ? s.callAnswered
        : s.callAnsweredBy(call.state.answeredBy!),
    _ => call.state.name,
  };

  @override
  Widget build(BuildContext context) {
    final s = Strings.of(context);
    void act(String command) => controller.run({'command': command, 'call': call.id});
    // the keyboard's way to each (app.dart's CallKeys), said in the button's tooltip on a desktop
    final mod = defaultTargetPlatform == TargetPlatform.macOS ? '⌘' : 'Ctrl+';
    final desktop = controller.mobile == null;
    Widget keyed(String keys, Widget button) => desktop ? Tooltip(message: '$mod$keys', child: button) : button;
    final name = state.nameOf(call.peer, offered: call.peerName);
    return Card(
      key: Key('call-${call.id}'),
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Row(
              children: [
                Avatar(
                  controller: controller,
                  did: call.peer,
                  name: state.names[call.peer] ?? call.peerName,
                  cardPicture: state.cards[call.peer]?.picture,
                ),
                const SizedBox(width: 12),
                Expanded(
                  child: Column(
                    crossAxisAlignment: CrossAxisAlignment.start,
                    children: [
                      Text(name, style: Theme.of(context).textTheme.titleMedium, overflow: TextOverflow.ellipsis),
                      if (state.named(call.peer, offered: call.peerName))
                        Text(call.peer, style: Theme.of(context).textTheme.bodySmall, overflow: TextOverflow.ellipsis),
                    ],
                  ),
                ),
              ],
            ),
            if (controller.several) ...[
              const SizedBox(height: 8),
              AccountTag(
                key: Key('call-account-${call.id}'),
                controller: controller,
                account: state.account,
                text: call.direction == Direction.incoming ? s.accountFor(controller.labelOf(state.account)) : null,
              ),
            ],
            const SizedBox(height: 4),
            // a screen reader says a call ringing in, and each change of state, without the user moving there (A7)
            // beside it, when the media keys hold against a recording opened later (B§7.1): said only when they do
            Wrap(
              spacing: 12,
              crossAxisAlignment: WrapCrossAlignment.center,
              children: [
                Announced('${_status(s)}: $name', child: Text(_status(s))),
                // what the call's own state says of it: its media encrypted between the two apps, with post-quantum
                // keys, the signalling through a relay
                if (call.encryption != null)
                  Signal(key: Key('call-e2e-${call.id}'), icon: Icons.lock_outline, label: s.signalEncrypted, good: true),
                if (call.pqMedia)
                  Signal(key: Key('call-pq-${call.id}'), icon: Icons.enhanced_encryption_outlined, label: s.callPqMedia, good: true),
                if (call.via case final via?)
                  Signal(key: Key('call-via-${call.id}'), icon: Icons.hub_outlined, label: s.signalRelay, tooltip: s.callVia(via)),
              ],
            ),
            if (call.ringingHere && controller.onAnother(call) && !controller.canHoldFor(call))
              Text(s.callSecond, key: Key('waiting-${call.id}'), style: Theme.of(context).textTheme.bodySmall),
            if (call.inClear) ...[
              const SizedBox(height: 8),
              Row(
                key: Key('in-clear-${call.id}'),
                crossAxisAlignment: CrossAxisAlignment.start,
                children: [
                  Icon(Icons.warning_amber_outlined, size: 18, color: Theme.of(context).colorScheme.error),
                  const SizedBox(width: 8),
                  Expanded(child: Text(s.callInClearNotice, style: Theme.of(context).textTheme.bodySmall)),
                ],
              ),
            ],
            if (call.state.answered && !call.media && !call.held && !call.heldByThem) Text(s.callNoSound, style: Theme.of(context).textTheme.bodySmall),
            // what encrypts the call's sound and picture, as the two apps agreed it, once the keys are in
            if (call.encryption case final e?)
              Text(s.callEncryption(e.cipher, e.exchange), key: Key('call-encryption-${call.id}'), style: Theme.of(context).textTheme.bodySmall),
            if (call.error != null) Text(call.error!, style: TextStyle(color: Theme.of(context).colorScheme.error)),
            // where the call's sound stops on this device, when a stage stalls or fails
            if (call.sound case final n? when n.troubled) ...[
              Text(
                s.callSound(n.mic, n.sent, n.heard, n.decoded, n.played, n.ringback),
                key: Key('call-sound-${call.id}'),
                style: Theme.of(context).textTheme.bodySmall,
              ),
              if (n.stalled case final stage?)
                Text(s.callSoundStalled(stage), key: Key('call-stalled-${call.id}'), style: TextStyle(color: Theme.of(context).colorScheme.error)),
              for (final e in [?n.micError, ?n.speakerError])
                Text(e, style: TextStyle(color: Theme.of(context).colorScheme.error)),
            ],
            // where the call's picture stops on this device, when a stage stalls or its camera or picture would not start
            if (call.pictures case final p? when p.stalled != null || p.errors != null) ...[
              Text(
                s.callPictures(p.captured, p.sent, p.received, p.shown),
                key: Key('call-pictures-${call.id}'),
                style: Theme.of(context).textTheme.bodySmall,
              ),
              if (p.stalled case final stage?)
                Text(s.callPicturesStalled(stage), style: TextStyle(color: Theme.of(context).colorScheme.error)),
              // what would not start, kept for the call: the pop-up saying so is gone in seconds
              if (p.errors case final errors?)
                SelectableText(errors, key: Key('call-pictures-errors-${call.id}'), style: TextStyle(color: Theme.of(context).colorScheme.error)),
              // the decoder's own account, to read off a phone whose log cannot be reached
              if (p.report case final report?)
                SelectableText(report, key: Key('call-pictures-report-${call.id}'), style: Theme.of(context).textTheme.bodySmall),
            ],
            if (call.video && call.state.answered && !call.held) ...[
              const SizedBox(height: 12),
              _VideoArea(key: Key('video-${call.id}'), call: call, controller: controller),
            ],
            if (call.videoRefused && !call.video) ...[
              const SizedBox(height: 8),
              Text(s.callVideoRefused, key: Key('video-refused-${call.id}'), style: Theme.of(context).textTheme.bodySmall),
            ],
            const SizedBox(height: 12),
            Wrap(
              spacing: 8,
              runSpacing: 8,
              children: call.ringingHere
                  ? [
                      keyed('Enter', FilledButton.icon(onPressed: () => act(controller.answerOf(call)), icon: const Icon(Icons.call_outlined), label: Text(controller.answerLabel(s, call)))),
                      // a video call: the camera goes on only when the user says so
                      if (state.video && call.videoOffered)
                        FilledButton.tonalIcon(
                          key: Key('answer-video-${call.id}'),
                          onPressed: () async {
                            await controller.mobile?.requestCamera();
                            controller.run(
                              controller.canHoldFor(call)
                                  ? {'command': 'hold_and_answer', 'call': call.id, 'video': true}
                                  : {'command': 'answer_video', 'call': call.id},
                            );
                          },
                          icon: const Icon(Icons.videocam_outlined),
                          label: Text(s.callAnswerVideo),
                        ),
                      if (controller.canHoldFor(call))
                        OutlinedButton.icon(
                          key: Key('end-and-answer-${call.id}'),
                          onPressed: () => act('answer'),
                          icon: const Icon(Icons.phone_forwarded_outlined),
                          label: Text(s.callEndAndAnswer),
                        ),
                      keyed('Backspace', OutlinedButton.icon(onPressed: () => act('decline'), icon: const Icon(Icons.call_end), label: Text(s.callDecline))),
                    ]
                  : [
                      keyed('Backspace', FilledButton.icon(
                        onPressed: () => act('hangup'),
                        icon: const Icon(Icons.call_end),
                        label: Text(s.callHangUp),
                        style: FilledButton.styleFrom(
                          backgroundColor: Theme.of(context).colorScheme.error,
                          foregroundColor: Theme.of(context).colorScheme.onError,
                        ),
                      )),
                      // going on with a held call holds the one the user is on; one that waits for its answer cannot be
                      if (call.state.answered)
                        keyed('Shift+H', (call.held ? FilledButton.tonalIcon : OutlinedButton.icon)(
                          key: Key('hold-${call.id}'),
                          onPressed: call.held && controller.onAnother(call) && !controller.canHoldFor(call) ? null : () => act(call.held ? 'resume' : 'hold'),
                          icon: Icon(call.held ? Icons.play_arrow : Icons.pause),
                          label: Text(call.held ? (controller.onAnother(call) ? s.callSwap : s.callResume) : s.callHold),
                        )),
                      if (call.state.answered && !call.held)
                        keyed('M', OutlinedButton.icon(
                          onPressed: () => act(call.muted ? 'unmute' : 'mute'),
                          icon: Icon(call.muted ? Icons.mic_none : Icons.mic_off),
                          label: Text(call.muted ? s.callUnmute : s.callMute),
                        )),
                      // an audio call, where the app has video: ask the far end to add it (asking for the camera
                      // first on a phone); while the answer is awaited, the button says so
                      if (state.video && !call.video && call.state.answered && !call.held && !call.heldByThem)
                        OutlinedButton.icon(
                          key: Key('add-video-${call.id}'),
                          onPressed: call.videoAsked
                              ? null
                              : () async {
                                  await controller.mobile?.requestCamera();
                                  controller.run({'command': 'add_video', 'call': call.id});
                                },
                          icon: const Icon(Icons.videocam_outlined),
                          label: Text(call.videoAsked ? s.callVideoAsked : s.callAddVideo),
                        ),
                      if (call.video && call.state.answered && !call.held && !call.heldByThem)
                        OutlinedButton.icon(
                          key: Key('camera-${call.id}'),
                          onPressed: call.videoAsked && !call.camera
                              ? null
                              : () async {
                                  if (!call.camera) await controller.mobile?.requestCamera();
                                  controller.run({'command': 'camera', 'call': call.id, 'on': !call.camera});
                                },
                          icon: Icon(call.camera ? Icons.videocam_off_outlined : Icons.videocam_outlined),
                          label: Text(call.camera ? s.callCameraOff : s.callCameraOn),
                        ),
                      if (controller.system case final system?) AudioRouteButton(system: system),
                    ],
            ),
          ],
        ),
      ),
    );
  }
}

/// A video call's pictures: the far end's, in its own shape (a phone held upright sends a tall picture, a PC a wide
/// one; 4:3 until the first comes), at most 40% of the window high (240 to 540) so the call's card stays a card; this side's camera
/// in a corner while it sends, in its own shape. On a phone the camera is asked for when the call starts showing
/// video, and turned on once allowed (the core starts it with the call, which fails while the system has not said
/// yes).
class _VideoArea extends StatefulWidget {
  const _VideoArea({super.key, required this.call, required this.controller});
  final CallView call;
  final Controller controller;

  @override
  State<_VideoArea> createState() => _VideoAreaState();
}

class _VideoAreaState extends State<_VideoArea> {
  void _full(BuildContext context) => showVideoFullScreen(context, widget.controller, widget.call.id);

  /// The far end's picture's width over its height, and the self-view's.
  double _far = 4 / 3;
  double _self = 4 / 3;

  /// The self-view's longer side.
  static const _selfSide = 96.0;

  @override
  void initState() {
    super.initState();
    final mobile = widget.controller.mobile;
    // only for video this side chose: video the far end added turns no camera on here
    if (mobile != null && widget.call.cameraWanted && !widget.call.camera) {
      mobile.requestCamera().then((allowed) {
        if (allowed && mounted) widget.controller.run({'command': 'camera', 'call': widget.call.id, 'on': true});
      });
    }
  }

  @override
  Widget build(BuildContext context) => ValueListenableBuilder<int?>(
    valueListenable: fullScreenCall,
    // shown full screen: not here as well (one texture per tile)
    builder: (context, full, _) => full == widget.call.id ? const SizedBox.shrink() : _area(context),
  );

  Widget _area(BuildContext context) {
    final s = Strings.of(context);
    // neither camera on: no picture to show, so no room kept for one
    if (!widget.call.farVideo && !widget.call.camera) return const SizedBox.shrink(key: Key('video-none'));
    final far = VideoTile(
      key: const Key('video-far'),
      stream: widget.call.id,
      onAspect: (a) => setState(() => _far = a),
    );
    final self = VideoTile(
      key: const Key('video-self'),
      stream: null,
      mirror: true,
      onAspect: (a) => setState(() => _self = a),
    );
    final (selfWidth, selfHeight) = _self >= 1 ? (_selfSide, _selfSide / _self) : (_selfSide * _self, _selfSide);
    final maxHeight = (MediaQuery.sizeOf(context).height * 0.4).clamp(240.0, 540.0);
    return Align(
      alignment: AlignmentDirectional.centerStart,
      child: ConstrainedBox(
        constraints: BoxConstraints(maxHeight: maxHeight),
        child: AspectRatio(
          aspectRatio: _far,
          child: ClipRRect(
            borderRadius: BorderRadius.circular(8),
            child: Stack(
              children: [
                Positioned.fill(
                  child: GestureDetector(
                    onDoubleTap: () => _full(context),
                    child: Stack(
                      fit: StackFit.expand,
                      children: [
                        far,
                        // their camera off: dark, not the last picture that came
                        if (!widget.call.farVideo) NoFarVideo(key: const Key('video-far-off'), label: s.callFarCameraOff),
                      ],
                    ),
                  ),
                ),
                if (widget.call.camera) Positioned(right: 8, bottom: 8, width: selfWidth, height: selfHeight, child: self),
                Positioned(
                  right: 4,
                  top: 4,
                  child: IconButton(
                    key: Key('video-full-${widget.call.id}'),
                    tooltip: s.callFullScreen,
                    style: IconButton.styleFrom(backgroundColor: Colors.black45, foregroundColor: Colors.white),
                    onPressed: () => _full(context),
                    icon: const Icon(Icons.fullscreen),
                  ),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

/// Where the call's audio goes, on a phone (app plan A5c, as Anvil's U4c): a speaker switch when the earpiece and the
/// speaker are all there is; with Bluetooth or a headset too, the route in use, opening the list to choose from. Nothing
/// until the system says what there is.
class AudioRouteButton extends StatelessWidget {
  const AudioRouteButton({super.key, required this.system});
  final SystemCalls system;

  static IconData icon(AudioRoute route) => switch (route) {
    AudioRoute.earpiece => Icons.phone_in_talk,
    AudioRoute.speaker => Icons.volume_up,
    AudioRoute.bluetooth => Icons.bluetooth_audio,
    AudioRoute.wired => Icons.headset,
  };

  static String label(Strings s, AudioRoutes routes, AudioRoute route) => switch (route) {
    AudioRoute.earpiece => s.routeEarpiece,
    AudioRoute.speaker => s.routeSpeaker,
    AudioRoute.bluetooth => routes.bluetoothName ?? s.routeBluetooth,
    AudioRoute.wired => s.routeWired,
  };

  @override
  Widget build(BuildContext context) {
    final s = Strings.of(context);
    return ValueListenableBuilder<AudioRoutes?>(
      valueListenable: system.routes,
      builder: (context, routes, _) {
        if (routes == null || routes.available.length < 2) return const SizedBox.shrink();
        if (routes.justSpeaker) {
          final on = routes.current == AudioRoute.speaker;
          void onPressed() => system.setRoute(on ? AudioRoute.earpiece : AudioRoute.speaker);
          return on
              ? FilledButton.tonalIcon(
                  key: const Key('speaker-route'),
                  onPressed: onPressed,
                  icon: const Icon(Icons.volume_up),
                  label: Text(s.routeSpeaker),
                )
              : OutlinedButton.icon(
                  key: const Key('speaker-route'),
                  onPressed: onPressed,
                  icon: const Icon(Icons.volume_up),
                  label: Text(s.routeSpeaker),
                );
        }
        return OutlinedButton.icon(
          key: const Key('audio-route'),
          icon: Icon(icon(routes.current)),
          label: Text(label(s, routes, routes.current)),
          onPressed: () => showModalBottomSheet<void>(
            context: context,
            builder: (context) => SafeArea(
              child: Column(
                mainAxisSize: MainAxisSize.min,
                children: [
                  for (final route in routes.available)
                    ListTile(
                      key: Key('route-${route.name}'),
                      leading: Icon(icon(route)),
                      title: Text(label(s, routes, route)),
                      trailing: route == routes.current ? const Icon(Icons.check) : null,
                      onTap: () {
                        Navigator.of(context).pop();
                        system.setRoute(route);
                      },
                    ),
                ],
              ),
            ),
          ),
        );
      },
    );
  }
}

/// [child], and [message] said by a screen reader when it first shows and whenever it changes (an announcement, not a
/// live region: the text keeps its own place in the screen's semantics).
class Announced extends StatefulWidget {
  const Announced(this.message, {super.key, required this.child});
  final String message;
  final Widget child;

  @override
  State<Announced> createState() => _AnnouncedState();
}

class _AnnouncedState extends State<Announced> {
  void _say() {
    final view = View.of(context);
    SemanticsService.sendAnnouncement(view, widget.message, Directionality.of(context));
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (!_said) {
      _said = true;
      _say();
    }
  }

  bool _said = false;

  @override
  void didUpdateWidget(Announced old) {
    super.didUpdateWidget(old);
    if (old.message != widget.message) _say();
  }

  @override
  Widget build(BuildContext context) => widget.child;
}
