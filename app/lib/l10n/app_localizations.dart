import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_localizations/flutter_localizations.dart';
import 'package:intl/intl.dart' as intl;

import 'app_localizations_en.dart';

// ignore_for_file: type=lint

/// Callers can lookup localized strings with an instance of Strings
/// returned by `Strings.of(context)`.
///
/// Applications need to include `Strings.delegate()` in their app's
/// `localizationDelegates` list, and the locales they support in the app's
/// `supportedLocales` list. For example:
///
/// ```dart
/// import 'l10n/app_localizations.dart';
///
/// return MaterialApp(
///   localizationsDelegates: Strings.localizationsDelegates,
///   supportedLocales: Strings.supportedLocales,
///   home: MyApplicationHome(),
/// );
/// ```
///
/// ## Update pubspec.yaml
///
/// Please make sure to update your pubspec.yaml to include the following
/// packages:
///
/// ```yaml
/// dependencies:
///   # Internationalization support.
///   flutter_localizations:
///     sdk: flutter
///   intl: any # Use the pinned version from flutter_localizations
///
///   # Rest of dependencies
/// ```
///
/// ## iOS Applications
///
/// iOS applications define key application metadata, including supported
/// locales, in an Info.plist file that is built into the application bundle.
/// To configure the locales supported by your app, you’ll need to edit this
/// file.
///
/// First, open your project’s ios/Runner.xcworkspace Xcode workspace file.
/// Then, in the Project Navigator, open the Info.plist file under the Runner
/// project’s Runner folder.
///
/// Next, select the Information Property List item, select Add Item from the
/// Editor menu, then select Localizations from the pop-up menu.
///
/// Select and expand the newly-created Localizations item then, for each
/// locale your application supports, add a new item and select the locale
/// you wish to add from the pop-up menu in the Value field. This list should
/// be consistent with the languages listed in the Strings.supportedLocales
/// property.
abstract class Strings {
  Strings(String locale)
    : localeName = intl.Intl.canonicalizedLocale(locale.toString());

  final String localeName;

  static Strings of(BuildContext context) {
    return Localizations.of<Strings>(context, Strings)!;
  }

  static const LocalizationsDelegate<Strings> delegate = _StringsDelegate();

  /// A list of this localizations delegate along with the default localizations
  /// delegates.
  ///
  /// Returns a list of localizations delegates containing this delegate along with
  /// GlobalMaterialLocalizations.delegate, GlobalCupertinoLocalizations.delegate,
  /// and GlobalWidgetsLocalizations.delegate.
  ///
  /// Additional delegates can be added by appending to this list in
  /// MaterialApp. This list does not have to be used at all if a custom list
  /// of delegates is preferred or required.
  static const List<LocalizationsDelegate<dynamic>> localizationsDelegates =
      <LocalizationsDelegate<dynamic>>[
        delegate,
        GlobalMaterialLocalizations.delegate,
        GlobalCupertinoLocalizations.delegate,
        GlobalWidgetsLocalizations.delegate,
      ];

  /// A list of this localizations delegate's supported locales.
  static const List<Locale> supportedLocales = <Locale>[
    Locale('en'),
    Locale('en', 'XA'),
  ];

  /// No description provided for @appName.
  ///
  /// In en, this message translates to:
  /// **'DSIP'**
  String get appName;

  /// No description provided for @firstRunTitle.
  ///
  /// In en, this message translates to:
  /// **'Welcome to DSIP'**
  String get firstRunTitle;

  /// No description provided for @startFailedTitle.
  ///
  /// In en, this message translates to:
  /// **'DSIP did not start'**
  String get startFailedTitle;

  /// No description provided for @startFailedRetry.
  ///
  /// In en, this message translates to:
  /// **'Try again'**
  String get startFailedRetry;

  /// No description provided for @firstRunIntro.
  ///
  /// In en, this message translates to:
  /// **'Your identity is yours: a key on this device, not an account on a server. Make one, or use one you already have.'**
  String get firstRunIntro;

  /// No description provided for @firstRunSetUpAgain.
  ///
  /// In en, this message translates to:
  /// **'This device had joined your identity in an earlier version of DSIP, and that could not be carried over to this one. Join again from the device that holds your identity, or restore it from your recovery code. What was here before is kept in a folder beside the identity folder.'**
  String get firstRunSetUpAgain;

  /// No description provided for @firstRunNew.
  ///
  /// In en, this message translates to:
  /// **'Make an identity'**
  String get firstRunNew;

  /// No description provided for @firstRunExisting.
  ///
  /// In en, this message translates to:
  /// **'Use an identity folder'**
  String get firstRunExisting;

  /// No description provided for @firstRunName.
  ///
  /// In en, this message translates to:
  /// **'Your name'**
  String get firstRunName;

  /// No description provided for @firstRunNameHint.
  ///
  /// In en, this message translates to:
  /// **'What others see when you call or write (they are told it is your claim)'**
  String get firstRunNameHint;

  /// No description provided for @firstRunNameNeeded.
  ///
  /// In en, this message translates to:
  /// **'Enter your name.'**
  String get firstRunNameNeeded;

  /// No description provided for @firstRunFolder.
  ///
  /// In en, this message translates to:
  /// **'Identity folder'**
  String get firstRunFolder;

  /// No description provided for @firstRunFolderHint.
  ///
  /// In en, this message translates to:
  /// **'A folder made by dsip-app init or dsip identity init'**
  String get firstRunFolderHint;

  /// No description provided for @firstRunFolderNeeded.
  ///
  /// In en, this message translates to:
  /// **'Enter the identity folder.'**
  String get firstRunFolderNeeded;

  /// No description provided for @firstRunRestore.
  ///
  /// In en, this message translates to:
  /// **'Restore from a backup'**
  String get firstRunRestore;

  /// No description provided for @firstRunJoin.
  ///
  /// In en, this message translates to:
  /// **'Join another device'**
  String get firstRunJoin;

  /// No description provided for @firstRunJoinIntro.
  ///
  /// In en, this message translates to:
  /// **'On a device that has your identity, open Settings, Add a device, with both devices on the same network. With a phone, scan this code there. With a computer, scan the code it shows from here. Compare the check code when it asks. Both devices need version 0.12.1 or later.'**
  String get firstRunJoinIntro;

  /// No description provided for @firstRunJoinCode.
  ///
  /// In en, this message translates to:
  /// **'Join code'**
  String get firstRunJoinCode;

  /// No description provided for @firstRunJoinCopy.
  ///
  /// In en, this message translates to:
  /// **'Copy for a device on another network'**
  String get firstRunJoinCopy;

  /// No description provided for @firstRunJoinCopied.
  ///
  /// In en, this message translates to:
  /// **'Copied. Paste it on the other device, then paste the welcome code it gives here.'**
  String get firstRunJoinCopied;

  /// No description provided for @firstRunCheckCode.
  ///
  /// In en, this message translates to:
  /// **'Check code: {check}'**
  String firstRunCheckCode(String check);

  /// No description provided for @firstRunWelcome.
  ///
  /// In en, this message translates to:
  /// **'Welcome code'**
  String get firstRunWelcome;

  /// No description provided for @firstRunWelcomeHint.
  ///
  /// In en, this message translates to:
  /// **'What the other device gives once it has the join code: it arrives by itself, or is pasted here'**
  String get firstRunWelcomeHint;

  /// No description provided for @firstRunWelcomeNeeded.
  ///
  /// In en, this message translates to:
  /// **'Paste the welcome code from the other device.'**
  String get firstRunWelcomeNeeded;

  /// No description provided for @firstRunCode.
  ///
  /// In en, this message translates to:
  /// **'Recovery code'**
  String get firstRunCode;

  /// No description provided for @firstRunCodeHint.
  ///
  /// In en, this message translates to:
  /// **'DSIP1-… as you wrote it down or saved it, or the backup file\'s text'**
  String get firstRunCodeHint;

  /// No description provided for @firstRunCodeNeeded.
  ///
  /// In en, this message translates to:
  /// **'Enter the recovery code.'**
  String get firstRunCodeNeeded;

  /// No description provided for @backupPassphrase.
  ///
  /// In en, this message translates to:
  /// **'Passphrase'**
  String get backupPassphrase;

  /// No description provided for @backupPassphraseNeeded.
  ///
  /// In en, this message translates to:
  /// **'Enter the passphrase.'**
  String get backupPassphraseNeeded;

  /// No description provided for @firstRunServer.
  ///
  /// In en, this message translates to:
  /// **'Server'**
  String get firstRunServer;

  /// No description provided for @firstRunServerHint.
  ///
  /// In en, this message translates to:
  /// **'Where your relay and mailbox are found, such as feryx.io. You can change them later in Settings.'**
  String get firstRunServerHint;

  /// No description provided for @firstRunServerNeeded.
  ///
  /// In en, this message translates to:
  /// **'Enter a server, such as feryx.io.'**
  String get firstRunServerNeeded;

  /// No description provided for @firstRunByHand.
  ///
  /// In en, this message translates to:
  /// **'Enter the relay and mailbox yourself'**
  String get firstRunByHand;

  /// No description provided for @firstRunByServer.
  ///
  /// In en, this message translates to:
  /// **'Use a server instead'**
  String get firstRunByServer;

  /// No description provided for @firstRunServersFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not get the servers from {server}: {reason}'**
  String firstRunServersFailed(String server, String reason);

  /// No description provided for @firstRunRelay.
  ///
  /// In en, this message translates to:
  /// **'Relay'**
  String get firstRunRelay;

  /// No description provided for @firstRunRelayHint.
  ///
  /// In en, this message translates to:
  /// **'wss://relay.example.com:8443/dsip'**
  String get firstRunRelayHint;

  /// No description provided for @firstRunRelayNeeded.
  ///
  /// In en, this message translates to:
  /// **'Enter a relay address starting with wss://.'**
  String get firstRunRelayNeeded;

  /// No description provided for @firstRunMailbox.
  ///
  /// In en, this message translates to:
  /// **'Mailbox (for messages, optional)'**
  String get firstRunMailbox;

  /// No description provided for @firstRunMailboxHint.
  ///
  /// In en, this message translates to:
  /// **'wss://mailbox.example.com:9443/dsip'**
  String get firstRunMailboxHint;

  /// No description provided for @firstRunMailboxDid.
  ///
  /// In en, this message translates to:
  /// **'Mailbox DID'**
  String get firstRunMailboxDid;

  /// No description provided for @firstRunMailboxDidNeeded.
  ///
  /// In en, this message translates to:
  /// **'A mailbox needs its DID too.'**
  String get firstRunMailboxDidNeeded;

  /// No description provided for @firstRunHints.
  ///
  /// In en, this message translates to:
  /// **'Hints node'**
  String get firstRunHints;

  /// No description provided for @firstRunHintsNeeded.
  ///
  /// In en, this message translates to:
  /// **'Messages need a hints node too: without one, nobody can find your mailbox.'**
  String get firstRunHintsNeeded;

  /// No description provided for @firstRunHintsBad.
  ///
  /// In en, this message translates to:
  /// **'Enter a hints node address starting with https://.'**
  String get firstRunHintsBad;

  /// No description provided for @firstRunHintsPlain.
  ///
  /// In en, this message translates to:
  /// **'Use an https:// address. Over http://, anyone on the network can see whom you look up; it is accepted only for a node on your own network.'**
  String get firstRunHintsPlain;

  /// No description provided for @firstRunHintsHint.
  ///
  /// In en, this message translates to:
  /// **'https://hints.example.com'**
  String get firstRunHintsHint;

  /// No description provided for @firstRunStart.
  ///
  /// In en, this message translates to:
  /// **'Start'**
  String get firstRunStart;

