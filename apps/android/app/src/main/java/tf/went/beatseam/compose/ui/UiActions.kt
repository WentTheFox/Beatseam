package tf.went.beatseam.compose.ui

import tf.went.beatseam.compose.AppStore
import uniffi.beatseam_viewmodel.Action

/** What screens can ask for: core actions, plus the ones that need a dialog the app owns. */
class UiActions(val store: AppStore, private val ask: (PlaylistRequest) -> Unit) {
    val toggleNotifications: () -> Unit = { store.core.toggleNotifications() }

    val dispatch: (Action) -> Unit = { action ->
        val openPlaylist = store.model?.playlist?.title
        when {
            action is Action.StartCreatePlaylist -> ask(PlaylistRequest.Create)
            action == Action.RenamePlaylist && openPlaylist != null -> ask(PlaylistRequest.Rename(openPlaylist))
            action == Action.DeletePlaylist && openPlaylist != null -> ask(PlaylistRequest.Delete(openPlaylist))
            else -> store.core.dispatch(action)
        }
    }
}
