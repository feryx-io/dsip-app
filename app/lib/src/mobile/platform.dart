import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

/// A call as the system's call screen shows it.
class SystemCall {
  const SystemCall({required this.id, required this.name, required this.address});

  /// The app's call id.
  final int id;

  /// Who it is with, as a person reads it (a caller's claimed name, else the short DID).
  final String name;

  /// Their DID: the call's handle at the system (`dsip:` on Android).
  final String address;

  Map<String, Object> toMap() => {'id': id, 'name': name, 'address': address};
}

/// What happened at the system's call screen.
enum SystemCallAction {
  /// The system took the call (it rings, or shows as dialling).
  shown,

  /// The system would not take the call: `reason` says why.
  failed,

  /// The user answered, ended or muted the call there; or it is held, for another app's call too, or resumed.
  answer,
  end,
  mute,
  hold,
}

class SystemCallEvent {
  const SystemCallEvent(this.action, this.call, {this.on, this.reason});

  final SystemCallAction action;
  final int call;

  /// For `mute` and `hold`.
  final bool? on;

  /// For `failed`: `filtered` (Do Not Disturb, a blocked caller: the call should not ring), `busy` (another app's
  /// call, an emergency call, does not let it ring), `reset` (the system dropped its calls; they go on in the app), or
  /// `unavailable`.
  final String? reason;
}

/// Where a call's audio goes: the phone held to the ear, its loudspeaker, a Bluetooth headset or car, a headset on a
/// wire.
enum AudioRoute { earpiece, speaker, bluetooth, wired }

/// The routes a call may take now, and the one it takes.
class AudioRoutes {
  const AudioRoutes({required this.current, required this.available, this.bluetoothName});

  final AudioRoute current;
  final List<AudioRoute> available;

  /// The Bluetooth device's own name, when the system gives it.
  final String? bluetoothName;

  /// Only the earpiece and the speaker: a speaker switch is enough.
  bool get justSpeaker =>
      available.length == 2 && available.contains(AudioRoute.earpiece) && available.contains(AudioRoute.speaker);

  /// From the native side's `{current, available, bluetoothName}`; null when it names no route.
  static AudioRoutes? fromMap(Object? raw) {
    if (raw is! Map) return null;
    AudioRoute? route(Object? name) => AudioRoute.values.where((r) => r.name == name).firstOrNull;
    final current = route(raw['current']);
    if (current == null) return null;
    final available = [for (final r in (raw['available'] as List? ?? const [])) ?route(r)];
    return AudioRoutes(
      current: current,
      available: available.contains(current) ? available : [...available, current],
      bluetoothName: raw['bluetoothName'] as String?,
    );
  }

  @override
  bool operator ==(Object other) =>
      other is AudioRoutes &&
      other.current == current &&
      listEquals(other.available, available) &&
      other.bluetoothName == bluetoothName;

  @override
  int get hashCode => Object.hash(current, Object.hashAll(available), bluetoothName);
}

/// Where a phone plays a voice message.
enum PlayOn { speaker, earpiece, headset }

/// The phone around the app on Android and iOS (app plan A5): what the app asks of the system there (the microphone,
/// the audio session, where a call's audio goes, the proximity sensor), and the system's own call screen (CallKit,
/// Android's Telecom), which shows the app's calls and hands back what the user does there.
/// None on a desktop and in the screens' tests. As Anvil's U4b, without hold and keys, which DSIP's calls do not have.
abstract class MobilePlatform {
  /// Ask for the microphone (and, where the system asks separately, to show the call's notification) if the system has
  /// not been asked yet; whether the app may use the microphone.
  Future<bool> requestMicrophone();

  /// Ask for the camera, for a video call, if the system has not been asked yet; whether the app may use it.
  Future<bool> requestCamera();

  /// Set the system's audio up for calls (iOS: play and record, voice chat), before the app starts.
  Future<void> startAudio();

  /// Whether the system's call screen follows the Rust core itself, Dart or not (Telecom on Android, A5d-2; CallKit on
  /// iOS, A5d-3: a push starts the app with no Flutter running): Dart then reports no calls and acts on nothing done
  /// there.
  bool get systemFollowsCore;

