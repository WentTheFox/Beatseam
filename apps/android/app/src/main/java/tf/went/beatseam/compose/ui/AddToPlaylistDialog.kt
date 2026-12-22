package tf.went.beatseam.compose.ui

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import uniffi.beatseam_viewmodel.Action
import uniffi.beatseam_viewmodel.LibraryModel

@Composable
fun AddToPlaylistDialog(rootId: String, library: LibraryModel?, ui: UiActions) {
    val playlists = library?.roots?.firstOrNull { it.rootId == rootId }?.playlists.orEmpty()
    AlertDialog(
        onDismissRequest = { ui.dispatch(Action.DismissAddToPlaylistDialog) },
        title = { Text("Add to playlist") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState())) {
                if (playlists.isEmpty()) Text("This folder has no playlists yet.")
                for (playlist in playlists) {
                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                        Text(playlist.name, Modifier.weight(1f))
                        TextButton({ ui.dispatch(Action.AddPendingTrackToPlaylist(playlist.playlistId, true)) }) { Text("Start") }
                        TextButton({ ui.dispatch(Action.AddPendingTrackToPlaylist(playlist.playlistId, false)) }) { Text("End") }
                    }
                }
            }
        },
        confirmButton = { TextButton({ ui.dispatch(Action.DismissAddToPlaylistDialog) }) { Text("Cancel") } },
    )
}