  /// No description provided for @firstRunFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not start: {reason}'**
  String firstRunFailed(String reason);

  /// No description provided for @navCalls.
  ///
  /// In en, this message translates to:
  /// **'Calls'**
  String get navCalls;

  /// No description provided for @navMe.
  ///
  /// In en, this message translates to:
  /// **'Me'**
  String get navMe;

  /// No description provided for @callTo.
  ///
  /// In en, this message translates to:
  /// **'Identity to call'**
  String get callTo;

  /// No description provided for @callToHint.
  ///
  /// In en, this message translates to:
  /// **'did:dsip:… or did:web:…'**
  String get callToHint;

  /// No description provided for @callButton.
  ///
  /// In en, this message translates to:
  /// **'Call'**
  String get callButton;

  /// No description provided for @callAnswer.
  ///
  /// In en, this message translates to:
  /// **'Answer'**
  String get callAnswer;

  /// Button for a call ringing in while the user is on another: that one ends, and this one is answered.
  ///
  /// In en, this message translates to:
  /// **'End call & answer'**
  String get callEndAndAnswer;

  /// Button for a call ringing in while the user is on another: that one is put on hold, and this one is answered.
  ///
  /// In en, this message translates to:
  /// **'Hold & answer'**
  String get callHoldAndAnswer;

  /// No description provided for @callHold.
  ///
  /// In en, this message translates to:
  /// **'Hold'**
  String get callHold;

  /// No description provided for @callResume.
  ///
  /// In en, this message translates to:
  /// **'Resume'**
  String get callResume;

  /// Button on a held call while the user is on another: this one is resumed, and the other is put on hold.
  ///
  /// In en, this message translates to:
  /// **'Switch to this call'**
  String get callSwap;

  /// No description provided for @callHeld.
  ///
  /// In en, this message translates to:
  /// **'On hold'**
  String get callHeld;

  /// No description provided for @callHeldByThem.
  ///
  /// In en, this message translates to:
  /// **'They put you on hold'**
  String get callHeldByThem;

  /// No description provided for @callHeldBoth.
  ///
  /// In en, this message translates to:
  /// **'On hold, by both of you'**
  String get callHeldBoth;

  /// Under the name of someone who calls while the user is on another call.
  ///
  /// In en, this message translates to:
  /// **'Answering ends the call you are on.'**
  String get callSecond;

  /// No description provided for @callAnswerVideo.
  ///
  /// In en, this message translates to:
  /// **'Answer with video'**
  String get callAnswerVideo;

  /// No description provided for @callDecline.
  ///
  /// In en, this message translates to:
  /// **'Decline'**
  String get callDecline;

  /// No description provided for @callHangUp.
  ///
  /// In en, this message translates to:
  /// **'Hang up'**
  String get callHangUp;

  /// No description provided for @callMute.
  ///
  /// In en, this message translates to:
  /// **'Mute'**
  String get callMute;

  /// No description provided for @callUnmute.
  ///
  /// In en, this message translates to:
  /// **'Unmute'**
  String get callUnmute;

  /// No description provided for @callCalling.
  ///
  /// In en, this message translates to:
  /// **'Calling…'**
  String get callCalling;

  /// No description provided for @callWaiting.
  ///
  /// In en, this message translates to:
  /// **'Still trying to reach them…'**
  String get callWaiting;

  /// No description provided for @callRingingThere.
  ///
  /// In en, this message translates to:
  /// **'Ringing…'**
  String get callRingingThere;

  /// No description provided for @callRingingHere.
  ///
  /// In en, this message translates to:
  /// **'Incoming call'**
  String get callRingingHere;

  /// No description provided for @callRingingHereVideo.
  ///
  /// In en, this message translates to:
  /// **'Incoming video call'**
  String get callRingingHereVideo;

  /// No description provided for @callLookingUp.
  ///
  /// In en, this message translates to:
  /// **'Looking them up…'**
  String get callLookingUp;

  /// No description provided for @keyNotFoundTitle.
  ///
  /// In en, this message translates to:
  /// **'{name}\'s key was not found'**
  String keyNotFoundTitle(String name);

  /// No description provided for @keyNotFoundBody.
  ///
  /// In en, this message translates to:
  /// **'The app could not find the key that hides who is calling whom. It may be found if you try again in a moment.\n\nIf you call without it, whoever runs the servers the call goes through can read your name, who you call and your network address. What you say and show stays encrypted.'**
  String get keyNotFoundBody;

  /// No description provided for @callInClear.
  ///
  /// In en, this message translates to:
  /// **'Call without it'**
  String get callInClear;

  /// No description provided for @tryAgain.
  ///
  /// In en, this message translates to:
  /// **'Try again'**
  String get tryAgain;

  /// No description provided for @callInClearNotice.
  ///
  /// In en, this message translates to:
  /// **'The servers this call went through could read who called whom. What you say and show is encrypted.'**
  String get callInClearNotice;

  /// No description provided for @callAnswered.
  ///
  /// In en, this message translates to:
  /// **'In call'**
  String get callAnswered;

  /// No description provided for @callAnsweredBy.
  ///
  /// In en, this message translates to:
  /// **'Answered by {by}'**
  String callAnsweredBy(String by);

  /// A recent call's line under its name: why it ended, in words (one of the reason… messages).
  ///
  /// In en, this message translates to:
  /// **'{reason}'**
  String callEnded(String reason);

  /// No description provided for @callNoSound.
  ///
  /// In en, this message translates to:
  /// **'No sound yet'**
  String get callNoSound;

  /// A call's sound counted on this device, stage by stage, to find where it stops: 20 ms frames from the microphone, frames sent, packets heard from the other side, packets decoded, frames played, ringback frames played.
  ///
  /// In en, this message translates to:
  /// **'Sound: mic {mic} · sent {sent} · heard {heard} · decoded {decoded} · played {played} · ringback {ringback}'**
  String callSound(
    int mic,
    int sent,
    int heard,
    int decoded,
    int played,
    int ringback,
  );

  /// Shown when a stage of a call's sound stopped counting: stage is the counter's name as in callSound, untranslated (mic, sent, heard, decoded, played or ringback).
  ///
  /// In en, this message translates to:
  /// **'Sound stops at: {stage}'**
  String callSoundStalled(String stage);

  /// Button on a video call's picture: show the call filling the screen.
  ///
  /// In en, this message translates to:
  /// **'Full screen'**
  String get callFullScreen;

  /// Button on a video call shown full screen: back to the app.
  ///
  /// In en, this message translates to:
  /// **'Exit full screen'**
  String get callExitFullScreen;

  /// A video call's pictures counted on this device, stage by stage, to find where they stop: pictures from the camera, frames sent, frames received from the other side, pictures shown.
  ///
  /// In en, this message translates to:
  /// **'Video: camera {captured} · sent {sent} · received {received} · shown {shown}'**
  String callPictures(int captured, int sent, int received, int shown);

  /// Shown when a stage of a call's video stopped counting: stage is the counter's name, untranslated (captured, sent or shown).
  ///
  /// In en, this message translates to:
  /// **'Video stops at: {stage}'**
  String callPicturesStalled(String stage);

  /// Heading of the introduction a new contact sent, shown on top of the conversation with them once accepted; its text follows.
  ///
  /// In en, this message translates to:
  /// **'{name} introduced themselves'**
  String introductionTheirs(String name);

  /// Heading of the introduction this user sent, shown on top of the conversation with someone who accepted it; its text follows.
  ///
  /// In en, this message translates to:
  /// **'You introduced yourself'**
  String get introductionYours;

  /// Button beside Call that places a video call to the identity typed in.
  ///
  /// In en, this message translates to:
  /// **'Video call'**
  String get callVideoButton;

  /// In the list of recent calls, before how a call ended: it was a call with sound only.
  ///
  /// In en, this message translates to:
  /// **'Audio call'**
  String get callKindAudio;

  /// In the list of recent calls, before how a call ended: it was a call with video.
  ///
  /// In en, this message translates to:
  /// **'Video call'**
  String get callKindVideo;

  /// Button or menu entry on a recent call: call that person again, with video.
  ///
  /// In en, this message translates to:
  /// **'Call back with video'**
  String get callBackVideo;

  /// Menu entry or button on a contact, a recent call or a conversation: copies that person's identity (a did:… address) to the clipboard.
  ///
  /// In en, this message translates to:
  /// **'Copy address'**
  String get copyAddress;

  /// Button in a video call that turns this side's camera on.
  ///
  /// In en, this message translates to:
  /// **'Camera on'**
  String get callCameraOn;

  /// Button in a video call that turns this side's camera off.
  ///
  /// In en, this message translates to:
  /// **'Camera off'**
  String get callCameraOff;

  /// Button in an answered audio call that asks the other person to add video to the call.
  ///
  /// In en, this message translates to:
  /// **'Add video'**
  String get callAddVideo;

  /// Label of the disabled add-video button while the other person's app has not answered the request yet.
  ///
  /// In en, this message translates to:
  /// **'Asking for video…'**
  String get callVideoAsked;

  /// Shown in an audio call after this side asked to add video and the other person's app did not accept it.
  ///
  /// In en, this message translates to:
  /// **'They did not take video. The call goes on.'**
  String get callVideoRefused;

  /// Said to a screen reader for the dark box a video call shows in place of the other person's picture while none comes.
  ///
  /// In en, this message translates to:
  /// **'Their camera is off'**
  String get callFarCameraOff;

  /// Shown on a call whose audio and video keys were made with a post-quantum secret from each side, so a recording of the call cannot be opened later by breaking today's key exchange.
  ///
  /// In en, this message translates to:
  /// **'Post-quantum media keys'**
  String get callPqMedia;

  /// Shown on a call once its sound and picture are encrypted: the cipher on the media (AES-256-GCM) and the handshake that agreed its keys (DTLS 1.2 and its cipher suite). Both are technical names and are not translated.
  ///
  /// In en, this message translates to:
  /// **'Encrypted with {cipher}. Keys agreed by {exchange}.'**
  String callEncryption(String cipher, String exchange);

  /// No description provided for @callVia.
  ///
  /// In en, this message translates to:
  /// **'Through {relay}'**
  String callVia(String relay);

  /// No description provided for @callsNone.
  ///
  /// In en, this message translates to:
  /// **'No calls. Enter an identity above to call it.'**
  String get callsNone;

  /// No description provided for @callsRecent.
  ///
  /// In en, this message translates to:
  /// **'Recent'**
  String get callsRecent;

  /// No description provided for @meIdentity.
  ///
  /// In en, this message translates to:
  /// **'Identity'**
  String get meIdentity;

  /// No description provided for @meDevice.
  ///
  /// In en, this message translates to:
  /// **'This device'**
  String get meDevice;

  /// No description provided for @meRelay.
  ///
  /// In en, this message translates to:
  /// **'Relay'**
  String get meRelay;

  /// No description provided for @meMailbox.
  ///
  /// In en, this message translates to:
  /// **'Mailbox'**
  String get meMailbox;

  /// No description provided for @meMailboxConnected.
  ///
  /// In en, this message translates to:
  /// **'Connected'**
  String get meMailboxConnected;

  /// No description provided for @meMailboxOffline.
  ///
  /// In en, this message translates to:
  /// **'Not connected'**
  String get meMailboxOffline;

  /// No description provided for @meMailboxNone.
  ///
  /// In en, this message translates to:
  /// **'None: calls only'**
  String get meMailboxNone;

  /// No description provided for @meCopy.
  ///
  /// In en, this message translates to:
  /// **'Copy'**
  String get meCopy;

  /// No description provided for @meCopied.
  ///
  /// In en, this message translates to:
  /// **'Copied'**
  String get meCopied;