  /// A call ringing in, for the system to ring and show.
  Future<void> reportIncoming(SystemCall call);

  /// A call the user placed, for the system to show as dialling.
  Future<void> reportOutgoing(SystemCall call);

  /// The call was answered.
  Future<void> reportConnected(int call);

  /// The call is over.
  Future<void> reportEnded(int call);

  /// What the user does at the system's call screen.
  Stream<SystemCallEvent> get callEvents;

  /// The routes a call's audio may take, as the system has them now (none known: null), and each change to them
  /// (A5c).
  Future<AudioRoutes?> audioRoutes();
  Stream<AudioRoutes> get audioRouteChanges;

  /// Send the call's audio this way.
  Future<void> setAudioRoute(AudioRoute route);

  /// Tell of a message by the system's own notification, with its Reply and Mark as read (Android): what the user does
  /// there goes to the core without Dart. Whether there is such a notification.
  Future<bool> tellMessage({required String conversation, required String message, required String name, required String text});

  /// Where a voice message or voicemail played now is heard ([PlayOn.speaker] or [PlayOn.earpiece]; a headset when one is
  /// connected, whichever is asked), or null when it has ended. Where it goes; null when the system did not say.
  Future<PlayOn?> playOn(PlayOn? where);

  /// What the phone is called (its model), for the identity's list of its devices; null when the system does not say.
  Future<String?> deviceName();

  /// Turn the screen off while the phone is held to the ear (a call on the earpiece), or stop.
  Future<void> setProximity(bool on);

  /// What the user tapped at the system to come here, once (an alert's payload, as [Alert.payload]:
  /// `conversation:<group>`): a notification the system showed for the core while no screen of the app ran. Null when
  /// nothing was.
  Future<String?> takeOpened();

  /// Each time there is something for [takeOpened] while the app runs.
  Stream<void> get opened;

  /// Whether the phone is locked (behind a PIN, pattern, password or biometric) while the app shows, as it does over
  /// the lock screen for a call: the app then shows its calls and nothing else.
  Future<bool> deviceLocked();

  /// Each time [deviceLocked] may have changed, with what it is now.
  Stream<bool> get locked;

  /// Ask the system to have the user unlock the phone.
  Future<void> unlock();

  /// Whether a call ringing in may fill a locked phone's screen. Android 14 and later have a setting for it, which may
  /// be off: the call is then a notification only, and unlocking the phone does not show the app.
  Future<bool> callScreenAllowed();

  /// Open the system's page with that setting.
  Future<void> openCallScreenSettings();
}

/// The app's own channel to `MainActivity` (Kotlin) and `AppDelegate` (Swift).
class NativeMobile implements MobilePlatform {
  /// One for the app: the channel has one handler for what the system says.
  factory NativeMobile() => _instance;

  NativeMobile._() {
    _channel.setMethodCallHandler(_fromSystem);
  }

  static final _instance = NativeMobile._();
  static const _channel = MethodChannel('dsip/mobile');
  final _events = StreamController<SystemCallEvent>.broadcast();
  final _routes = StreamController<AudioRoutes>.broadcast();
  final _opened = StreamController<void>.broadcast();
  final _locked = StreamController<bool>.broadcast();

  static bool get supported => !kIsWeb && (Platform.isAndroid || Platform.isIOS);

  @override
  Future<bool> requestMicrophone() async => await _channel.invokeMethod<bool>('requestMicrophone') ?? false;

  @override
  Future<bool> requestCamera() async {
    try {
      return await _channel.invokeMethod<bool>('requestCamera') ?? false;
    } on MissingPluginException {
      return false; // a system without video calls (iOS, for now)
    }
  }

  @override
  Future<void> startAudio() => _channel.invokeMethod<void>('startAudio');

  @override
  bool get systemFollowsCore => supported;

  @override
  Future<void> reportIncoming(SystemCall call) => _channel.invokeMethod<void>('reportIncoming', call.toMap());

