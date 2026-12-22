package tf.went.beatseam.compose.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import uniffi.beatseam_viewmodel.HeaderModel
import uniffi.beatseam_viewmodel.Icon
import uniffi.beatseam_viewmodel.LibraryModel

@Composable
fun LibraryPane(library: LibraryModel, header: HeaderModel, ui: UiActions) {
    val palette = LocalPalette.current
    Column(Modifier.fillMaxSize()) {
        Row(Modifier.fillMaxWidth().padding(start = 16.dp, end = 4.dp, top = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(library.title, Modifier.weight(1f), style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.Bold)
            HeaderActions(header, ui)
        }
        LazyColumn(
            Modifier.fillMaxSize(),
            contentPadding = PaddingValues(16.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            library.error?.let { item { Text(it, color = palette.error) } }
            library.continueError?.let { item { Text(it, color = palette.error) } }
            if (library.isLoadingRoots) item {
                Text(library.loadingMessage, color = palette.faded(0.7f))
                LinearProgressIndicator(Modifier.fillMaxWidth())
            }
            items(library.continueElsewhere) { card ->
                LibraryRow(
                    if (card.isPlayingNow) Icon.PLAY else Icon.PROGRESS_CLOCK,
                    card.title, "${card.heading} · ${card.meta}", true,
                ) { ui.dispatch(card.action) }
            }
            for (root in library.roots) {
                item(key = "root-${root.rootId}") {
                    Row(Modifier.fillMaxWidth().padding(top = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                        Text(root.displayName, Modifier.weight(1f), style = MaterialTheme.typography.titleMedium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        ControlIcon(root.rescan, ui.dispatch, Icon.REFRESH, 20.dp)
                        root.createPlaylist?.let { ControlIcon(it, ui.dispatch, Icon.PLAYLIST_PLUS, 20.dp) }
                        root.removeRoot?.let { ControlIcon(it, ui.dispatch, Icon.DELETE, 20.dp, palette.error) }
                    }
                    if (root.scanning) LinearProgressIndicator(Modifier.fillMaxWidth())
                }
                items(root.automatic) { row ->
                    LibraryRow(if (row.loading) Icon.PROGRESS_CLOCK else row.icon, row.label, null, row.highlighted) { ui.dispatch(row.action) }
                }
                items(root.playlists) { row ->
                    LibraryRow(Icon.PLAYLIST_MUSIC, row.name, row.trackCountLabel, row.isNowPlaying) { ui.dispatch(row.action) }
                }
                root.noPlaylistsMessage?.let { item { Text(it, color = palette.faded(0.55f)) } }
            }
            if (library.lyricsScopes.isNotEmpty()) {
                item { Text("Lyrics folders", Modifier.padding(top = 12.dp), style = MaterialTheme.typography.titleMedium) }
                items(library.lyricsScopes) { scope ->
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        MdiIcon(Icon.SUBTITLES, null, 18.dp, palette.faded(0.7f))
                        Text(scope.label, Modifier.weight(1f).padding(start = 10.dp), maxLines = 1, overflow = TextOverflow.Ellipsis)
                        ControlIcon(scope.remove, ui.dispatch, Icon.CLOSE, 16.dp)
                    }
                }
            }
            if (library.roots.isEmpty() && !library.isLoadingRoots) item {
                Text("No folders yet. Add one to start listening.", Modifier.padding(vertical = 24.dp), color = palette.faded(0.6f))
            }
            library.addFolder?.let { add ->
                item {
                    ControlButton(add, ui.dispatch, true, if (library.addFolderBusy) library.addFolderBusyLabel else add.label)
                }
            }
        }
    }
}

@Composable
private fun LibraryRow(icon: Icon, title: String, subtitle: String?, highlighted: Boolean, onClick: () -> Unit) {
    val palette = LocalPalette.current
    val background: Color = if (highlighted) palette.accent.copy(alpha = 0.18f) else palette.surface
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(10.dp)).background(background)
            .clickable(role = Role.Button, onClick = onClick).padding(12.dp),
        Arrangement.spacedBy(12.dp),
        Alignment.CenterVertically,
    ) {
        MdiIcon(icon, null, 20.dp, palette.faded(0.8f))
        Column {
            Text(title, maxLines = 1, overflow = TextOverflow.Ellipsis)
            subtitle?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = palette.faded(0.6f)) }
        }
    }
}