  /// Heading on the Me screen above the user's profile card: the name and picture they can choose to send to people.
  ///
  /// In en, this message translates to:
  /// **'Your card'**
  String get cardTitle;

  /// Explains the profile card under its heading. 'Sealed' means encrypted to the other person.
  ///
  /// In en, this message translates to:
  /// **'Your name and a small picture, for the people you introduce yourself to or accept. It is sent sealed, so only they can read it, and only if you turn it on below.'**
  String get cardIntro;

  /// Switch, off by default: send the user's card along when they introduce themselves to someone.
  ///
  /// In en, this message translates to:
  /// **'Send with my introductions'**
  String get cardWithIntroductions;

  /// No description provided for @cardWithIntroductionsHint.
  ///
  /// In en, this message translates to:
  /// **'When you introduce yourself to someone whose app shows cards'**
  String get cardWithIntroductionsHint;

  /// Switch, off by default: send the user's card to someone whose request to message them they accept.
  ///
  /// In en, this message translates to:
  /// **'Send when I accept a request'**
  String get cardWithGrants;

  /// No description provided for @cardWithGrantsHint.
  ///
  /// In en, this message translates to:
  /// **'To the person whose request you accept, if their app shows cards'**
  String get cardWithGrantsHint;

  /// No description provided for @cardPictureUnreadable.
  ///
  /// In en, this message translates to:
  /// **'That file is not a picture this app can read.'**
  String get cardPictureUnreadable;

  /// Shown beside a profile card another person sent: the name on it is their own claim, which nobody checked (core §19.4 has it labelled as unverified). The wording says who chose it, without suggesting that something is wrong.
  ///
  /// In en, this message translates to:
  /// **'They chose the name “{name}”'**
  String cardClaimName(String name);

  /// As cardClaimName, when the card also carries the picture shown beside it.
  ///
  /// In en, this message translates to:
  /// **'They chose the name “{name}” and this picture'**
  String cardClaimNameAndPicture(String name);

  /// Shown beside a picture another person sent on their profile card, without a name: it is their own claim.
  ///
  /// In en, this message translates to:
  /// **'They chose this picture'**
  String get cardClaimPicture;

  /// No description provided for @commandFailed.
  ///
  /// In en, this message translates to:
  /// **'{reason}'**
  String commandFailed(String reason);

  /// No description provided for @appStopped.
  ///
  /// In en, this message translates to:
  /// **'The app stopped.'**
  String get appStopped;

  /// No description provided for @navMessages.
  ///
  /// In en, this message translates to:
  /// **'Messages'**
  String get navMessages;

  /// No description provided for @messagingOff.
  ///
  /// In en, this message translates to:
  /// **'Messaging is off: this app has no mailbox. Add one in its settings to message.'**
  String get messagingOff;

  /// Banner on Messages when the user's mailbox enrols only by admission code (an invitation code from the mailbox's operator) and has not enrolled them yet.
  ///
  /// In en, this message translates to:
  /// **'Your mailbox needs an admission code before it holds your messages. Enter the code you were given when you signed up.'**
  String get admissionRequired;

  /// Banner on Messages: the admission code was not one the mailbox issued, was already used, or expired.
  ///
  /// In en, this message translates to:
  /// **'The mailbox did not accept that code. Check it, or ask for a new one.'**
  String get admissionRefused;

  /// Banner on Messages: the mailbox refused too many admission codes from this device and is not looking at more for a while.
  ///
  /// In en, this message translates to:
  /// **'Too many codes tried. Try again in a few minutes.'**
  String get admissionRateLimited;

  /// Banner on Messages: the mailbox enrols by admission code but has no places left.
  ///
  /// In en, this message translates to:
  /// **'Your mailbox is full: it serves as many people as its operator allows. Contact its operator.'**
  String get admissionFull;

  /// Label of the field for the mailbox's admission code.
  ///
  /// In en, this message translates to:
  /// **'Admission code'**
  String get admissionCode;

  /// Button presenting the admission code to the mailbox.
  ///
  /// In en, this message translates to:
  /// **'Join'**
  String get admissionSubmit;

  /// No description provided for @messagingOffline.
  ///
  /// In en, this message translates to:
  /// **'Not connected to your mailbox: messages go out once it is back.'**
  String get messagingOffline;

  /// No description provided for @requestsTitle.
  ///
  /// In en, this message translates to:
  /// **'Asking to message you'**
  String get requestsTitle;

  /// No description provided for @requestFrom.
  ///
  /// In en, this message translates to:
  /// **'{name} (says they are)'**
  String requestFrom(String name);

  /// No description provided for @requestAccept.
  ///
  /// In en, this message translates to:
  /// **'Accept'**
  String get requestAccept;

  /// No description provided for @requestDecline.
  ///
  /// In en, this message translates to:
  /// **'Decline'**
  String get requestDecline;

  /// No description provided for @conversationsTitle.
  ///
  /// In en, this message translates to:
  /// **'Conversations'**
  String get conversationsTitle;

  /// No description provided for @conversationsNone.
  ///
  /// In en, this message translates to:
  /// **'No conversations yet. Introduce yourself to someone, and message them once they accept.'**
  String get conversationsNone;

  /// No description provided for @conversationGroup.
  ///
  /// In en, this message translates to:
  /// **'Group of {count}'**
  String conversationGroup(int count);

  /// No description provided for @conversationPending.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 message not yet at the hub} other{{count} messages not yet at the hub}}'**
  String conversationPending(int count);

  /// No description provided for @actionIntroduce.
  ///
  /// In en, this message translates to:
  /// **'Introduce yourself'**
  String get actionIntroduce;

  /// No description provided for @actionNewMessage.
  ///
  /// In en, this message translates to:
  /// **'New message'**
  String get actionNewMessage;

  /// No description provided for @actionNewGroup.
  ///
  /// In en, this message translates to:
  /// **'New group'**
  String get actionNewGroup;

  /// No description provided for @introduceTitle.
  ///
  /// In en, this message translates to:
  /// **'Introduce yourself'**
  String get introduceTitle;

  /// No description provided for @introduceTo.
  ///
  /// In en, this message translates to:
  /// **'Their identity'**
  String get introduceTo;

  /// No description provided for @introducePurpose.
  ///
  /// In en, this message translates to:
  /// **'Why you are writing'**
  String get introducePurpose;

  /// No description provided for @introducePurposeHint.
  ///
  /// In en, this message translates to:
  /// **'Only they can read it'**
  String get introducePurposeHint;

  /// No description provided for @introduceSent.
  ///
  /// In en, this message translates to:
  /// **'Asked. You can message them once they accept.'**
  String get introduceSent;

  /// No description provided for @newMessageTo.
  ///
  /// In en, this message translates to:
  /// **'To (an identity that accepted you)'**
  String get newMessageTo;

  /// No description provided for @newGroupMembers.
  ///
  /// In en, this message translates to:
  /// **'Members, one identity per line'**
  String get newGroupMembers;

  /// No description provided for @newGroupHint.
  ///
  /// In en, this message translates to:
  /// **'Each must have accepted you'**
  String get newGroupHint;

  /// No description provided for @send.
  ///
  /// In en, this message translates to:
  /// **'Send'**
  String get send;

  /// No description provided for @cancel.
  ///
  /// In en, this message translates to:
  /// **'Cancel'**
  String get cancel;

  /// No description provided for @messageHint.
  ///
  /// In en, this message translates to:
  /// **'Message'**
  String get messageHint;

  /// No description provided for @threadEmpty.
  ///
  /// In en, this message translates to:
  /// **'No messages yet.'**
  String get threadEmpty;

  /// In place of the message field, in a chat whose other person left it.
  ///
  /// In en, this message translates to:
  /// **'They left this chat. Introduce yourself to write to them again.'**
  String get threadClosed;

  /// Under the name on a contact someone shared in a conversation: says what the card is.
  ///
  /// In en, this message translates to:
  /// **'Contact'**
  String get sharedContact;

  /// No description provided for @sharedContactYou.
  ///
  /// In en, this message translates to:
  /// **'This is you'**
  String get sharedContactYou;

  /// On a shared contact the user already has as a contact.
  ///
  /// In en, this message translates to:
  /// **'In your contacts'**
  String get sharedContactKnown;

  /// On a shared contact the user has already introduced themselves to, and who has not answered yet.
  ///
  /// In en, this message translates to:
  /// **'You introduced yourself'**
  String get sharedContactAsked;

  /// The reason filled in when the user introduces themselves to a contact someone shared; name is who shared it. The user can change it.
  ///
  /// In en, this message translates to:
  /// **'{name} shared your contact with me'**
  String sharedContactPurpose(String name);

  /// No description provided for @contactShare.
  ///
  /// In en, this message translates to:
  /// **'Share contact…'**
  String get contactShare;

  /// Title of the list of contacts to share a contact with; name is the contact shared.
  ///
  /// In en, this message translates to:
  /// **'Share {name} with'**
  String contactShareTitle(String name);

  /// No description provided for @threadNotText.
  ///
  /// In en, this message translates to:
  /// **'({kind} message)'**
  String threadNotText(String kind);

  /// No description provided for @threadMembers.
  ///
  /// In en, this message translates to:
  /// **'Members'**
  String get threadMembers;

  /// No description provided for @threadAddMember.
  ///
  /// In en, this message translates to:
  /// **'Add someone'**
  String get threadAddMember;

  /// No description provided for @threadRemove.
  ///
  /// In en, this message translates to:
  /// **'Remove'**
  String get threadRemove;

  /// No description provided for @threadLeave.
  ///
  /// In en, this message translates to:
  /// **'Leave'**
  String get threadLeave;

  /// No description provided for @threadLeaveConfirm.
  ///
  /// In en, this message translates to:
  /// **'Leave this conversation? The others keep it; you no longer see it.'**
  String get threadLeaveConfirm;

  /// No description provided for @noticeGranted.
  ///
  /// In en, this message translates to:
  /// **'{who} accepted: you can message them, call them and see their presence.'**
  String noticeGranted(String who);

  /// No description provided for @noticeRemoved.
  ///
  /// In en, this message translates to:
  /// **'{who} removed you from a conversation.'**
  String noticeRemoved(String who);

  /// No description provided for @navPresence.
  ///
  /// In en, this message translates to:
  /// **'Presence'**
  String get navPresence;

  /// No description provided for @presenceMine.
  ///
  /// In en, this message translates to:
  /// **'Your presence'**
  String get presenceMine;

  /// No description provided for @presenceAutomatic.
  ///
  /// In en, this message translates to:
  /// **'Automatic'**
  String get presenceAutomatic;

  /// No description provided for @presenceAvailable.
  ///
  /// In en, this message translates to:
  /// **'Available'**
  String get presenceAvailable;

  /// No description provided for @presenceBusy.
  ///
  /// In en, this message translates to:
  /// **'Busy'**
  String get presenceBusy;

  /// No description provided for @presenceAway.
  ///
  /// In en, this message translates to:
  /// **'Away'**
  String get presenceAway;

  /// No description provided for @presenceDnd.
  ///
  /// In en, this message translates to:
  /// **'Do not disturb'**
  String get presenceDnd;

  /// Someone else's presence state: their app is closed or their phone asleep, and a call to them should still ring.
  ///
  /// In en, this message translates to:
  /// **'Reachable'**
  String get presenceReachable;

  /// No description provided for @presenceOffline.
  ///
  /// In en, this message translates to:
  /// **'Invisible'**
  String get presenceOffline;

  /// Someone else's presence state when they are offline, or chose to be shown so. Never 'Invisible': that names our own choice.
  ///
  /// In en, this message translates to:
  /// **'Offline'**
  String get presenceOfflineTheirs;

  /// Beside a followed person's presence, when they hold no permission of ours: they cannot see our presence.
  ///
  /// In en, this message translates to:
  /// **'Not shared with them'**
  String get presenceNotShared;

