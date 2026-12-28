import 'dart:async';

import 'package:dsip_app/src/mobile/platform.dart';

import 'fake_client.dart';

/// The phone around the app, as a log of what it was told and a way for a test to act at the system's call screen.
class FakeMobile implements MobilePlatform {
  FakeMobile({this.allow = true, this.client, this.systemFollowsCore = false});
  final bool allow;

  @override
  final bool systemFollowsCore;

  /// When given, the log says whether the app had started yet.
  final FakeClient? client;
  final log = <String>[];
  final _events = StreamController<SystemCallEvent>.broadcast();
  final _routes = StreamController<AudioRoutes>.broadcast();
  final _locked = StreamController<bool>.broadcast();

  /// Whether the phone is locked; [lock] changes it and tells the app.
  bool isLocked = false;

  void lock(bool on) {
    isLocked = on;
    _locked.add(on);
  }

  @override
  Future<bool> deviceLocked() async => isLocked;

  @override
  Stream<bool> get locked => _locked.stream;

  @override
  Future<void> unlock() async => log.add('unlock');

  /// Whether the system lets a call fill a locked phone's screen.
  bool callScreen = true;

  @override
  Future<bool> callScreenAllowed() async => callScreen;

  @override
  Future<void> openCallScreenSettings() async => log.add('call screen settings');

  /// Where the call's audio goes, as the system would say when asked (null: it does not know).
  AudioRoutes? routes;

  /// The routes the app asked for, in order.
  final routeSets = <AudioRoute>[];

  /// The proximity sensor's switch, each time the app flipped it.
  final proximity = <bool>[];

  /// Whether setting a route fails, as a system that refuses it.
  Object? routeFails;

  /// The system says the routes changed.
  void route(AudioRoutes routes) {
    this.routes = routes;
    _routes.add(routes);
  }

  String get _when => client?.started == null ? '' : ' after start';

  /// The user does something at the system's call screen.
  void act(SystemCallEvent event) => _events.add(event);

  @override
  Future<bool> requestMicrophone() async {
    log.add('requestMicrophone$_when');
    return allow;
  }

  @override
  Future<bool> requestCamera() async {
    log.add('requestCamera');
    return allow;
  }

  @override
  Future<void> startAudio() async => log.add('startAudio$_when');

  @override
  Future<void> reportIncoming(SystemCall call) async => log.add('incoming ${call.id} ${call.name} ${call.address}');

  @override
  Future<void> reportOutgoing(SystemCall call) async => log.add('outgoing ${call.id} ${call.name} ${call.address}');

  @override
  Future<void> reportConnected(int call) async => log.add('connected $call');

  @override
  Future<void> reportEnded(int call) async => log.add('ended $call');

  @override
  Stream<SystemCallEvent> get callEvents => _events.stream;

  @override
  Future<AudioRoutes?> audioRoutes() async => routes;

  @override
  Stream<AudioRoutes> get audioRouteChanges => _routes.stream;

  @override
  Future<void> setAudioRoute(AudioRoute route) async {
    if (routeFails != null) throw routeFails!;
    routeSets.add(route);
  }

  @override
  Future<void> setProximity(bool on) async => proximity.add(on);

  /// The messages told of by the system's own notification (Android); none where it has no such ([ownMessages]).
  final messagesTold = <(String conversation, String message, String name, String text)>[];
  bool ownMessages = false;

  @override
  Future<bool> tellMessage({required String conversation, required String message, required String name, required String text}) async {
    if (ownMessages) messagesTold.add((conversation, message, name, text));
    return ownMessages;
  }

  /// Where the app asked for a voice message to be heard, in order.
  final playedOn = <PlayOn?>[];

  /// A headset is connected: what plays is heard there, whatever is asked.
  bool headset = false;

  @override
  Future<String?> deviceName() async => 'Pixel 9';

  @override
  Future<PlayOn?> playOn(PlayOn? where) async {
    playedOn.add(where);
    return where != null && headset ? PlayOn.headset : where;
  }

  /// What the user tapped at the system, until the app takes it.
  String? tapped;
  final _opened = StreamController<void>.broadcast();

  /// The user taps a notification of the system's that opens [payload].
  void tap(String payload) {
    tapped = payload;
    _opened.add(null);
  }

  @override
  Future<String?> takeOpened() async {
    final t = tapped;
    tapped = null;
    return t;
  }

  @override
  Stream<void> get opened => _opened.stream;
}
