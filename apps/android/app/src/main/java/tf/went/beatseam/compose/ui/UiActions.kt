package tf.went.beatseam.compose.ui

import tf.went.beatseam.compose.AppStore
import uniffi.beatseam_viewmodel.Action

/** What screens can ask for: core actions, plus the ones that need a picker the app owns. */
class UiActions(val store: AppStore, private val pick: (PickRequest) -> Unit) {
    val toggleNotifications: () -> Unit = { store.core.toggleNotifications() }

    val dispatch: (Action) -> Unit = { action ->
        val core = store.core
        when (action) {
            Action.AddFolder -> pick(PickRequest("Choose a music folder", false, core::addFolder))
            Action.AddLyricsFolder, Action.AddLyricsFolderScope ->
                pick(PickRequest("Choose a lyrics folder", false, core::addLyricsFolder))
            Action.OpenLyricsPicker -> pick(PickRequest("Choose a lyrics file", true, core::pickLyricsFile))
            is Action.StartCreatePlaylist -> pick(
                PickRequest("Make a playlist from a folder", false) { core.createPlaylistFolder(action.rootId, it) },
            )
            else -> core.dispatch(action)
        }
    }
}