  /// No description provided for @presenceAutomaticExplained.
  ///
  /// In en, this message translates to:
  /// **'Those who follow you see you available while you use this app, reachable while your phone sleeps and can still ring, and offline otherwise.'**
  String get presenceAutomaticExplained;

  /// No description provided for @presenceSetExplained.
  ///
  /// In en, this message translates to:
  /// **'Those who follow you see this, sealed so that only they can read it: not your relay.'**
  String get presenceSetExplained;

  /// No description provided for @presenceOfflineExplained.
  ///
  /// In en, this message translates to:
  /// **'Those who follow you see you offline. Calls still reach you.'**
  String get presenceOfflineExplained;

  /// No description provided for @presenceFollowing.
  ///
  /// In en, this message translates to:
  /// **'Following'**
  String get presenceFollowing;

  /// No description provided for @presenceFollow.
  ///
  /// In en, this message translates to:
  /// **'Follow someone'**
  String get presenceFollow;

  /// No description provided for @presenceFollowHint.
  ///
  /// In en, this message translates to:
  /// **'They see that you follow them; their presence shows once they have accepted you'**
  String get presenceFollowHint;

  /// No description provided for @presenceNone.
  ///
  /// In en, this message translates to:
  /// **'You follow no one. Those who accept you are followed for you.'**
  String get presenceNone;

  /// No description provided for @presenceWaiting.
  ///
  /// In en, this message translates to:
  /// **'Not shown: they have not accepted you, or their relay is out of reach'**
  String get presenceWaiting;

  /// No description provided for @presenceByRelay.
  ///
  /// In en, this message translates to:
  /// **'their relay says they are connected'**
  String get presenceByRelay;

  /// No description provided for @presenceSealed.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 device sealed to others} other{{count} devices sealed to others}}'**
  String presenceSealed(int count);

  /// No description provided for @presenceMore.
  ///
  /// In en, this message translates to:
  /// **'More'**
  String get presenceMore;

  /// No description provided for @presenceUnfollow.
  ///
  /// In en, this message translates to:
  /// **'Stop following'**
  String get presenceUnfollow;

  /// No description provided for @presenceStopSharing.
  ///
  /// In en, this message translates to:
  /// **'Stop sharing with them'**
  String get presenceStopSharing;

  /// Menu item for someone we stopped sharing with: lets them call us and follow our presence again, without anyone introducing themselves again.
  ///
  /// In en, this message translates to:
  /// **'Share with them again'**
  String get presenceShareAgain;

  /// No description provided for @presenceSharedAgain.
  ///
  /// In en, this message translates to:
  /// **'{who} can call you and follow your presence again.'**
  String presenceSharedAgain(String who);

  /// Button shown under the calls while the phone is locked; pressing it asks the system for the PIN, pattern or fingerprint
  ///
  /// In en, this message translates to:
  /// **'Unlock to use DSIP'**
  String get lockedUnlock;

  /// No description provided for @presenceShareAgainFailed.
  ///
  /// In en, this message translates to:
  /// **'That did not work. {who} has to introduce themselves to you again.'**
  String presenceShareAgainFailed(String who);

  /// No description provided for @presenceStopSharingConfirm.
  ///
  /// In en, this message translates to:
  /// **'Withdraw what you granted {who}? They can no longer call you or follow your presence, and your presence keys change for everyone else who follows you.'**
  String presenceStopSharingConfirm(String who);

  /// No description provided for @presenceRevoked.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =0{{who} held no grant of yours.} =1{Withdrew 1 grant from {who}.} other{Withdrew {count} grants from {who}.}}'**
  String presenceRevoked(int count, String who);

  /// No description provided for @navSettings.
  ///
  /// In en, this message translates to:
  /// **'Settings'**
  String get navSettings;

  /// No description provided for @settingsSound.
  ///
  /// In en, this message translates to:
  /// **'Sound'**
  String get settingsSound;

  /// No description provided for @settingsSoundTone.
  ///
  /// In en, this message translates to:
  /// **'This app plays a test tone instead of using a microphone and speaker.'**
  String get settingsSoundTone;

  /// No description provided for @settingsSoundNone.
  ///
  /// In en, this message translates to:
  /// **'Calls have no sound in this app.'**
  String get settingsSoundNone;

  /// No description provided for @settingsMicrophone.
  ///
  /// In en, this message translates to:
  /// **'Microphone'**
  String get settingsMicrophone;

  /// No description provided for @settingsSpeaker.
  ///
  /// In en, this message translates to:
  /// **'Speaker'**
  String get settingsSpeaker;

  /// No description provided for @settingsSoundDefault.
  ///
  /// In en, this message translates to:
  /// **'The system\'s default'**
  String get settingsSoundDefault;

  /// No description provided for @settingsSoundSystemDefault.
  ///
  /// In en, this message translates to:
  /// **'{name} (the system\'s default)'**
  String settingsSoundSystemDefault(String name);

  /// No description provided for @settingsSoundRefresh.
  ///
  /// In en, this message translates to:
  /// **'Look for devices again'**
  String get settingsSoundRefresh;

  /// No description provided for @settingsRing.
  ///
  /// In en, this message translates to:
  /// **'Ring for incoming calls'**
  String get settingsRing;

  /// No description provided for @settingsRingHint.
  ///
  /// In en, this message translates to:
  /// **'Play a ring on the speaker while a call comes in'**
  String get settingsRingHint;

  /// No description provided for @settingsCalls.
  ///
  /// In en, this message translates to:
  /// **'Calls'**
  String get settingsCalls;

  /// No description provided for @settingsCallsFromAnyone.
  ///
  /// In en, this message translates to:
  /// **'Let anyone call me'**
  String get settingsCallsFromAnyone;

  /// No description provided for @settingsCallsFromAnyoneHint.
  ///
  /// In en, this message translates to:
  /// **'Off: only people you accepted, or who accepted you, can ring you. Anyone else is asked to introduce themselves first.'**
  String get settingsCallsFromAnyoneHint;

  /// No description provided for @settingsHoldMusic.
  ///
  /// In en, this message translates to:
  /// **'Hold music'**
  String get settingsHoldMusic;

  /// No description provided for @settingsHoldMusicHint.
  ///
  /// In en, this message translates to:
  /// **'What people hear while you have them on hold.'**
  String get settingsHoldMusicHint;

  /// No description provided for @holdMusicOwn.
  ///
  /// In en, this message translates to:
  /// **'DSIP\'s own tune'**
  String get holdMusicOwn;

  /// No description provided for @holdMusicNone.
  ///
  /// In en, this message translates to:
  /// **'Silence'**
  String get holdMusicNone;

  /// No description provided for @holdMusicFile.
  ///
  /// In en, this message translates to:
  /// **'Choose a file…'**
  String get holdMusicFile;

  /// No description provided for @settingsReadReceipts.
  ///
  /// In en, this message translates to:
  /// **'Tell others when I\'ve read their messages'**
  String get settingsReadReceipts;

  /// No description provided for @settingsReadReceiptsHint.
  ///
  /// In en, this message translates to:
  /// **'Off: only your own devices know what you have read.'**
  String get settingsReadReceiptsHint;

  /// No description provided for @unreadMessages.
  ///
  /// In en, this message translates to:
  /// **'{count, plural, =1{1 unread message} other{{count} unread messages}}'**
  String unreadMessages(int count);

  /// No description provided for @settingsConnection.
  ///
  /// In en, this message translates to:
  /// **'Connection'**
  String get settingsConnection;

  /// No description provided for @settingsIdentityFolder.
  ///
  /// In en, this message translates to:
  /// **'Identity folder'**
  String get settingsIdentityFolder;

  /// No description provided for @settingsStun.
  ///
  /// In en, this message translates to:
  /// **'STUN server (optional)'**
  String get settingsStun;

  /// No description provided for @settingsStunHint.
  ///
  /// In en, this message translates to:
  /// **'stun:stun.example.com:3478'**
  String get settingsStunHint;

  /// No description provided for @settingsSave.
  ///
  /// In en, this message translates to:
  /// **'Save and restart'**
  String get settingsSave;

  /// No description provided for @settingsRestartTitle.
  ///
  /// In en, this message translates to:
  /// **'Restart the app?'**
  String get settingsRestartTitle;

  /// No description provided for @settingsRestartBody.
  ///
  /// In en, this message translates to:
  /// **'The app disconnects and connects again with these settings.'**
  String get settingsRestartBody;

  /// No description provided for @settingsRestartCalls.
  ///
  /// In en, this message translates to:
  /// **'The app disconnects and connects again with these settings. Calls in progress end.'**
  String get settingsRestartCalls;

  /// No description provided for @settingsRestart.
  ///
  /// In en, this message translates to:
  /// **'Restart'**
  String get settingsRestart;

  /// No description provided for @settingsBackup.
  ///
  /// In en, this message translates to:
  /// **'Identity backup'**
  String get settingsBackup;

  /// No description provided for @settingsBackupIntro.
  ///
  /// In en, this message translates to:
  /// **'Your identity is a key on this device. If this device is lost, a backup is the only way to keep your identity: a recovery code, sealed under a passphrase you choose.'**
  String get settingsBackupIntro;

  /// No description provided for @settingsBackupMake.
  ///
  /// In en, this message translates to:
  /// **'Back up'**
  String get settingsBackupMake;

  /// No description provided for @backupTitle.
  ///
  /// In en, this message translates to:
  /// **'Back up your identity'**
  String get backupTitle;

  /// No description provided for @backupPassphraseHint.
  ///
  /// In en, this message translates to:
  /// **'At least 10 characters. Without it, the code opens nothing: keep them apart.'**
  String get backupPassphraseHint;

  /// No description provided for @backupPassphraseShort.
  ///
  /// In en, this message translates to:
  /// **'Use at least 10 characters.'**
  String get backupPassphraseShort;

  /// No description provided for @backupPassphraseAgain.
  ///
  /// In en, this message translates to:
  /// **'The passphrase again'**
  String get backupPassphraseAgain;

  /// No description provided for @backupPassphraseDiffers.
  ///
  /// In en, this message translates to:
  /// **'The two passphrases differ.'**
  String get backupPassphraseDiffers;

  /// No description provided for @backupMake.
  ///
  /// In en, this message translates to:
  /// **'Make the code'**
  String get backupMake;

  /// No description provided for @backupCodeTitle.
  ///
  /// In en, this message translates to:
  /// **'Your recovery code'**
  String get backupCodeTitle;

  /// No description provided for @backupCodeBody.
  ///
  /// In en, this message translates to:
  /// **'Write it down or keep it somewhere safe, with the passphrase apart. Anyone with both is you.'**
  String get backupCodeBody;

  /// No description provided for @backupCopy.
  ///
  /// In en, this message translates to:
  /// **'Copy'**
  String get backupCopy;

  /// No description provided for @backupCopied.
  ///
  /// In en, this message translates to:
  /// **'Copied.'**
  String get backupCopied;

  /// No description provided for @backupDone.
  ///
  /// In en, this message translates to:
  /// **'Done'**
  String get backupDone;

  /// No description provided for @backupCancel.
  ///
  /// In en, this message translates to:
  /// **'Cancel'**
  String get backupCancel;

  /// No description provided for @backupFailed.
  ///
  /// In en, this message translates to:
  /// **'No backup: {reason}'**
  String backupFailed(String reason);

  /// Heading of the settings section for sending the app's log.
  ///
  /// In en, this message translates to:
  /// **'Diagnostics'**
  String get settingsLog;

  /// No description provided for @settingsLogIntro.
  ///
  /// In en, this message translates to:
  /// **'The app keeps a log of what it did: connections, calls, errors. It names the identities you talk to and your servers. Send it when you are asked to, to find out what went wrong.'**
  String get settingsLogIntro;

