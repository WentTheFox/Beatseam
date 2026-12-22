package tf.went.beatseam.compose

import android.app.Application

class BeatseamApplication : Application() {
    override fun onCreate() {
        super.onCreate()
        NativeContext.initialize(applicationContext)
    }

    /** One core per process: the activity and the playback service both use it. */
    val store: AppStore by lazy { AppStore(this) }
}
