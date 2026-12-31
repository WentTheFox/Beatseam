package tf.went.beatseam.compose.ui

import androidx.compose.material3.AlertDialog
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue

/** Naming a playlist of the person's own, or confirming its deletion. Both Rename and Delete carry its current name. */
sealed interface PlaylistRequest {
    data object Create : PlaylistRequest
    data class Rename(val name: String) : PlaylistRequest
    data class Delete(val name: String) : PlaylistRequest
}

@Composable
fun PlaylistDialog(request: PlaylistRequest, onConfirm: (String) -> Unit, onDismiss: () -> Unit) {
    var name by remember { mutableStateOf((request as? PlaylistRequest.Rename)?.name.orEmpty()) }
    val (title, confirm) = when (request) {
        PlaylistRequest.Create -> "New playlist" to "Create"
        is PlaylistRequest.Rename -> "Rename playlist" to "Rename"
        is PlaylistRequest.Delete -> "Delete playlist?" to "Delete"
    }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(title) },
        text = {
            if (request is PlaylistRequest.Delete) {
                Text("\"${request.name}\" will be deleted from your account, on every device. The songs in it are not deleted.")
            } else {
                OutlinedTextField(name, { name = it }, label = { Text("Playlist name") }, singleLine = true)
            }
        },
        confirmButton = {
            TextButton({ onConfirm(name); onDismiss() }, enabled = request is PlaylistRequest.Delete || name.isNotBlank()) { Text(confirm) }
        },
        dismissButton = { TextButton(onDismiss) { Text("Cancel") } },
    )
}
