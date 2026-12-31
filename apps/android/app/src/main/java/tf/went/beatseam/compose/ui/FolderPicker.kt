package tf.went.beatseam.compose.ui

import android.os.Environment
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import java.io.File
import uniffi.beatseam_viewmodel.Icon

/** What the picker is for: a folder, or a `.lrc` file. */
data class PickRequest(val title: String, val pickFile: Boolean, val onPicked: (String) -> Unit)

/** A plain file browser: the system's folder picker hands out SAF grants, which the core does not use. */
@Composable
fun FolderPicker(request: PickRequest, onDismiss: () -> Unit) {
    val top = remember { Environment.getExternalStorageDirectory() }
    var dir by remember { mutableStateOf(top) }
    val entries = remember(dir) {
        dir.listFiles().orEmpty()
            .filter { !it.name.startsWith(".") && (it.isDirectory || request.pickFile && it.name.endsWith(".lrc", true)) }
            .sortedWith(compareBy({ !it.isDirectory }, { it.name.lowercase() }))
    }
    fun pick(file: File) {
        request.onPicked(file.absolutePath)
        onDismiss()
    }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(request.title) },
        text = {
            LazyColumn(Modifier.height(420.dp)) {
                item { Text(dir.absolutePath, Modifier.padding(bottom = 8.dp)) }
                if (dir != top) item { Entry("..", true) { dir = dir.parentFile ?: top } }
                items(entries, { it.name }) { file ->
                    Entry(file.name, file.isDirectory) { if (file.isDirectory) dir = file else pick(file) }
                }
            }
        },
        confirmButton = { if (!request.pickFile) TextButton({ pick(dir) }) { Text("Use this folder") } },
        dismissButton = { TextButton(onDismiss) { Text("Cancel") } },
    )
}

@Composable
private fun Entry(name: String, isFolder: Boolean, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().clickable(onClick = onClick).padding(vertical = 12.dp),
        Arrangement.spacedBy(12.dp),
        Alignment.CenterVertically,
    ) {
        MdiIcon(if (isFolder) Icon.FOLDER else Icon.SUBTITLES, null, 20.dp)
        Text(name)
    }
}