  /// Button on a phone that hands the app's log file to another app (mail, a message).
  ///
  /// In en, this message translates to:
  /// **'Share log'**
  String get settingsLogShare;

  /// Button that saves the app's log as a text file where the person chooses.
  ///
  /// In en, this message translates to:
  /// **'Save as a file'**
  String get settingsLogSave;

  /// No description provided for @settingsLogSaved.
  ///
  /// In en, this message translates to:
  /// **'Saved.'**
  String get settingsLogSaved;

  /// No description provided for @settingsLogEmpty.
  ///
  /// In en, this message translates to:
  /// **'There is no log yet.'**
  String get settingsLogEmpty;

  /// No description provided for @settingsLogNotShared.
  ///
  /// In en, this message translates to:
  /// **'No app here can take the file. Save it as a file instead.'**
  String get settingsLogNotShared;

  /// No description provided for @settingsDevices.
  ///
  /// In en, this message translates to:
  /// **'Your devices'**
  String get settingsDevices;

  /// No description provided for @settingsDevicesIntro.
  ///
  /// In en, this message translates to:
  /// **'Add another phone or computer to your identity. It gets its own key, and never your identity\'s key.'**
  String get settingsDevicesIntro;

  /// No description provided for @settingsDevicesElsewhere.
  ///
  /// In en, this message translates to:
  /// **'Your devices are added and removed on the device that has your identity\'s key.'**
  String get settingsDevicesElsewhere;

  /// No description provided for @deviceUnnamed.
  ///
  /// In en, this message translates to:
  /// **'A device without a name'**
  String get deviceUnnamed;

  /// No description provided for @deviceAdded.
  ///
  /// In en, this message translates to:
  /// **'Added {date}. Check code {check}'**
  String deviceAdded(String date, String check);

  /// No description provided for @deviceRemove.
  ///
  /// In en, this message translates to:
  /// **'Remove'**
  String get deviceRemove;

  /// No description provided for @deviceRemoveTitle.
  ///
  /// In en, this message translates to:
  /// **'Remove {name}?'**
  String deviceRemoveTitle(String name);

  /// No description provided for @deviceRemoveWhat.
  ///
  /// In en, this message translates to:
  /// **'It can no longer call, receive or send as you, and it is taken out of your conversations. It keeps what it already has. Your other devices get new keys by themselves the next time they are online.'**
  String get deviceRemoveWhat;

  /// No description provided for @deviceRemoveWeb.
  ///
  /// In en, this message translates to:
  /// **'Your identity is on your own domain. Afterwards, publish its document again: Your own domain, below.'**
  String get deviceRemoveWeb;

  /// No description provided for @deviceRemoveUnused.
  ///
  /// In en, this message translates to:
  /// **'I no longer use it'**
  String get deviceRemoveUnused;

  /// No description provided for @deviceRemoveLost.
  ///
  /// In en, this message translates to:
  /// **'It is lost or stolen'**
  String get deviceRemoveLost;

  /// No description provided for @deviceRemoved.
  ///
  /// In en, this message translates to:
  /// **'{name} was removed.'**
  String deviceRemoved(String name);

  /// No description provided for @settingsAddDevice.
  ///
  /// In en, this message translates to:
  /// **'Add a device'**
  String get settingsAddDevice;

  /// No description provided for @addDeviceTitle.
  ///
  /// In en, this message translates to:
  /// **'Add a device'**
  String get addDeviceTitle;

  /// No description provided for @addDeviceJoin.
  ///
  /// In en, this message translates to:
  /// **'The new device\'s join code: scanned, or pasted whole'**
  String get addDeviceJoin;

  /// No description provided for @addDeviceInvite.
  ///
  /// In en, this message translates to:
  /// **'Or, on the new device, choose Join another device and scan this code. Both devices must be on the same network.'**
  String get addDeviceInvite;

  /// No description provided for @addDeviceInvited.
  ///
  /// In en, this message translates to:
  /// **'The new device has its welcome code. Finish on that device.'**
  String get addDeviceInvited;

  /// No description provided for @addDeviceCompare.
  ///
  /// In en, this message translates to:
  /// **'The new device shows a check code. Is it {check}?'**
  String addDeviceCompare(String check);

  /// No description provided for @addDeviceCompareWhy.
  ///
  /// In en, this message translates to:
  /// **'Add it only if they are the same. A device added can call and send messages as you.'**
  String get addDeviceCompareWhy;

  /// No description provided for @addDeviceMatch.
  ///
  /// In en, this message translates to:
  /// **'They match'**
  String get addDeviceMatch;

  /// No description provided for @addDeviceDiffer.
  ///
  /// In en, this message translates to:
  /// **'They differ'**
  String get addDeviceDiffer;

  /// No description provided for @addDeviceRefused.
  ///
  /// In en, this message translates to:
  /// **'The device was not added. Close this and start again on both devices.'**
  String get addDeviceRefused;

  /// No description provided for @addDeviceJoinNeeded.
  ///
  /// In en, this message translates to:
  /// **'Scan the join code the new device shows, or paste what it copies.'**
  String get addDeviceJoinNeeded;

  /// No description provided for @addDeviceNext.
  ///
  /// In en, this message translates to:
  /// **'Continue'**
  String get addDeviceNext;

  /// No description provided for @addDeviceWelcome.
  ///
  /// In en, this message translates to:
  /// **'Copy this welcome code to the new device.'**
  String get addDeviceWelcome;

  /// No description provided for @settingsWeb.
  ///
  /// In en, this message translates to:
  /// **'Your own domain'**
  String get settingsWeb;

  /// No description provided for @settingsWebIntro.
  ///
  /// In en, this message translates to:
  /// **'Use a DID on a domain you control (did:web) in place of this device\'s key. You can then change keys without losing the identity. People who know you now will see it as a new identity, and need to accept you again.'**
  String get settingsWebIntro;

  /// No description provided for @settingsWebStart.
  ///
  /// In en, this message translates to:
  /// **'Set up'**
  String get settingsWebStart;

  /// No description provided for @webTitle.
  ///
  /// In en, this message translates to:
  /// **'Your own domain'**
  String get webTitle;

  /// No description provided for @webDid.
  ///
  /// In en, this message translates to:
  /// **'Your did:web'**
  String get webDid;

  /// No description provided for @webDidHint.
  ///
  /// In en, this message translates to:
  /// **'did:web:example.com, or did:web:example.com:users:ann'**
  String get webDidHint;

  /// No description provided for @webDidNeeded.
  ///
  /// In en, this message translates to:
  /// **'Enter a DID that starts with did:web:'**
  String get webDidNeeded;

  /// No description provided for @webPrepare.
  ///
  /// In en, this message translates to:
  /// **'Make the document'**
  String get webPrepare;

  /// No description provided for @webServe.
  ///
  /// In en, this message translates to:
  /// **'Serve this at {url}, then check.'**
  String webServe(String url);

  /// No description provided for @webCheck.
  ///
  /// In en, this message translates to:
  /// **'Check'**
  String get webCheck;

  /// No description provided for @webServed.
  ///
  /// In en, this message translates to:
  /// **'Your domain serves the document.'**
  String get webServed;

  /// No description provided for @webDiffers.
  ///
  /// In en, this message translates to:
  /// **'Not yet: {differences}'**
  String webDiffers(String differences);

  /// No description provided for @webMove.
  ///
  /// In en, this message translates to:
  /// **'Move to it'**
  String get webMove;

  /// No description provided for @webMoveConfirmTitle.
  ///
  /// In en, this message translates to:
  /// **'Move your identity?'**
  String get webMoveConfirmTitle;

  /// No description provided for @webMoveConfirm.
  ///
  /// In en, this message translates to:
  /// **'You become {did}. The app restarts, and calls in progress end. Contacts see a new identity and need to accept you again.'**
  String webMoveConfirm(String did);

  /// No description provided for @webFailed.
  ///
  /// In en, this message translates to:
  /// **'That did not work: {reason}'**
  String webFailed(String reason);

  /// No description provided for @settingsAbout.
  ///
  /// In en, this message translates to:
  /// **'About'**
  String get settingsAbout;

  /// No description provided for @settingsVersion.
  ///
  /// In en, this message translates to:
  /// **'DSIP {version}'**
  String settingsVersion(String version);

  /// No description provided for @updateCheck.
  ///
  /// In en, this message translates to:
  /// **'Check for updates'**
  String get updateCheck;

  /// No description provided for @settingsFaq.
  ///
  /// In en, this message translates to:
  /// **'Questions and answers'**
  String get settingsFaq;

  /// No description provided for @updateChecking.
  ///
  /// In en, this message translates to:
  /// **'Checking…'**
  String get updateChecking;

  /// No description provided for @updateLatest.
  ///
  /// In en, this message translates to:
  /// **'This is the latest version.'**
  String get updateLatest;

  /// No description provided for @updateAvailable.
  ///
  /// In en, this message translates to:
  /// **'DSIP {version} is out.'**
  String updateAvailable(String version);

  /// No description provided for @updateAfterCall.
  ///
  /// In en, this message translates to:
  /// **'DSIP {version} is out: update once your call is over.'**
  String updateAfterCall(String version);

  /// No description provided for @updateByHand.
  ///
  /// In en, this message translates to:
  /// **'DSIP {version} is out. This copy does not update itself ({reason}).'**
  String updateByHand(String version, String reason);

  /// No description provided for @updateInstalling.
  ///
  /// In en, this message translates to:
  /// **'Installing DSIP {version}…'**
  String updateInstalling(String version);

  /// No description provided for @updateDownloading.
  ///
  /// In en, this message translates to:
  /// **'Getting DSIP {version}…'**
  String updateDownloading(String version);

  /// No description provided for @updateFailed.
  ///
  /// In en, this message translates to:
  /// **'Could not update: {reason}'**
  String updateFailed(String reason);

  /// No description provided for @updateUnreachable.
  ///
  /// In en, this message translates to:
  /// **'Could not reach the update server. Check your connection and try again.'**
  String get updateUnreachable;

  /// No description provided for @updateInstall.
  ///
  /// In en, this message translates to:
  /// **'Update and restart'**
  String get updateInstall;

  /// No description provided for @updateDownload.
  ///
  /// In en, this message translates to:
  /// **'Download'**
  String get updateDownload;

  /// No description provided for @updateLater.
  ///
  /// In en, this message translates to:
  /// **'Later'**
  String get updateLater;

  /// No description provided for @updateNotes.
  ///
  /// In en, this message translates to:
  /// **'What\'s new'**
  String get updateNotes;

  /// No description provided for @callScreenOff.
  ///
  /// In en, this message translates to:
  /// **'Calls cannot fill the screen while your phone is locked: you only get a notification. Turn on full screen notifications for DSIP.'**
  String get callScreenOff;

  /// No description provided for @callScreenLater.
  ///
  /// In en, this message translates to:
  /// **'Not now'**
  String get callScreenLater;

  /// No description provided for @callScreenOpen.
  ///
  /// In en, this message translates to:
  /// **'Open setting'**
  String get callScreenOpen;

  /// On a phone, when the system refused the microphone.
  ///
  /// In en, this message translates to:
  /// **'DSIP may not use the microphone, so the people you call will not hear you. Allow it in the system\'s settings for DSIP.'**
  String get microphoneRefused;

  /// A call's audio at the phone's earpiece, held to the ear.
  ///
  /// In en, this message translates to:
  /// **'Phone'**
  String get routeEarpiece;

  /// A call's audio on the phone's loudspeaker.
  ///
  /// In en, this message translates to:
  /// **'Speaker'**
  String get routeSpeaker;

