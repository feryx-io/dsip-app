package com.feryx.dsip

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.media.AudioAttributes
import android.media.AudioDeviceInfo
import android.media.AudioManager
import android.media.MediaPlayer
import android.media.RingtoneManager
import android.os.Build
import android.os.IBinder
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.app.Person
import androidx.core.app.ServiceCompat
import androidx.core.content.ContextCompat

/**
 * Runs while the app has a call (app plan A5b, as Anvil's U4b): a foreground service, so the call keeps
 * its microphone when the user leaves the app, and its notification is the
 * call's screen outside the app — ringing, with Answer and Decline, for a
 * call coming in (and on the lock screen); with Hang up once it is up.
 */
class CallService : Service() {
    companion object {
        private const val TAG = "DsipCalls"
        private const val NOTIFICATION = 7
        // A channel keeps the sound it was first made with: the one that rang by its sound is replaced, not changed.
        private const val RINGING_OLD = "calls_ringing"
        private const val RINGING = "calls_ringing_shown"
        private const val ONGOING = "calls_ongoing"
        const val ANSWER = "com.feryx.dsip.ANSWER"
        const val END = "com.feryx.dsip.END"
        const val EXTRA_CALL = "call"
        const val EXTRA_TOKEN = "token"

        /** Rides on the Answer action, which opens the activity: an intent from anywhere else does not carry it. */
        private val token: Long = java.security.SecureRandom().nextLong()

        /** Whether `intent` is the Answer action this process put on its own notification. */
        fun ours(intent: Intent): Boolean = intent.hasExtra(EXTRA_TOKEN) && intent.getLongExtra(EXTRA_TOKEN, 0L) == token

        var appContext: Context? = null
        private var running = false

        /** The ringtone while it rings. */
        private var ringtone: MediaPlayer? = null

        /**
         * Ring while a call rings in and none is up (found on real devices: the notification's sound was not heard):
         * the user's ringtone, at the ringer's volume, so a silenced phone stays silent. A self-managed call's ringing
         * is the app's to do; Telecom does not ring for it. On the phone's speaker, asked for by name: while Telecom
         * holds the call, sound left to find its own way comes out of the earpiece (found on a real device).
         */
        private fun ring(context: Context) {
            val calls = CallSystem.calls.values
            val wanted = calls.any { it.incoming && !it.connected && !it.answerWhenReady && !it.answering } && calls.none { it.connected && !it.held }
            if (!wanted) {
                ringtone?.let { runCatching { it.stop() }; runCatching { it.release() } }
                ringtone = null
                return
            }
            if (ringtone != null) return
            val player = MediaPlayer()
            try {
                val uri = RingtoneManager.getActualDefaultRingtoneUri(context, RingtoneManager.TYPE_RINGTONE)
                    ?: RingtoneManager.getDefaultUri(RingtoneManager.TYPE_RINGTONE)
                player.setAudioAttributes(
                    AudioAttributes.Builder()
                        .setUsage(AudioAttributes.USAGE_NOTIFICATION_RINGTONE)
                        .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
                        .build(),
                )
                player.setDataSource(context, uri)
                player.isLooping = true
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                    context.getSystemService(AudioManager::class.java)
                        .getDevices(AudioManager.GET_DEVICES_OUTPUTS)
                        .firstOrNull { it.type == AudioDeviceInfo.TYPE_BUILTIN_SPEAKER }
                        ?.let { player.setPreferredDevice(it) }
                }
                player.prepare()
                player.start()
                ringtone = player
            } catch (e: Exception) {
                Log.w(TAG, "no ringtone", e)
                runCatching { player.release() }
            }
        }

        /** Start, refresh or stop the service for the calls there are now. */
        fun update(context: Context) {
            appContext = context.applicationContext
            val app = context.applicationContext
            CallSystem.onCalls?.invoke(CallSystem.calls.isNotEmpty())
            ring(app)
            if (CallSystem.calls.isEmpty()) {
                if (running) app.stopService(Intent(app, CallService::class.java))
                NotificationManagerCompat.from(app).cancel(NOTIFICATION)
                return
            }
            try {
                ContextCompat.startForegroundService(app, Intent(app, CallService::class.java))
            } catch (e: Exception) {
                // Started from the background, which Android may refuse: the
                // notification alone still rings and answers.
                Log.w(TAG, "the call's service did not start", e)
                post(app)
            }
        }