  @override
  Future<void> reportOutgoing(SystemCall call) => _channel.invokeMethod<void>('reportOutgoing', call.toMap());

  @override
  Future<void> reportConnected(int call) => _channel.invokeMethod<void>('reportConnected', {'id': call});

  @override
  Future<void> reportEnded(int call) => _channel.invokeMethod<void>('reportEnded', {'id': call});

  @override
  Stream<SystemCallEvent> get callEvents => _events.stream;

  @override
  Future<AudioRoutes?> audioRoutes() async => AudioRoutes.fromMap(await _channel.invokeMethod<Object>('audioRoutes'));

  @override
  Stream<AudioRoutes> get audioRouteChanges => _routes.stream;

  @override
  Future<void> setAudioRoute(AudioRoute route) => _channel.invokeMethod<void>('setAudioRoute', {'route': route.name});

  @override
  Future<bool> tellMessage({required String conversation, required String message, required String name, required String text}) async {
    try {
      final shown = await _channel.invokeMethod<bool>(
        'tellMessage',
        {'conversation': conversation, 'message': message, 'name': name, 'text': text},
      );
      return shown ?? false;
    } on MissingPluginException {
      return false;
    }
  }

  @override
  Future<PlayOn?> playOn(PlayOn? where) async {
    try {
      final to = await _channel.invokeMethod<String>('playOn', {'where': where?.name});
      return PlayOn.values.where((p) => p.name == to).firstOrNull;
    } on MissingPluginException {
      return null;
    }
  }

  @override
  Future<String?> deviceName() async {
    try {
      return await _channel.invokeMethod<String>('deviceName');
    } on MissingPluginException {
      return null;
    }
  }

  @override
  Future<void> setProximity(bool on) => _channel.invokeMethod<void>('setProximity', {'on': on});

  @override
  Future<String?> takeOpened() async {
    try {
      return await _channel.invokeMethod<String>('takeOpened');
    } on MissingPluginException {
      return null; // a system whose notifications are Dart's own (iOS, for now)
    }
  }

  @override
  Stream<void> get opened => _opened.stream;

  @override
  Future<bool> deviceLocked() async {
    try {
      return await _channel.invokeMethod<bool>('deviceLocked') ?? false;
    } on MissingPluginException {
      return false; // a system that does not show the app over its lock screen (iOS: CallKit's own screen does)
    }
  }

  @override
  Stream<bool> get locked => _locked.stream;

  @override
  Future<void> unlock() async {
    try {
      await _channel.invokeMethod<void>('unlock');
    } on MissingPluginException {
      // nothing to ask
    }
  }

  @override
  Future<bool> callScreenAllowed() async {
    try {
      return await _channel.invokeMethod<bool>('callScreenAllowed') ?? true;
    } on MissingPluginException {
      return true; // a system without the setting (iOS: CallKit's own screen shows the call)
    }
  }

  @override
  Future<void> openCallScreenSettings() async {
    try {
      await _channel.invokeMethod<void>('openCallScreenSettings');
    } on MissingPluginException {
      // no such page
    }
  }

  /// From the native side: `locked` (what [deviceLocked] is now), `opened` (there is something for [takeOpened]), `audioRoutes` (`{current, available, bluetoothName}`) at each change of route, and
  /// `callEvent` (`{action, id, on?, reason?}`).
  Future<void> _fromSystem(MethodCall call) async {
    if (call.method == 'audioRoutes') {
      final routes = AudioRoutes.fromMap(call.arguments);
      if (routes != null) _routes.add(routes);
      return;
    }
    if (call.method == 'opened') {
      _opened.add(null);
      return;
    }
    if (call.method == 'locked') {
      _locked.add(call.arguments == true);
      return;
    }
    if (call.method != 'callEvent') return;
    final m = Map<String, Object?>.from(call.arguments as Map);
    final action = SystemCallAction.values.where((a) => a.name == m['action']).firstOrNull;
    if (action == null) return;
    _events.add(
      SystemCallEvent(action, (m['id'] as num).toInt(), on: m['on'] as bool?, reason: m['reason'] as String?),
    );
  }
}
