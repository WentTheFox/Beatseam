package tf.went.beatseam.compose

import android.content.Context

/** Hands the application context to the Rust side, which the audio output needs. */
object NativeContext {
    init {
        System.loadLibrary("beatseam_ffi")
    }

    external fun initialize(context: Context)
}
