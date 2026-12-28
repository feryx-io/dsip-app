package com.feryx.dsip

import android.Manifest
import android.app.KeyguardManager
import android.app.NotificationManager
import android.content.ActivityNotFoundException
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ApplicationInfo
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import android.webkit.MimeTypeMap
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import java.io.File
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel

/** The app's one activity: the Rust core told of the JVM before Dart opens it, and `dsip/mobile` for what the app
 * asks of the phone and the system's call screen (lib/src/mobile/platform.dart). As Anvil's U4a and U4b. */
class MainActivity : FlutterActivity() {
    private var microphoneAnswer: MethodChannel.Result? = null
    private var cameraAnswer: MethodChannel.Result? = null

    /** What a notification tapped to come here points at (Dart's alert payload), until Dart takes it. */
    private var opened: String? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        // Before Dart opens the library: its audio (cpal's oboe) needs the JVM. The app's calls reach Telecom from here
        // on, Dart or not (A5d-2).
        CoreLink.start(this)
        // Where the app is woken: the token, when built with a push gateway and Firebase.
        Push.register(this)
        super.onCreate(savedInstanceState)
        // Over the lock screen only while there is a call to answer or end.
        CallSystem.onCalls = { any -> overLockScreen(any) }
        overLockScreen(CallSystem.calls.isNotEmpty())
        answerFrom(intent)
        openFrom(intent)
    }

    override fun onDestroy() {
        CallSystem.onCalls = null
        super.onDestroy()
    }

    private fun overLockScreen(on: Boolean) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O_MR1) {
            setShowWhenLocked(on)
            setTurnScreenOn(on)
        }
    }

    /** Whether the phone is locked behind a PIN, pattern, password or biometric: the app then shows its calls only. */
    private fun deviceLocked(): Boolean = (getSystemService(Context.KEYGUARD_SERVICE) as KeyguardManager).isDeviceLocked

    /**
     * Whether a call ringing in may fill the screen of a locked phone (CallService's full-screen intent). Android 14 made
     * it a setting of its own, off for some installs: the call is then a notification only, and unlocking shows
     * whatever was open before (found on a real device).
     */
    private fun callScreenAllowed(): Boolean =
        Build.VERSION.SDK_INT < Build.VERSION_CODES.UPSIDE_DOWN_CAKE ||
            getSystemService(NotificationManager::class.java).canUseFullScreenIntent()

    /** The system's page with that setting for this app, or the app's notification settings where there is none. */
    private fun openCallScreenSettings() {
        val pages = buildList {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
                add(Intent(Settings.ACTION_MANAGE_APP_USE_FULL_SCREEN_INTENT, Uri.fromParts("package", packageName, null)))
            }
            add(Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, packageName))
        }
        for (page in pages) {
            try {
                startActivity(page)
                return
            } catch (e: ActivityNotFoundException) {
                // the next one
            }
        }
    }

    private fun tellLocked() {
        CallSystem.channel?.invokeMethod("locked", deviceLocked())
    }

    /** The user unlocked the phone while the app showed over the lock screen. */
    private val unlocked = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) = tellLocked()
    }

    override fun onStart() {
        super.onStart()
        ContextCompat.registerReceiver(this, unlocked, IntentFilter(Intent.ACTION_USER_PRESENT), ContextCompat.RECEIVER_NOT_EXPORTED)
        tellLocked()
    }

    override fun onStop() {
        unregisterReceiver(unlocked)
        super.onStop()
    }

    override fun onResume() {
        super.onResume()
        tellLocked()
        // what the system told of messages while the app's screens were away is on them now
        MessageAlert.clear(this)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        answerFrom(intent)
        openFrom(intent)
    }

    /**
     * A message's notification (MessageAlert) tapped: its conversation is kept for Dart, which is told there is
     * something to take when it runs already, and asks by itself once it has started when it does not yet.
     */
    private fun openFrom(intent: Intent?) {
        // A dsip: link opened (an invitation's page): Dart reads it and asks the user; nothing is done with it here.
        if (intent?.action == Intent.ACTION_VIEW) {
            val link = intent.data
            if (link != null && link.scheme.equals("dsip", ignoreCase = true)) {
                val text = link.toString()
                if (text.length <= 2048) {
                    opened = "link:$text"
                    CallSystem.channel?.invokeMethod("opened", null)
                }
            }
            // the activity made again (a turn of the screen) does not open it twice
            intent.action = null
            intent.data = null
            return
        }
        if (intent?.action != MessageAlert.OPEN) return
        val conversation = intent.getStringExtra(MessageAlert.EXTRA_CONVERSATION)
        if (!conversation.isNullOrEmpty()) {
            opened = "conversation:$conversation"
            CallSystem.channel?.invokeMethod("opened", null)
        }
        // the activity made again (a turn of the screen) does not open it twice
        intent.action = null
    }

    /** Answer pressed on the call's notification opens the app here. */
    private fun answerFrom(intent: Intent?) {
        if (intent?.action != CallService.ANSWER) return
        // The activity is exported (the launcher, links): only the notification's own action answers a call.
        if (!CallService.ours(intent)) {
            intent.action = null
            return
        }
        // A pushed call's id is below zero (CallSystem.reportPushed).
        val call = intent.getLongExtra(CallService.EXTRA_CALL, Long.MIN_VALUE)
        if (call != Long.MIN_VALUE) CallSystem.emit("answer", call)
        intent.action = null
    }

    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        VideoTextures.register(flutterEngine)
        val channel = MethodChannel(flutterEngine.dartExecutor.binaryMessenger, "dsip/mobile")
        CallSystem.channel = channel
        channel.setMethodCallHandler { call, result ->
            when (call.method) {
                "requestMicrophone" -> requestMicrophone(result)
                "requestCamera" -> requestCamera(result)
                // AAudio needs nothing set up front: Telecom sets the call's audio mode and routes it.
                "startAudio" -> result.success(null)
                "audioRoutes" -> result.success(CallSystem.audioRoutes())
                "openFile" -> result.success(openFile(call.text("path"), call.argument<String>("type")))
                "shareFile" -> result.success(shareFile(call.text("path"), call.argument<String>("type")))
                "setAudioRoute" -> {
                    CallSystem.setAudioRoute(call.text("route"))
                    result.success(null)
                }
                "tellMessage" -> result.success(
                    MessageAlert.tell(
                        this,
                        MessageAlert.Told(
                            call.argument<String>("conversation").orEmpty(),
                            call.argument<String>("message").orEmpty(),
                            call.argument<String>("name").orEmpty(),
                            call.argument<String>("text").orEmpty(),
                        ),
                    ),
                )
                "deviceName" -> result.success(android.os.Build.MODEL)
                "playOn" -> result.success(CallSystem.playOn(this, call.argument<String>("where")))
                "setProximity" -> {
                    CallSystem.setProximity(this, call.argument<Boolean>("on") == true)
                    result.success(null)
                }
                "reportIncoming" -> {
                    CallSystem.reportIncoming(this, call.id(), call.text("name"), call.text("address"))
                    result.success(null)
                }
                "reportOutgoing" -> {
                    CallSystem.reportOutgoing(this, call.id(), call.text("name"), call.text("address"))
                    result.success(null)
                }
                "reportConnected" -> {
                    CallSystem.reportConnected(this, call.id())
                    result.success(null)
                }
                "reportEnded" -> {
                    CallSystem.reportEnded(this, call.id())
                    result.success(null)
                }
                // The calls Telecom has now, by id (a pushed call's below zero): what the app's tests look at.
                "deviceLocked" -> result.success(deviceLocked())
                "callScreenAllowed" -> result.success(callScreenAllowed())
                "openCallScreenSettings" -> {
                    openCallScreenSettings()
                    result.success(null)
                }
                "unlock" -> {
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                        (getSystemService(Context.KEYGUARD_SERVICE) as KeyguardManager).requestDismissKeyguard(this, null)
                    }
                    result.success(null)
                }
                "takeOpened" -> {
                    result.success(opened)
                    opened = null
                }
                "systemCalls" -> result.success(CallSystem.calls.keys.toList())
                // A push as FCM delivers one (its `dsip-wake` data), for the app's tests on a device with no Firebase
                // project; debug builds only.
                "deliverPush" -> {
                    if (applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE == 0) {
                        result.notImplemented()
                    } else {
                        Push.handle(this, call.arguments<Map<String, String>>() ?: emptyMap())
                        result.success(null)
                    }
                }
                else -> result.notImplemented()
            }
        }
    }

    override fun cleanUpFlutterEngine(flutterEngine: FlutterEngine) {
        VideoTextures.clear()
        CallSystem.channel = null
        super.cleanUpFlutterEngine(flutterEngine)
    }

    /** Dart's ints arrive as Integer or Long by size. */
    private fun MethodCall.id(): Long = (argument<Number>("id") ?: -1).toLong()

    private fun MethodCall.text(key: String): String = argument<String>(key) ?: ""

    /**
     * Open the file at [path] in the app the user has for its [type] (a media type; else guessed from its name): as a
     * content: URI it may read, since Android 7 refuses a file: one. Whether an app took it.
     */
    private fun openFile(path: String, type: String?): Boolean {
        val file = File(path)
        val uri = try {
            FileProvider.getUriForFile(this, "$packageName.files", file)
        } catch (e: IllegalArgumentException) {
            return false // not under the app's files or cache
        }
        // By the file's own ending where the system knows it: `type` is what its sender called it.
        val mime = MimeTypeMap.getSingleton().getMimeTypeFromExtension(file.extension.lowercase())
            ?: type?.takeIf { it.isNotBlank() }
            ?: "application/octet-stream"
        val view = Intent(Intent.ACTION_VIEW)
            .setDataAndType(uri, mime)
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        return try {
            startActivity(view)
            true
        } catch (e: ActivityNotFoundException) {
            false
        }
    }

    /**
     * Offer the file at [path] (one under the app's files or cache: the app's log, from its settings) to the system's
     * share sheet, as a content: URI the app chosen may read. Whether the sheet opened.
     */
    private fun shareFile(path: String, type: String?): Boolean {
        val uri = try {
            FileProvider.getUriForFile(this, "$packageName.files", File(path))
        } catch (e: IllegalArgumentException) {
            return false // not under the app's files or cache
        }
        val send = Intent(Intent.ACTION_SEND)
            .setType(type?.takeIf { it.isNotBlank() } ?: "text/plain")
            .putExtra(Intent.EXTRA_STREAM, uri)
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        // the chooser reads the grant from the clip data
        send.clipData = android.content.ClipData.newRawUri(null, uri)
        return try {
            startActivity(Intent.createChooser(send, null))
            true
        } catch (e: ActivityNotFoundException) {
            false
        }
    }

    private fun requestMicrophone(result: MethodChannel.Result) {
        // The call's notification (Android 13 on) is asked for alongside.
        val wanted = buildList {
            add(Manifest.permission.RECORD_AUDIO)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) add(Manifest.permission.POST_NOTIFICATIONS)
        }.filter { checkSelfPermission(it) != PackageManager.PERMISSION_GRANTED }
        if (wanted.isEmpty()) {
            result.success(true)
            return
        }
        // One question at a time; an earlier ask still waiting is answered no.
        microphoneAnswer?.success(false)
        microphoneAnswer = result
        requestPermissions(wanted.toTypedArray(), MICROPHONE)
    }

    /** The camera, for a video call: whether the app may use it, asking the user if it has not been decided. */
    private fun requestCamera(result: MethodChannel.Result) {
        if (checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) {
            result.success(true)
            return
        }
        cameraAnswer?.success(false)
        cameraAnswer = result
        requestPermissions(arrayOf(Manifest.permission.CAMERA), CAMERA)
    }

    override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<out String>, grantResults: IntArray) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        if (requestCode == CAMERA) {
            cameraAnswer?.success(checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED)
            cameraAnswer = null
        }
        if (requestCode == MICROPHONE) {
            microphoneAnswer?.success(
                checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED,
            )
            microphoneAnswer = null
        }
    }

    private companion object {
        const val MICROPHONE = 1
        const val CAMERA = 2
    }
}
