package com.feryx.dsip

import android.app.KeyguardManager
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.app.RemoteInput
import org.json.JSONObject
import java.io.File

/**
 * A message told of by the system while no screen of the app is there to (found on a real device: a push woke the
 * phone, the message synced, and nothing said so). A push starts the Rust core in a process where Flutter may never
 * run (CoreLink), and the app's own alerts are Dart's: so while there is no Flutter engine, the core's `message`
 * events become notifications here ([show]). With an engine, Dart decides what is told of, and has it shown here too
 * ([tell]): one notification, with the same buttons, whether or not Dart runs.
 */
object MessageAlert {
    private const val TAG = "DsipMessages"
    private const val CHANNEL = "messages_woken"
    private const val NOTIFICATION_TAG = "message"

    /** The intent a notification here opens the app with, and the conversation (its group id) it told of. */
    const val OPEN = "com.feryx.dsip.OPEN_CONVERSATION"
    const val EXTRA_CONVERSATION = "conversation"

    /** What its buttons send [MessageActionReceiver], and the message they are about. */
    const val REPLY = "com.feryx.dsip.REPLY"
    const val READ = "com.feryx.dsip.MARK_READ"
    const val EXTRA_MESSAGE = "message"
    const val EXTRA_REPLY = "reply"
    private const val EXTRA_NAME = "name"
    private const val EXTRA_TEXT = "text"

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

    /** What one notification tells of: a message, its conversation (the group id), who sent it and what it says. */
    data class Told(val conversation: String, val message: String, val name: String, val text: String)

    /** The core's `message` event: `{conversation, message, name, text?, what}`. */
    fun show(context: Context, event: JSONObject) {
        // Dart is there: it tells of the message itself, in the app or by [tell]
        if (CallSystem.channel != null) return
        val app = context.applicationContext
        if (!wanted(app)) return
        val body = if (event.has("text")) {
            event.optString("text")
        } else if (event.optString("what") == "audio") {
            app.getString(R.string.message_voice)
        } else {
            app.getString(R.string.message_other)
        }
        tell(app, Told(event.optString("conversation"), event.optString("message"), event.optString("name"), body))
    }

