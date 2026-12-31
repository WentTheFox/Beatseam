package tf.went.beatseam.compose.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import uniffi.beatseam_viewmodel.HeaderModel
import uniffi.beatseam_viewmodel.Icon
import uniffi.beatseam_viewmodel.LibraryModel
import uniffi.beatseam_viewmodel.PlaylistScreenModel
import uniffi.beatseam_viewmodel.TrackRowModel

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun PlaylistPane(playlist: PlaylistScreenModel, rows: List<TrackRowModel>, library: LibraryModel?, header: HeaderModel, ui: UiActions) {
    val palette = LocalPalette.current
    var query by rememberSaveable { mutableStateOf("") }
    Column(Modifier.fillMaxSize()) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 4.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            ControlIcon(playlist.back, ui.dispatch, Icon.BACK)
            Column(Modifier.weight(1f)) {
                Text(playlist.title, style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text("${playlist.rootName} - ${playlist.trackCount} track(s)", style = MaterialTheme.typography.bodySmall, color = palette.faded(0.6f))
            }
            HeaderActions(header, ui)
        }
        OutlinedTextField(
            query,
            {
                query = it
                ui.store.core.setSearchQuery(it)
            },
            Modifier.fillMaxWidth().padding(horizontal = 16.dp),
            placeholder = { Text(playlist.trackList.searchPlaceholder) },
            singleLine = true,
        )
        FlowRow(Modifier.padding(horizontal = 16.dp), Arrangement.spacedBy(8.dp), itemVerticalAlignment = Alignment.CenterVertically) {
            for (control in playlist.trackList.toolbar + playlist.toolbarExtra) ControlButton(control, ui.dispatch)
            playlist.trackList.selectedCountLabel?.let { Text(it, color = palette.faded(0.7f)) }
        }
        playlist.notice?.let { Text(it, Modifier.padding(horizontal = 16.dp), color = palette.faded(0.7f)) }
        playlist.emptyMessage?.let { Text(it, Modifier.padding(32.dp), color = palette.faded(0.6f)) }
        LazyColumn(Modifier.fillMaxSize()) {
            itemsIndexed(rows) { index, row -> TrackRow(row, index, ui) }
        }
    }
    playlist.addTrackDialogAction?.let { AddToPlaylistDialog(playlist.rootId, library, ui) }
}