  /// A call's audio on a Bluetooth headset or car, when the system gives no name.
  ///
  /// In en, this message translates to:
  /// **'Bluetooth'**
  String get routeBluetooth;

  /// A call's audio on a headset on a wire.
  ///
  /// In en, this message translates to:
  /// **'Headset'**
  String get routeWired;

  /// Opens the dialog to give an identity a name on this device (a menu item, a button's tooltip).
  ///
  /// In en, this message translates to:
  /// **'Name'**
  String get nameAction;

  /// The naming dialog's title.
  ///
  /// In en, this message translates to:
  /// **'Name {who}'**
  String nameTitle(String who);

  /// The naming dialog's field.
  ///
  /// In en, this message translates to:
  /// **'Name'**
  String get nameField;

  /// Under the naming dialog's field.
  ///
  /// In en, this message translates to:
  /// **'Kept on this device only. Leave it empty to remove the name.'**
  String get nameHint;

  /// The naming dialog's button.
  ///
  /// In en, this message translates to:
  /// **'Save'**
  String get nameSave;

  /// Why a call ended, for the reason code user.hangup.
  ///
  /// In en, this message translates to:
  /// **'Ended'**
  String get reasonUserHangup;

  /// Why a call ended, for the reason code user.declined.
  ///
  /// In en, this message translates to:
  /// **'Declined'**
  String get reasonUserDeclined;

  /// Why a call ended, for the reason code user.no-answer.
  ///
  /// In en, this message translates to:
  /// **'No answer'**
  String get reasonUserNoAnswer;

  /// Why a call ended, for the reason code user.cancelled.
  ///
  /// In en, this message translates to:
  /// **'Cancelled'**
  String get reasonUserCancelled;

  /// Why a call ended, for the reason code user.blocked.
  ///
  /// In en, this message translates to:
  /// **'Blocked'**
  String get reasonUserBlocked;

  /// Why a call ended, for the reason code endpoint.busy.
  ///
  /// In en, this message translates to:
  /// **'Busy'**
  String get reasonEndpointBusy;

  /// Why a call ended, for the reason code endpoint.unavailable.
  ///
  /// In en, this message translates to:
  /// **'Unavailable'**
  String get reasonEndpointUnavailable;

  /// Why a call ended, for the reason code endpoint.capability.
  ///
  /// In en, this message translates to:
  /// **'Their device can\'t take this kind of call'**
  String get reasonEndpointCapability;

  /// Why a call ended, for the reason code endpoint.* (any other code in that category, §15.3).
  ///
  /// In en, this message translates to:
  /// **'Their device couldn\'t take the call'**
  String get reasonEndpoint;

  /// Why a call ended, for the reason code identity.not-in-service.
  ///
  /// In en, this message translates to:
  /// **'Not in service'**
  String get reasonIdentityNotInService;

  /// Why a call ended, for the reason code identity.moved.
  ///
  /// In en, this message translates to:
  /// **'This identity has moved'**
  String get reasonIdentityMoved;

  /// Why a call ended, for the reason code identity.suspended.
  ///
  /// In en, this message translates to:
  /// **'This identity is suspended'**
  String get reasonIdentitySuspended;

  /// Why a call ended, for the reason code identity.unknown.
  ///
  /// In en, this message translates to:
  /// **'No such identity'**
  String get reasonIdentityUnknown;

  /// Why a call ended, for the reason code identity.* (any other code in that category, §15.3).
  ///
  /// In en, this message translates to:
  /// **'This identity can\'t be reached'**
  String get reasonIdentity;

  /// Why a call ended, for the reason code session.timeout, session.expired.
  ///
  /// In en, this message translates to:
  /// **'No answer in time'**
  String get reasonSessionTimeout;

  /// Why a call ended, for the reason code session.answered-elsewhere, session.already-answered.
  ///
  /// In en, this message translates to:
  /// **'Answered on another device'**
  String get reasonSessionElsewhere;

  /// Why a call ended, for the reason code session.cancelled.
  ///
  /// In en, this message translates to:
  /// **'Cancelled'**
  String get reasonSessionCancelled;

  /// Why a call ended, for the reason code session.* (any other code in that category, §15.3).
  ///
  /// In en, this message translates to:
  /// **'The call failed'**
  String get reasonSession;

  /// Why a call ended, for the reason code media.failed.
  ///
  /// In en, this message translates to:
  /// **'The sound connection failed'**
  String get reasonMediaFailed;

  /// Why a call ended, for the reason code media.* (any other code in that category, §15.3).
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t agree on how to send sound'**
  String get reasonMedia;

  /// Why a call ended, for the reason code policy.first-contact-required.
  ///
  /// In en, this message translates to:
  /// **'They haven\'t accepted you yet'**
  String get reasonPolicyFirstContact;

  /// Why a call ended, for the reason code policy.rate-limited.
  ///
  /// In en, this message translates to:
  /// **'Too many calls: try again later'**
  String get reasonPolicyRateLimited;

  /// Why a call ended, for the reason code policy.* (any other code in that category, §15.3).
  ///
  /// In en, this message translates to:
  /// **'Not allowed'**
  String get reasonPolicy;

  /// Why a call ended, for the reason code transport.unknown-recipient, transport.no-response.
  ///
  /// In en, this message translates to:
  /// **'Couldn\'t reach them'**
  String get reasonTransportUnreached;

  /// Why a call ended, for the reason code transport.* (any other code in that category, §15.3).
  ///
  /// In en, this message translates to:
  /// **'The connection was lost'**
  String get reasonTransport;

  /// Why a call ended, for the reason code gateway.* (any other code in that category, §15.3).
  ///
  /// In en, this message translates to:
  /// **'The phone network couldn\'t connect the call'**
  String get reasonGateway;

  /// Tooltip on why a call ended: the raw reason code, for support.
  ///
  /// In en, this message translates to:
  /// **'Reason code: {code}'**
  String callEndedCode(String code);

  /// In the recovery code dialog, when there are names or followed identities to keep: the code holds the identity only; the backup text holds them too, sealed under the same passphrase.
  ///
  /// In en, this message translates to:
  /// **'The names you gave people, and who you follow, are not in the code. Copy the backup with names, keep that text with the code, and restore from it to bring them back.'**
  String get backupContactsBody;

  /// In the recovery code dialog, for an identity on a domain (did:web).
  ///
  /// In en, this message translates to:
  /// **'Your identity is on your own domain. The backup does not hold that: once restored, open Settings, Your own domain, and move it to {did} again. What the domain serves stays as it is.'**
  String backupWebBody(String did);

  /// Copies the whole backup text (the code, and the names and followed identities sealed under the same passphrase).
  ///
  /// In en, this message translates to:
  /// **'Copy with names'**
  String get backupCopyFile;

  /// A button that opens the camera to read a pairing code shown as a QR code on another device.
  ///
  /// In en, this message translates to:
  /// **'Scan'**
  String get scanButton;

  /// The camera page's title.
  ///
  /// In en, this message translates to:
  /// **'Scan the code'**
  String get scanTitle;

  /// Under the camera's view.
  ///
  /// In en, this message translates to:
  /// **'Point the camera at the QR code on the other device.'**
  String get scanHint;

  /// What a screen reader says of a pairing code's QR code.
  ///
  /// In en, this message translates to:
  /// **'The code as a QR code, for the other device\'s camera'**
  String get scanQrLabel;

  /// When the camera cannot be used: no permission, no camera.
  ///
  /// In en, this message translates to:
  /// **'The camera is not available ({reason}). Type or paste the code instead.'**
  String scanNoCamera(String reason);

  /// Saves the whole backup text (the code, and the names and followed identities sealed under the same passphrase) as a file where the person chooses.
  ///
  /// In en, this message translates to:
  /// **'Save as a file'**
  String get backupSaveFile;

  /// No description provided for @backupSaved.
  ///
  /// In en, this message translates to:
  /// **'Saved.'**
  String get backupSaved;

  /// No description provided for @backupSaveFailed.
  ///
  /// In en, this message translates to:
  /// **'The file was not saved: {reason}'**
  String backupSaveFailed(String reason);

  /// Opens a backup file saved earlier, putting its text in the recovery code field.
  ///
  /// In en, this message translates to:
  /// **'Open a backup file'**
  String get firstRunOpenFile;

  /// No description provided for @firstRunRestoreServers.
  ///
  /// In en, this message translates to:
  /// **'A backup file also brings back the servers it was made with. The server below is used only when it has none.'**
  String get firstRunRestoreServers;

  /// No description provided for @firstRunOpenFailed.
  ///
  /// In en, this message translates to:
  /// **'That file could not be read as a backup: {reason}'**
  String firstRunOpenFailed(String reason);

  /// No description provided for @firstRunJoinNearby.
  ///
  /// In en, this message translates to:
  /// **'A phone with your identity scans this QR code. On the same network, the welcome code then comes back here by itself.'**
  String get firstRunJoinNearby;

  /// No description provided for @firstRunConfirmThere.
  ///
  /// In en, this message translates to:
  /// **'Compare the check code with the one on the other device, and confirm it there.'**
  String get firstRunConfirmThere;

  /// A welcome code arrived over the local network; it names the identity it would join.
  ///
  /// In en, this message translates to:
  /// **'Received from {name} ({identity}). Start only if this is your identity.'**
  String firstRunWelcomeReceived(String name, String identity);

  /// No description provided for @addDeviceSent.
  ///
  /// In en, this message translates to:
  /// **'Sent to the new device. Finish on that device.'**
  String get addDeviceSent;

  /// No description provided for @addDeviceNotSent.
  ///
  /// In en, this message translates to:
  /// **'The new device could not be reached ({reason}). Copy this welcome code to it instead.'**
  String addDeviceNotSent(String reason);

  /// No description provided for @navContacts.
  ///
  /// In en, this message translates to:
  /// **'Contacts'**
  String get navContacts;

  /// No description provided for @contactsNone.
  ///
  /// In en, this message translates to:
  /// **'No contacts yet. Whoever accepts your introduction, and whoever you accept, is added here.'**
  String get contactsNone;

  /// No description provided for @contactAdd.
  ///
  /// In en, this message translates to:
  /// **'Add a contact'**
  String get contactAdd;

  /// No description provided for @contactAddTitle.
  ///
  /// In en, this message translates to:
  /// **'New contact'**
  String get contactAddTitle;

  /// No description provided for @contactCall.
  ///
  /// In en, this message translates to:
  /// **'Call'**
  String get contactCall;

  /// No description provided for @contactMessage.
  ///
  /// In en, this message translates to:
  /// **'Message'**
  String get contactMessage;

  /// Windows: entry in the menu of the app's icon in the notification area (system tray); shows the app's window again.
  ///
  /// In en, this message translates to:
  /// **'Open DSIP'**
  String get trayOpen;

  /// Windows: entry in the menu of the app's icon in the notification area; ends the app, which otherwise goes on when its window is closed.
  ///
  /// In en, this message translates to:
  /// **'Quit DSIP'**
  String get trayQuit;

  /// Windows: notice shown once at the app's icon in the notification area when the user closes the window: the app was not ended.
  ///
  /// In en, this message translates to:
  /// **'DSIP is still running and rings for calls. To end it, use Quit in this icon\'s menu.'**
  String get trayRunning;

  /// No description provided for @contactRename.
  ///
  /// In en, this message translates to:
  /// **'Rename'**
  String get contactRename;

  /// Menu entry on a contact: pick an image file to show as that contact's small round picture. Kept on this device only.
  ///
  /// In en, this message translates to:
  /// **'Choose a picture'**
  String get contactPicture;

  /// Menu entry on a contact that has a picture: take it away; their initials are shown again.
  ///
  /// In en, this message translates to:
  /// **'Remove picture'**
  String get contactPictureRemove;