    /**
     * Show [told], with Reply and Mark as read; [quiet] when it is there already and only changes. A reply is written
     * on an unlocked phone only: anyone may hold a locked one. Whether it is shown.
     */
    @Suppress("MissingPermission")
    fun tell(context: Context, told: Told, quiet: Boolean = false): Boolean {
        val app = context.applicationContext
        val manager = NotificationManagerCompat.from(app)
        if (!manager.areNotificationsEnabled()) return false
        return try {
            app.getSystemService(NotificationManager::class.java).createNotificationChannel(
                NotificationChannel(CHANNEL, app.getString(R.string.messages_channel), NotificationManager.IMPORTANCE_HIGH),
            )
            val open = PendingIntent.getActivity(
                app,
                // one intent per conversation: with one request code for all, the latest's extra would be every one's
                told.conversation.hashCode(),
                Intent(app, MainActivity::class.java)
                    .setAction(OPEN)
                    .putExtra(EXTRA_CONVERSATION, told.conversation)
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP),
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
            )
            val reply = NotificationCompat.Action.Builder(
                0,
                app.getString(R.string.message_reply),
                // the system writes the reply into the intent
                action(app, REPLY, told, if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) PendingIntent.FLAG_MUTABLE else 0),
            )
                .addRemoteInput(RemoteInput.Builder(EXTRA_REPLY).setLabel(app.getString(R.string.message_reply)).build())
                .setSemanticAction(NotificationCompat.Action.SEMANTIC_ACTION_REPLY)
                .setShowsUserInterface(false)
                .setAuthenticationRequired(true)
                .build()
            val read = NotificationCompat.Action.Builder(
                0,
                app.getString(R.string.message_mark_read),
                action(app, READ, told, PendingIntent.FLAG_IMMUTABLE),
            )
                .setSemanticAction(NotificationCompat.Action.SEMANTIC_ACTION_MARK_AS_READ)
                .setShowsUserInterface(false)
                .build()
            val notification = NotificationCompat.Builder(app, CHANNEL)
                .setSmallIcon(R.drawable.ic_stat_dsip)
                .setCategory(NotificationCompat.CATEGORY_MESSAGE)
                .setContentTitle(told.name)
                .setContentText(told.text)
                .setStyle(NotificationCompat.BigTextStyle().bigText(told.text))
                .setPriority(NotificationCompat.PRIORITY_HIGH)
                .setAutoCancel(true)
                .setOnlyAlertOnce(quiet)
                .setContentIntent(open)
                .addAction(reply)
                .addAction(read)
                .addExtras(Bundle().apply { putString(EXTRA_MESSAGE, told.message) })
                .build()
            // one per conversation: a later message of it takes the earlier one's place
            manager.notify(NOTIFICATION_TAG, told.conversation.hashCode(), notification)
            true
        } catch (e: Exception) {
            Log.w(TAG, "the message was not told of", e)
            false
        }
    }

    /** What pressing one of [told]'s buttons sends [MessageActionReceiver]. */
    private fun action(app: Context, action: String, told: Told, flags: Int): PendingIntent = PendingIntent.getBroadcast(
        app,
        told.conversation.hashCode(),
        Intent(app, MessageActionReceiver::class.java)
            .setAction(action)
            .putExtra(EXTRA_CONVERSATION, told.conversation)
            .putExtra(EXTRA_MESSAGE, told.message)
            .putExtra(EXTRA_NAME, told.name)
            .putExtra(EXTRA_TEXT, told.text),
        PendingIntent.FLAG_UPDATE_CURRENT or flags,
    )

    /** What the button that sent [intent] was told with. */
    fun told(intent: Intent): Told? {
        fun extra(name: String) = intent.getStringExtra(name).orEmpty()
        val conversation = extra(EXTRA_CONVERSATION)
        if (conversation.isEmpty()) return null
        return Told(conversation, extra(EXTRA_MESSAGE), extra(EXTRA_NAME), extra(EXTRA_TEXT))
    }

    /** [told] has been dealt with: its notification goes, unless it tells of a later message by now. */
    fun done(context: Context, told: Told) {
        val manager = context.getSystemService(NotificationManager::class.java)
        manager.activeNotifications
            .filter { it.tag == NOTIFICATION_TAG && it.id == told.conversation.hashCode() }
            .filter { it.notification.extras.getString(EXTRA_MESSAGE) == told.message }
            .forEach { manager.cancel(it.tag, it.id) }
    }

    /** The app is in front: what these told of is on its screen. */
    fun clear(context: Context) {
        val manager = context.getSystemService(NotificationManager::class.java)
        manager.activeNotifications.filter { it.tag == NOTIFICATION_TAG }.forEach { manager.cancel(it.tag, it.id) }
    }
}

/** Reply or Mark as read pressed on a message's notification: for the core, with or without Dart. */
class MessageActionReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val app = context.applicationContext
        val told = MessageAlert.told(intent) ?: return
        val action = JSONObject().put("conversation", told.conversation).put("message", told.message)
        var written: String? = null
        when (intent.action) {
            MessageAlert.READ -> action.put("action", "read")
            MessageAlert.REPLY -> {
                val text = RemoteInput.getResultsFromIntent(intent)?.getCharSequence(MessageAlert.EXTRA_REPLY)?.toString()?.trim()
                // Android before 12 leaves the unlocking to its lock screen's own rule: not sent if it let this through
                val locked = app.getSystemService(KeyguardManager::class.java).isDeviceLocked
                if (text.isNullOrEmpty() || locked) {
                    MessageAlert.tell(app, told, quiet = true)
                    return
                }
                written = text
                action.put("action", "reply").put("text", text)
            }
            else -> return
        }
        // the process is kept until the core has it on its way
        val pending = goAsync()
        CoreLink.actOnMessage(app, action) { error ->
            if (error == null || written == null) {
                MessageAlert.done(app, told)
            } else {
                MessageAlert.tell(app, told.copy(text = app.getString(R.string.message_not_sent, written)), quiet = true)
            }
            pending.finish()
        }
    }
}
