package tf.went.beatseam.compose

import android.content.Context
import android.content.Intent
import android.graphics.BitmapFactory
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.util.LruCache
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import tf.went.beatseam.core.AppListener
import tf.went.beatseam.core.BeatseamCore
import uniffi.beatseam_viewmodel.Action
import uniffi.beatseam_viewmodel.AppViewModel
import uniffi.beatseam_viewmodel.TrackRowModel

/** The Kotlin end of the core: holds the latest snapshot for Compose and the playback service. */
class AppStore(private val context: Context) : AppListener {
    var model by mutableStateOf<AppViewModel?>(null)
        private set
    var rows by mutableStateOf<List<TrackRowModel>>(emptyList())
        private set

    private val main = Handler(Looper.getMainLooper())
    private val covers = object : LruCache<String, ImageBitmap>(16 * 1024 * 1024) {
        override fun sizeOf(key: String, value: ImageBitmap) = value.width * value.height * 4
    }

    /** Set by the playback service while it runs; called on the main thread. */
    var onModelForService: ((AppViewModel) -> Unit)? = null
    private var serviceRequested = false

    val core: BeatseamCore = BeatseamCore(
        context.filesDir.absolutePath,
        Build.MODEL,
        KeystoreSecretStorage(context),
        this,
    )

    fun dispatch(action: Action) = core.dispatch(action)

    fun cover(key: String): ImageBitmap? = covers.get(key) ?: core.cover(key)?.let { bytes ->
        decodeScaled(bytes)?.also { covers.put(key, it) }
    }

    private fun decodeScaled(bytes: ByteArray): ImageBitmap? {
        val options = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(bytes, 0, bytes.size, options)
        var sample = 1
        while (maxOf(options.outWidth, options.outHeight) / (sample * 2) >= 512) sample *= 2
        options.inJustDecodeBounds = false
        options.inSampleSize = sample
        return BitmapFactory.decodeByteArray(bytes, 0, bytes.size, options)?.asImageBitmap()
    }

    override fun onModel(model: AppViewModel) {
        this.model = model
        main.post {
            if (model.miniPlayer.isPlaying) startPlaybackService()
            onModelForService?.invoke(model)
        }
    }

    override fun onRows(rows: List<TrackRowModel>) {
        this.rows = rows
    }

    override fun onOpenUrl(url: String) {
        main.post {
            runCatching {
                context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
            }
        }
    }

    private fun startPlaybackService() {
        if (serviceRequested) return
        // Android refuses this from the background; playback started by the service itself keeps it running.
        serviceRequested = runCatching {
            context.startForegroundService(Intent(context, PlaybackService::class.java))
        }.isSuccess
    }

    fun serviceStopped() {
        serviceRequested = false
    }
}