  /// No description provided for @deleteAction.
  ///
  /// In en, this message translates to:
  /// **'Delete'**
  String get deleteAction;

  /// No description provided for @contactDeleteConfirm.
  ///
  /// In en, this message translates to:
  /// **'Delete {name} from your contacts? Your calls and conversations with them stay.'**
  String contactDeleteConfirm(String name);

  /// No description provided for @contactMessageTitle.
  ///
  /// In en, this message translates to:
  /// **'Message {name}'**
  String contactMessageTitle(String name);

  /// No description provided for @introduceName.
  ///
  /// In en, this message translates to:
  /// **'What to call them'**
  String get introduceName;

  /// No description provided for @introduceNameHint.
  ///
  /// In en, this message translates to:
  /// **'Optional. Saved as your contact once they accept'**
  String get introduceNameHint;

  /// No description provided for @introducedTitle.
  ///
  /// In en, this message translates to:
  /// **'Your introductions'**
  String get introducedTitle;

  /// No description provided for @introducedWaiting.
  ///
  /// In en, this message translates to:
  /// **'Waiting for them to accept'**
  String get introducedWaiting;

  /// No description provided for @introducedAccepted.
  ///
  /// In en, this message translates to:
  /// **'Accepted: you can message them'**
  String get introducedAccepted;

  /// No description provided for @introducedForget.
  ///
  /// In en, this message translates to:
  /// **'Remove from this list'**
  String get introducedForget;

  /// No description provided for @messageDeleteConfirm.
  ///
  /// In en, this message translates to:
  /// **'Delete this message from this device? The others in the conversation keep theirs.'**
  String get messageDeleteConfirm;

  /// No description provided for @conversationDelete.
  ///
  /// In en, this message translates to:
  /// **'Delete conversation'**
  String get conversationDelete;

  /// No description provided for @conversationDeleteConfirm.
  ///
  /// In en, this message translates to:
  /// **'Delete this conversation\'s messages from this device? It comes back if a new message arrives.'**
  String get conversationDeleteConfirm;

  /// No description provided for @groupDeleteConfirm.
  ///
  /// In en, this message translates to:
  /// **'Leave this group and delete its messages from this device?'**
  String get groupDeleteConfirm;

  /// No description provided for @callBack.
  ///
  /// In en, this message translates to:
  /// **'Call back'**
  String get callBack;

  /// No description provided for @callMissed.
  ///
  /// In en, this message translates to:
  /// **'Missed'**
  String get callMissed;

  /// In a call's details in the list of recent calls: how long the call lasted. {duration} is minutes and seconds, or hours, minutes and seconds, such as 2:05 or 1:02:05.
  ///
  /// In en, this message translates to:
  /// **'Lasted {duration}'**
  String callDuration(String duration);

  /// No description provided for @callsClear.
  ///
  /// In en, this message translates to:
  /// **'Clear history'**
  String get callsClear;

  /// No description provided for @callsClearConfirm.
  ///
  /// In en, this message translates to:
  /// **'Delete your whole call history on this device?'**
  String get callsClearConfirm;

  /// No description provided for @callForget.
  ///
  /// In en, this message translates to:
  /// **'Delete from history'**
  String get callForget;

  /// No description provided for @settingsAlerts.
  ///
  /// In en, this message translates to:
  /// **'Alerts'**
  String get settingsAlerts;

  /// No description provided for @alertsEnabled.
  ///
  /// In en, this message translates to:
  /// **'Show alerts'**
  String get alertsEnabled;

  /// No description provided for @alertsEnabledHint.
  ///
  /// In en, this message translates to:
  /// **'In the app, and from the system while the app is in the background'**
  String get alertsEnabledHint;

  /// No description provided for @alertsMessages.
  ///
  /// In en, this message translates to:
  /// **'New messages'**
  String get alertsMessages;

  /// No description provided for @alertsRequests.
  ///
  /// In en, this message translates to:
  /// **'Requests to message you, and answers to yours'**
  String get alertsRequests;

  /// No description provided for @alertsCalls.
  ///
  /// In en, this message translates to:
  /// **'Missed calls, and calls ringing while the app is in the background'**
  String get alertsCalls;

  /// No description provided for @alertOpen.
  ///
  /// In en, this message translates to:
  /// **'Open'**
  String get alertOpen;

  /// No description provided for @alertRequest.
  ///
  /// In en, this message translates to:
  /// **'{name} asks to message you'**
  String alertRequest(String name);

  /// No description provided for @alertGranted.
  ///
  /// In en, this message translates to:
  /// **'{name} accepted you'**
  String alertGranted(String name);

  /// No description provided for @alertGrantedBody.
  ///
  /// In en, this message translates to:
  /// **'You can message them now.'**
  String get alertGrantedBody;

  /// No description provided for @alertMissed.
  ///
  /// In en, this message translates to:
  /// **'Missed call from {name}'**
  String alertMissed(String name);

  /// No description provided for @alertIncoming.
  ///
  /// In en, this message translates to:
  /// **'{name} is calling'**
  String alertIncoming(String name);

  /// No description provided for @attachAction.
  ///
  /// In en, this message translates to:
  /// **'Attach a file'**
  String get attachAction;

  /// No description provided for @attachSending.
  ///
  /// In en, this message translates to:
  /// **'Sending {name}…'**
  String attachSending(String name);

  /// No description provided for @attachmentFetching.
  ///
  /// In en, this message translates to:
  /// **'Downloading…'**
  String get attachmentFetching;

  /// No description provided for @attachmentFetch.
  ///
  /// In en, this message translates to:
  /// **'Download'**
  String get attachmentFetch;

  /// No description provided for @attachmentWaits.
  ///
  /// In en, this message translates to:
  /// **'{size} at {host}'**
  String attachmentWaits(String size, String host);

  /// No description provided for @deviceExpires.
  ///
  /// In en, this message translates to:
  /// **'This device stops working on {date} unless your main device renews it. Open the app on your main device before then.'**
  String deviceExpires(String date);

  /// No description provided for @deviceRemovedHere.
  ///
  /// In en, this message translates to:
  /// **'This device was removed from your identity. To use it again, add it from the device that has your identity\'s key.'**
  String get deviceRemovedHere;

  /// No description provided for @deviceExpired.
  ///
  /// In en, this message translates to:
  /// **'This device is no longer part of your identity: it was not renewed in time. Add it again from your main device.'**
  String get deviceExpired;

  /// No description provided for @attachmentOpen.
  ///
  /// In en, this message translates to:
  /// **'Open'**
  String get attachmentOpen;

  /// No description provided for @attachmentSave.
  ///
  /// In en, this message translates to:
  /// **'Save'**
  String get attachmentSave;

  /// No description provided for @attachmentSaved.
  ///
  /// In en, this message translates to:
  /// **'Saved.'**
  String get attachmentSaved;

  /// No description provided for @attachmentNotOpened.
  ///
  /// In en, this message translates to:
  /// **'Could not open it here. Save it, then open it from where you saved it.'**
  String get attachmentNotOpened;

  /// A message that is a recording of someone speaking, sent instead of typed.
  ///
  /// In en, this message translates to:
  /// **'Voice message'**
  String get voiceMessage;

  /// No description provided for @voicePlayAtEar.
  ///
  /// In en, this message translates to:
  /// **'Play at your ear'**
  String get voicePlayAtEar;

  /// No description provided for @voicePlayOnSpeaker.
  ///
  /// In en, this message translates to:
  /// **'Play on the speaker'**
  String get voicePlayOnSpeaker;

  /// A recording a caller left after a call that was not answered.
  ///
  /// In en, this message translates to:
  /// **'Voicemail'**
  String get voicemail;

  /// No description provided for @voiceRecord.
  ///
  /// In en, this message translates to:
  /// **'Record a voice message'**
  String get voiceRecord;

  /// No description provided for @voicePlay.
  ///
  /// In en, this message translates to:
  /// **'Play'**
  String get voicePlay;

  /// No description provided for @voiceStop.
  ///
  /// In en, this message translates to:
  /// **'Stop'**
  String get voiceStop;

  /// No description provided for @voiceRecordingTime.
  ///
  /// In en, this message translates to:
  /// **'Recording {time}'**
  String voiceRecordingTime(String time);

  /// No description provided for @voiceRecorded.
  ///
  /// In en, this message translates to:
  /// **'Recorded {time}'**
  String voiceRecorded(String time);

  /// No description provided for @voiceDrop.
  ///
  /// In en, this message translates to:
  /// **'Delete the recording'**
  String get voiceDrop;

  /// No description provided for @voicemailOfferTitle.
  ///
  /// In en, this message translates to:
  /// **'{name} didn\'t answer'**
  String voicemailOfferTitle(String name);

  /// No description provided for @voicemailOfferBody.
  ///
  /// In en, this message translates to:
  /// **'Leave a voicemail? Up to {time}.'**
  String voicemailOfferBody(String time);

  /// Above the offer of a voicemail: why the call ended, one of the reason… texts, as a sentence.
  ///
  /// In en, this message translates to:
  /// **'{reason}.'**
  String voicemailOfferWhy(String reason);

  /// Said in passing when a call the user placed ended without an answer: who, and one of the reason… texts.
  ///
  /// In en, this message translates to:
  /// **'{name}: {reason}'**
  String callUnanswered(String name, String reason);

  /// No description provided for @notAcceptedTitle.
  ///
  /// In en, this message translates to:
  /// **'{name} hasn\'t accepted you yet'**
  String notAcceptedTitle(String name);

  /// No description provided for @notAcceptedBody.
  ///
  /// In en, this message translates to:
  /// **'They only take calls from people they have accepted. Introduce yourself, and call again once they accept.'**
  String get notAcceptedBody;

  /// No description provided for @notAcceptedWaiting.
  ///
  /// In en, this message translates to:
  /// **'You have introduced yourself. You can call once they accept.'**
  String get notAcceptedWaiting;

  /// No description provided for @voicemailRecord.
  ///
  /// In en, this message translates to:
  /// **'Record'**
  String get voicemailRecord;

  /// No description provided for @voicemailSent.
  ///
  /// In en, this message translates to:
  /// **'Voicemail sent.'**
  String get voicemailSent;

  /// Heading over the calls made yesterday in the call history.
  ///
  /// In en, this message translates to:
  /// **'Yesterday'**
  String get dayYesterday;

  /// Under a name in the call history: a call placed from this device.
  ///
  /// In en, this message translates to:
  /// **'Outgoing'**
  String get callOutgoing;

  /// Under a name in the call history: a call that came in and was answered.
  ///
  /// In en, this message translates to:
  /// **'Incoming'**
  String get callIncoming;

  /// A small mark on a conversation or a call: only the people in it can read or hear it.
  ///
  /// In en, this message translates to:
  /// **'End-to-end encrypted'**
  String get signalEncrypted;

  /// A small mark on a call: it was set up through the other person's relay, not this app's own. The relay's address is in its tooltip.
  ///
  /// In en, this message translates to:
  /// **'Via their relay'**
  String get signalRelay;

  /// Said for the clock on a message of the user's own that their mailbox service has not taken yet.
  ///
  /// In en, this message translates to:
  /// **'Sending'**
  String get messagePending;

  /// Said for the single tick on a message of the user's own: the service has it, the other person's device may not.
  ///
  /// In en, this message translates to:
  /// **'Sent'**
  String get messageSent;

  /// Said for the double tick on a message of the user's own: a device of the other person has it.
  ///
  /// In en, this message translates to:
  /// **'Delivered'**
  String get messageDelivered;

  /// Said for the lit double tick on a message of the user's own: the other person has read it, and chose to say so.
  ///
  /// In en, this message translates to:
  /// **'Read'**
  String get messageRead;

