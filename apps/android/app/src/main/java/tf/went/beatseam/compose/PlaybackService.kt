package tf.went.beatseam.compose

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ServiceInfo
import android.graphics.drawable.Icon
import androidx.compose.ui.graphics.asAndroidBitmap as toAndroidBitmap
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.media.MediaMetadata
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import uniffi.beatseam_viewmodel.Action
import uniffi.beatseam_viewmodel.AppViewModel
import uniffi.beatseam_viewmodel.MiniPlayerModel

/**
 * Keeps the process (and with it the Rust mixer) alive in the background, and gives the system its media controls,
 * audio focus and the "headphones unplugged" pause.
 */
class PlaybackService : Service() {
    private lateinit var store: AppStore
    private lateinit var session: MediaSession
    private lateinit var audio: AudioManager
    private lateinit var wakeLock: PowerManager.WakeLock
    private lateinit var focus: AudioFocusRequest
    private var hasFocus = false
    private var resumeOnFocus = false
    private var shown: Shown? = null

    /** What the notification and session were last built from. */
    private data class Shown(val title: String, val artist: String?, val art: String?, val playing: Boolean, val duration: Double)

    private val noisy = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) = pause()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        store = (application as BeatseamApplication).store
        audio = getSystemService(AudioManager::class.java)
        wakeLock = getSystemService(PowerManager::class.java).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "beatseam:playback")
        wakeLock.setReferenceCounted(false)
        getSystemService(NotificationManager::class.java)
            .createNotificationChannel(NotificationChannel(CHANNEL, "Playback", NotificationManager.IMPORTANCE_LOW))
        focus = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
            .setAudioAttributes(
                AudioAttributes.Builder()
                    .setUsage(AudioAttributes.USAGE_MEDIA)
                    .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                    .build(),
            )
            .setOnAudioFocusChangeListener(::onFocusChange)
            .build()
        session = MediaSession(this, "Beatseam").apply {
            setCallback(object : MediaSession.Callback() {
                override fun onPlay() = play()
                override fun onPause() = pause()
                override fun onSkipToNext() = store.dispatch(Action.NextTrack)
                override fun onSkipToPrevious() = store.dispatch(Action.PreviousTrack)
                override fun onSeekTo(pos: Long) = store.dispatch(Action.SeekTo(pos / 1000.0))
            })
            isActive = true
        }
        registerReceiver(noisy, IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY))
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            PLAY -> play()
            PAUSE -> pause()
            NEXT -> store.dispatch(Action.NextTrack)
            PREVIOUS -> store.dispatch(Action.PreviousTrack)
        }
        val model = store.model
        if (model == null) {
            stopSelf()
            return START_NOT_STICKY
        }
        shown = null
        update(model)
        store.onModelForService = ::update
        return START_NOT_STICKY
    }

    override fun onDestroy() {
        store.onModelForService = null
        store.serviceStopped()
        unregisterReceiver(noisy)
        audio.abandonAudioFocusRequest(focus)
        if (wakeLock.isHeld) wakeLock.release()
        session.release()
        super.onDestroy()
    }

    override fun onTaskRemoved(rootIntent: Intent?) {
        // Swiping the app away keeps music going; a paused app has nothing left to do.
        if (store.model?.miniPlayer?.isPlaying != true) stopSelf()
    }

    private fun playing() = store.model?.miniPlayer?.isPlaying == true

    private fun play() {
        if (!playing()) store.dispatch(Action.PlayPause)
    }

    private fun pause() {
        if (playing()) store.dispatch(Action.PlayPause)
    }

    private fun onFocusChange(change: Int) {
        when (change) {
            AudioManager.AUDIOFOCUS_GAIN -> {
                hasFocus = true
                if (resumeOnFocus) play()
                resumeOnFocus = false
            }
            AudioManager.AUDIOFOCUS_LOSS -> {
                hasFocus = false
                resumeOnFocus = false
                pause()
            }
            // Ducking is left to the system.
            AudioManager.AUDIOFOCUS_LOSS_TRANSIENT -> {
                hasFocus = false
                resumeOnFocus = playing()
                pause()
            }
        }
    }

    private fun update(model: AppViewModel) {
        val mini = model.miniPlayer
        if (mini.isPlaying && !hasFocus) {
            hasFocus = audio.requestAudioFocus(focus) == AudioManager.AUDIOFOCUS_REQUEST_GRANTED
        }
        if (mini.isPlaying) wakeLock.acquire() else if (wakeLock.isHeld) wakeLock.release()

        // The position is reported with a speed, so the system advances it itself between changes.
        session.setPlaybackState(
            PlaybackState.Builder()
                .setActions(
                    PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PAUSE or PlaybackState.ACTION_PLAY_PAUSE or
                        PlaybackState.ACTION_SKIP_TO_NEXT or PlaybackState.ACTION_SKIP_TO_PREVIOUS or PlaybackState.ACTION_SEEK_TO,
                )
                .setState(
                    if (mini.isPlaying) PlaybackState.STATE_PLAYING else PlaybackState.STATE_PAUSED,
                    (mini.positionSeconds * 1000).toLong(),
                    if (mini.isPlaying) 1f else 0f,
                )
                .build(),
        )

        val next = Shown(mini.title, mini.artist, mini.artUri, mini.isPlaying, mini.durationSeconds)
        if (next == shown) return
        shown = next
        val art = mini.artUri?.let { store.cover(it) }?.let { it.toAndroidBitmap() }
        session.setMetadata(
            MediaMetadata.Builder()
                .putString(MediaMetadata.METADATA_KEY_TITLE, mini.title)
                .putString(MediaMetadata.METADATA_KEY_ARTIST, mini.artist)
                .putLong(MediaMetadata.METADATA_KEY_DURATION, (mini.durationSeconds * 1000).toLong())
                .putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, art)
                .build(),
        )
        val notification = notification(mini)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            startForeground(ID, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK)
        } else {
            startForeground(ID, notification)
        }
    }

    private fun notification(mini: MiniPlayerModel): Notification {
        val open = PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        fun button(icon: Int, label: String, action: String) = Notification.Action.Builder(
            Icon.createWithResource(this, icon),
            label,
            PendingIntent.getService(this, 0, Intent(this, PlaybackService::class.java).setAction(action), PendingIntent.FLAG_IMMUTABLE),
        ).build()
        return Notification.Builder(this, CHANNEL)
            .setSmallIcon(android.R.drawable.ic_media_play)
            .setContentTitle(mini.title)
            .setContentText(mini.artist)
            .setContentIntent(open)
            .setOngoing(mini.isPlaying)
            .setOnlyAlertOnce(true)
            .addAction(button(android.R.drawable.ic_media_previous, "Previous", PREVIOUS))
            .addAction(
                if (mini.isPlaying) button(android.R.drawable.ic_media_pause, "Pause", PAUSE)
                else button(android.R.drawable.ic_media_play, "Play", PLAY),
            )
            .addAction(button(android.R.drawable.ic_media_next, "Next", NEXT))
            .setStyle(Notification.MediaStyle().setMediaSession(session.sessionToken).setShowActionsInCompactView(0, 1, 2))
            .build()
    }

    private companion object {
        const val CHANNEL = "playback"
        const val ID = 1
        const val PLAY = "tf.went.beatseam.rust.PLAY"
        const val PAUSE = "tf.went.beatseam.rust.PAUSE"
        const val NEXT = "tf.went.beatseam.rust.NEXT"
        const val PREVIOUS = "tf.went.beatseam.rust.PREVIOUS"
    }
}
