package com.feryx.dsip

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import org.json.JSONObject
import java.io.File

/**
 * A message told of by the system while no screen of the app is there to (found on a real device: a push woke the
 * phone, the message synced, and nothing said so). A push starts the Rust core in a process where Flutter may never
 * run (CoreLink), and the app's own alerts are Dart's: so while there is no Flutter engine, the core's `message`
 * events become notifications here. With an engine, Dart tells of them as it always did, and this does nothing.
 */
object MessageAlert {
    private const val TAG = "DsipMessages"
    private const val CHANNEL = "messages_woken"
    private const val NOTIFICATION_TAG = "message"

    /** The intent a notification here opens the app with, and the conversation (its group id) it told of. */
    const val OPEN = "com.feryx.dsip.OPEN_CONVERSATION"
    const val EXTRA_CONVERSATION = "conversation"

    /** Whether the user wants alerts for messages: Dart's `alerts.json` in the app's folder (on, when it is not there). */
    private fun wanted(context: Context): Boolean = try {
        val file = File(context.filesDir, "alerts.json")
        if (!file.exists()) {
            true
        } else {
            val j = JSONObject(file.readText())
            j.optBoolean("enabled", true) && j.optBoolean("messages", true)
        }
    } catch (e: Exception) {
        true
    }

    /** The core's `message` event: `{conversation, name, text?, what}`. */
    @Suppress("MissingPermission")
    fun show(context: Context, event: JSONObject) {
        // Dart is there: it tells of the message itself, in the app or by its own notification
        if (CallSystem.channel != null) return
        val app = context.applicationContext
        if (!wanted(app)) return
        val manager = NotificationManagerCompat.from(app)
        if (!manager.areNotificationsEnabled()) return
        try {
            app.getSystemService(NotificationManager::class.java).createNotificationChannel(
                NotificationChannel(CHANNEL, app.getString(R.string.messages_channel), NotificationManager.IMPORTANCE_HIGH),
            )
            val conversation = event.optString("conversation")
            val body = if (event.has("text")) {
                event.optString("text")
            } else if (event.optString("what") == "audio") {
                app.getString(R.string.message_voice)
            } else {
                app.getString(R.string.message_other)
            }
            val open = PendingIntent.getActivity(
                app,
                // one intent per conversation: with one request code for all, the latest's extra would be every one's
                conversation.hashCode(),
                Intent(app, MainActivity::class.java)
                    .setAction(OPEN)
                    .putExtra(EXTRA_CONVERSATION, conversation)
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP),
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
            val notification = NotificationCompat.Builder(app, CHANNEL)
                .setSmallIcon(R.mipmap.ic_launcher)
                .setCategory(NotificationCompat.CATEGORY_MESSAGE)
                .setContentTitle(event.optString("name"))
                .setContentText(body)
                .setStyle(NotificationCompat.BigTextStyle().bigText(body))
                .setPriority(NotificationCompat.PRIORITY_HIGH)
                .setAutoCancel(true)
                .setContentIntent(open)
                .build()
            // one per conversation: a later message of it takes the earlier one's place
            manager.notify(NOTIFICATION_TAG, conversation.hashCode(), notification)
        } catch (e: Exception) {
            Log.w(TAG, "the message was not told of", e)
        }
    }

    /** The app is in front: what these told of is on its screen. */
    fun clear(context: Context) {
        val manager = context.getSystemService(NotificationManager::class.java)
        manager.activeNotifications.filter { it.tag == NOTIFICATION_TAG }.forEach { manager.cancel(it.tag, it.id) }
    }
}