  /// Button on the Me screen: shows the user's own identity as a link and a QR code, to send to someone so they can add the user.
  ///
  /// In en, this message translates to:
  /// **'Invite someone'**
  String get inviteButton;

  /// Title of the dialog showing the user's invitation: a QR code and a link.
  ///
  /// In en, this message translates to:
  /// **'Invite someone'**
  String get inviteTitle;

  /// Explains the invitation dialog: the link and QR code lead to the user's identity; whoever uses them asks, and the user decides.
  ///
  /// In en, this message translates to:
  /// **'Send this link, or let them scan the code. They introduce themselves, and you choose whether to accept.'**
  String get inviteHint;

  /// Button in the invitation dialog: copies the invitation link to the clipboard.
  ///
  /// In en, this message translates to:
  /// **'Copy link'**
  String get inviteCopy;

  /// Button that closes the invitation dialog.
  ///
  /// In en, this message translates to:
  /// **'Close'**
  String get inviteClose;

  /// Button on a phone, where someone's identity is asked for: opens the camera to scan the QR code of their invitation.
  ///
  /// In en, this message translates to:
  /// **'Scan their code'**
  String get inviteScan;

  /// Helper text under the field that asks for someone's identity: it takes the identity itself or the invitation link they sent.
  ///
  /// In en, this message translates to:
  /// **'An identity (did:…) or an invitation link'**
  String get introduceToHint;

  /// Heading in Settings: the identities this app runs.
  ///
  /// In en, this message translates to:
  /// **'Accounts'**
  String get accountsTitle;

  /// Under the Accounts heading while there is only one.
  ///
  /// In en, this message translates to:
  /// **'Use more than one identity in this app, one for work for example. All of them are online at once.'**
  String get accountsIntro;

  /// Under the list of accounts: what does and does not keep them apart.
  ///
  /// In en, this message translates to:
  /// **'Your accounts have separate keys, and your contacts are not told that they belong together. But a server that two of them use sees that both come from one internet address, and the service that wakes a phone sees one phone. Use a separate device for an account that nobody may link to the others.'**
  String get accountsPrivacy;

  /// Button in Settings, and the title of the page it opens: adds another identity to the app.
  ///
  /// In en, this message translates to:
  /// **'Add an account'**
  String get accountAdd;

  /// At the top of the page that adds an account.
  ///
  /// In en, this message translates to:
  /// **'Its calls, messages and contacts are kept apart from those of your other accounts, and shown in the same lists.'**
  String get accountAddIntro;

  /// Field: what the user calls an account.
  ///
  /// In en, this message translates to:
  /// **'Account name'**
  String get accountLabel;

  /// Under the field for an account's name.
  ///
  /// In en, this message translates to:
  /// **'Only you see it: Work, for example'**
  String get accountLabelHint;

  /// The account's name was left empty.
  ///
  /// In en, this message translates to:
  /// **'Enter a name for the account.'**
  String get accountLabelNeeded;

  /// An account with no name of its own, by its place in the list.
  ///
  /// In en, this message translates to:
  /// **'Account {number}'**
  String accountUnnamed(int number);

  /// In an account's menu, and the title of the dialog it opens.
  ///
  /// In en, this message translates to:
  /// **'Name and colour'**
  String get accountChange;

  /// Over the colours an account can have in the lists.
  ///
  /// In en, this message translates to:
  /// **'Colour'**
  String get accountColour;

  /// Said for one of the colours to choose from.
  ///
  /// In en, this message translates to:
  /// **'Colour {number}'**
  String accountColourNumber(int number);

  /// Button on an account: its calls and messages make no sound and show no alert.
  ///
  /// In en, this message translates to:
  /// **'Mute'**
  String get accountMute;

  /// What muting an account does.
  ///
  /// In en, this message translates to:
  /// **'No sound and no alerts for its calls and messages. They still show in the app.'**
  String get accountMuteHint;

  /// On an account that is muted.
  ///
  /// In en, this message translates to:
  /// **'Muted'**
  String get accountMuted;

  /// In an account's menu, and the button that does it.
  ///
  /// In en, this message translates to:
  /// **'Remove'**
  String get accountRemove;

  /// Title of the dialog before an account is removed from this device.
  ///
  /// In en, this message translates to:
  /// **'Remove {account}?'**
  String accountRemoveTitle(String account);

  /// What is lost when an account is removed from this device.
  ///
  /// In en, this message translates to:
  /// **'Its calls and messages no longer arrive on this device, and its contacts and history are no longer shown here.'**
  String get accountRemoveBody;

  /// Before an account is removed: its identity should be backed up.
  ///
  /// In en, this message translates to:
  /// **'If its key is only on this device, make a backup first. Without one, the identity cannot be brought back.'**
  String get accountRemoveBackup;

  /// Before an account is removed that this device joined from another.
  ///
  /// In en, this message translates to:
  /// **'Its key is on another of your devices, which can add this one again.'**
  String get accountRemoveElsewhere;

  /// Checkbox when an account is removed: its files go too.
  ///
  /// In en, this message translates to:
  /// **'Delete its keys and messages from this device'**
  String get accountRemoveDelete;

  /// Under that checkbox: what happens when it is not ticked.
  ///
  /// In en, this message translates to:
  /// **'Otherwise they stay in this folder, and the account can be added again from it: {folder}'**
  String accountRemoveKept(String folder);

  /// When an account is removed whose folder the user made: the app does not delete it.
  ///
  /// In en, this message translates to:
  /// **'Its folder is left as it is: {folder}'**
  String accountRemoveUntouched(String folder);

  /// Button before an account is removed: opens the backup of its identity.
  ///
  /// In en, this message translates to:
  /// **'Back up first'**
  String get accountBackUpFirst;

  /// Why no account can be added.
  ///
  /// In en, this message translates to:
  /// **'This app runs {max} accounts at most.'**
  String accountsFull(int max);

  /// Why no account can be added or removed now.
  ///
  /// In en, this message translates to:
  /// **'You can add or remove an account once your call is over.'**
  String get accountsInCall;

  /// An account that did not start, and why.
  ///
  /// In en, this message translates to:
  /// **'{account} did not start: {reason}'**
  String accountFailed(String account, String reason);

  /// An account could not be added: the identity folder is in use by another.
  ///
  /// In en, this message translates to:
  /// **'This folder is already one of your accounts.'**
  String get accountFolderTaken;

  /// The first choice of the filter at the top of the lists: every account.
  ///
  /// In en, this message translates to:
  /// **'All'**
  String get accountFilterAll;

  /// Beside the account a new call or message goes from.
  ///
  /// In en, this message translates to:
  /// **'From'**
  String get accountFrom;

  /// In place of an account's name until the user has picked which one calls or writes.
  ///
  /// In en, this message translates to:
  /// **'Choose an account'**
  String get accountFromChoose;

  /// On a call coming in: which of the user's accounts is called.
  ///
  /// In en, this message translates to:
  /// **'For {account}'**
  String accountFor(String account);

  /// The call button, with the account that calls.
  ///
  /// In en, this message translates to:
  /// **'Call as {account}'**
  String callButtonAs(String account);

  /// In the empty message field: which account writes.
  ///
  /// In en, this message translates to:
  /// **'Message as {account}'**
  String messageHintAs(String account);

  /// Before the call history is cleared, with several accounts shown.
  ///
  /// In en, this message translates to:
  /// **'Delete the call history of all your accounts on this device?'**
  String get callsClearConfirmAll;

  /// Before the call history of one account is cleared.
  ///
  /// In en, this message translates to:
  /// **'Delete the call history of {account} on this device?'**
  String callsClearConfirmOf(String account);

  /// Heading in Settings over what belongs to one account; the account is chosen under it.
  ///
  /// In en, this message translates to:
  /// **'Settings of an account'**
  String get settingsOfAccount;

  /// Heading in Settings over what is the same for all accounts.
  ///
  /// In en, this message translates to:
  /// **'Settings of the app, for every account'**
  String get settingsOfApp;

  /// No description provided for @blockAction.
  ///
  /// In en, this message translates to:
  /// **'Block'**
  String get blockAction;

  /// No description provided for @blockTitle.
  ///
  /// In en, this message translates to:
  /// **'Block {who}?'**
  String blockTitle(String who);

  /// No description provided for @blockConfirm.
  ///
  /// In en, this message translates to:
  /// **'They can no longer call you, message you or see your presence, and their requests are not shown. You leave your conversation with them; its messages stay on this device until you delete them. In groups you share, their messages are hidden.\n\nThey are not told, but they may notice that you left.\n\nThis blocks them on this device only: block them on your other devices too.'**
  String get blockConfirm;

  /// No description provided for @blockDone.
  ///
  /// In en, this message translates to:
  /// **'{who} is blocked. You can unblock them in Contacts or Settings.'**
  String blockDone(String who);

  /// No description provided for @blockedTitle.
  ///
  /// In en, this message translates to:
  /// **'Blocked people'**
  String get blockedTitle;

  /// No description provided for @blockedIntro.
  ///
  /// In en, this message translates to:
  /// **'They cannot call or message you on this device. Unblocked, they can ask to reach you again, or answer if you write to them first; nothing you shared before is given back unless you choose to.'**
  String get blockedIntro;

  /// No description provided for @blockedClose.
  ///
  /// In en, this message translates to:
  /// **'Close'**
  String get blockedClose;

  /// No description provided for @blockedNone.
  ///
  /// In en, this message translates to:
  /// **'You have not blocked anyone on this device.'**
  String get blockedNone;

  /// No description provided for @blockedSince.
  ///
  /// In en, this message translates to:
  /// **'Blocked on {date}'**
  String blockedSince(String date);

  /// No description provided for @unblockAction.
  ///
  /// In en, this message translates to:
  /// **'Unblock'**
  String get unblockAction;

  /// No description provided for @unblockTitle.
  ///
  /// In en, this message translates to:
  /// **'Unblock {who}?'**
  String unblockTitle(String who);

  /// No description provided for @unblockAsk.
  ///
  /// In en, this message translates to:
  /// **'Only unblocked, they have to introduce themselves again, unless you write to them first.\n\nShared with again, they can call you, message you and follow your presence as before.'**
  String get unblockAsk;

  /// No description provided for @unblockAndShare.
  ///
  /// In en, this message translates to:
  /// **'Unblock and share again'**
  String get unblockAndShare;

  /// No description provided for @blockedMessage.
  ///
  /// In en, this message translates to:
  /// **'Message from someone you blocked'**
  String get blockedMessage;

  /// No description provided for @blockedMessageShow.
  ///
  /// In en, this message translates to:
  /// **'Show'**
  String get blockedMessageShow;
}

class _StringsDelegate extends LocalizationsDelegate<Strings> {
  const _StringsDelegate();

  @override
  Future<Strings> load(Locale locale) {
    return SynchronousFuture<Strings>(lookupStrings(locale));
  }

  @override
  bool isSupported(Locale locale) =>
      <String>['en'].contains(locale.languageCode);

  @override
  bool shouldReload(_StringsDelegate old) => false;
}

Strings lookupStrings(Locale locale) {
  // Lookup logic when language+country codes are specified.
  switch (locale.languageCode) {
    case 'en':
      {
        switch (locale.countryCode) {
          case 'XA':
            return StringsEnXa();
        }
        break;
      }
  }

  // Lookup logic when only language code is specified.
  switch (locale.languageCode) {
    case 'en':
      return StringsEn();
  }

  throw FlutterError(
    'Strings.delegate failed to load unsupported locale "$locale". This is likely '
    'an issue with the localizations generation tool. Please file an issue '
    'on GitHub with a reproducible sample app and the gen-l10n configuration '
    'that was used.',
  );
}
