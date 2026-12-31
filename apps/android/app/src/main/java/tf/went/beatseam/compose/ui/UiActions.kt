package tf.went.beatseam.compose.ui

import tf.went.beatseam.compose.AppStore
import uniffi.beatseam_viewmodel.Action

/** What screens can ask for: core actions, plus the ones that need a dialog the app owns. */
class UiActions(val store: AppStore, private val namePlaylist: () -> Unit) {
    val toggleNotifications: () -> Unit = { store.core.toggleNotifications() }

    val dispatch: (Action) -> Unit = { action ->
        when (action) {
            is Action.StartCreatePlaylist -> namePlaylist()
            else -> store.core.dispatch(action)
        }
    }
}