        private fun channels(context: Context) {
            val manager = context.getSystemService(NotificationManager::class.java)
            val ringing = NotificationChannel(
                RINGING,
                context.getString(R.string.calls_ringing_channel),
                NotificationManager.IMPORTANCE_HIGH,
            ).apply {
                // the ringing is `ring`'s; the notification shows the call and vibrates
                setSound(null, null)
                enableVibration(true)
            }
            val ongoing = NotificationChannel(
                ONGOING,
                context.getString(R.string.calls_ongoing_channel),
                NotificationManager.IMPORTANCE_LOW,
            )
            manager.deleteNotificationChannel(RINGING_OLD)
            manager.createNotificationChannel(ringing)
            manager.createNotificationChannel(ongoing)
        }

        private fun pending(context: Context, action: String, call: Long, activity: Boolean): PendingIntent {
            val flags = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
            val code = (call * 4 + if (action == ANSWER) 1 else 2).toInt()
            return if (activity) {
                val intent = Intent(context, MainActivity::class.java)
                    .setAction(action)
                    .putExtra(EXTRA_CALL, call)
                    .putExtra(EXTRA_TOKEN, token)
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)
                PendingIntent.getActivity(context, code, intent, flags)
            } else {
                val intent = Intent(context, CallActionReceiver::class.java)
                    .setAction(action)
                    .putExtra(EXTRA_CALL, call)
                PendingIntent.getBroadcast(context, code, intent, flags)
            }
        }

        /** The notification for the calls there are: ringing first. */
        fun notification(context: Context): Notification? {
            channels(context)
            val ringing = CallSystem.calls.values.firstOrNull { it.incoming && !it.connected }
            val call = ringing ?: CallSystem.calls.values.let { all -> all.lastOrNull { !it.held } ?: all.lastOrNull() } ?: return null
            val person = Person.Builder().setName(call.name.ifEmpty { call.address }).setImportant(true).build()
            val open = PendingIntent.getActivity(
                context,
                0,
                Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
            val builder = NotificationCompat.Builder(context, if (ringing != null) RINGING else ONGOING)
                .setSmallIcon(R.drawable.ic_stat_dsip)
                .setCategory(NotificationCompat.CATEGORY_CALL)
                .setOngoing(true)
                .setContentIntent(open)
                .setContentText(call.address)
            if (ringing != null) {
                builder
                    .setPriority(NotificationCompat.PRIORITY_MAX)
                    .setFullScreenIntent(open, true)
                    .setStyle(
                        NotificationCompat.CallStyle.forIncomingCall(
                            person,
                            pending(context, END, call.id, activity = false),
                            pending(context, ANSWER, call.id, activity = true),
                        ),
                    )
            } else {
                builder.setStyle(
                    NotificationCompat.CallStyle.forOngoingCall(
                        person,
                        pending(context, END, call.id, activity = false),
                    ),
                )
            }
            val notification = builder.build()
            // A call ringing in rings until it is answered or gone.
            if (ringing != null) notification.flags = notification.flags or Notification.FLAG_INSISTENT
            return notification
        }

        @Suppress("MissingPermission")
        private fun post(context: Context) {
            val manager = NotificationManagerCompat.from(context)
            if (!manager.areNotificationsEnabled()) return
            notification(context)?.let { manager.notify(NOTIFICATION, it) }
        }
    }

    override fun onBind(intent: Intent?): IBinder? = null

    /** What the service comes forward with when the calls ended before it started: shown for an instant. */
    private fun placeholder(): Notification {
        channels(this)
        return NotificationCompat.Builder(this, ONGOING)
            .setSmallIcon(R.drawable.ic_stat_dsip)
            .setCategory(NotificationCompat.CATEGORY_CALL)
            .setContentTitle(getString(R.string.app_name))
            .build()
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        // A service started with startForegroundService must come forward within seconds, even to stop at once:
        // otherwise Android ends the app (ForegroundServiceDidNotStartInTimeException). The calls may have ended
        // between `update` starting it and here, and then there is no call's notification to show.
        val notification = notification(this)
        var types = 0
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            types = ServiceInfo.FOREGROUND_SERVICE_TYPE_PHONE_CALL
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R &&
            checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED
        ) {
            types = types or ServiceInfo.FOREGROUND_SERVICE_TYPE_MICROPHONE
        }
        try {
            ServiceCompat.startForeground(this, NOTIFICATION, notification ?: placeholder(), types)
            running = notification != null
        } catch (e: Exception) {
            Log.w(TAG, "the call's service could not come forward", e)
            post(this)
            stopSelf()
            return START_NOT_STICKY
        }
        if (notification == null) {
            ServiceCompat.stopForeground(this, ServiceCompat.STOP_FOREGROUND_REMOVE)
            stopSelf()
        }
        return START_NOT_STICKY
    }

    override fun onDestroy() {
        running = false
        super.onDestroy()
    }
}
