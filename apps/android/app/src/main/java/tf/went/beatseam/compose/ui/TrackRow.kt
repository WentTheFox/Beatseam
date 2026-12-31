package tf.went.beatseam.compose.ui

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import uniffi.beatseam_viewmodel.Icon
import uniffi.beatseam_viewmodel.TrackRowModel

@OptIn(ExperimentalFoundationApi::class)
@Composable
fun TrackRow(row: TrackRowModel, index: Int, ui: UiActions) {
    val palette = LocalPalette.current
    val background = when {
        row.isSelected -> palette.accent.copy(alpha = 0.22f)
        row.isCurrent -> palette.accent.copy(alpha = 0.14f)
        index % 2 == 1 -> palette.surface
        else -> palette.bg
    }
    Row(
        Modifier.fillMaxWidth().background(background)
            .semantics { selected = row.isCurrent || row.isSelected }
            .combinedClickable(
                onClick = { ui.dispatch(row.primaryAction) },
                onLongClick = row.longPressAction?.let { action -> { ui.dispatch(action) } },
                onLongClickLabel = row.longPressAction?.let { "Reorder" },
            )
            .padding(start = 12.dp, top = 8.dp, bottom = 8.dp, end = 8.dp),
        Arrangement.spacedBy(8.dp),
        Alignment.CenterVertically,
    ) {
        CoverArt(ui.store, row.artUri, 40.dp)
        Column(Modifier.weight(1f)) {
            Text(
                row.title,
                fontWeight = if (row.isCurrent) FontWeight.SemiBold else FontWeight.Normal,
                color = if (row.isMissing) palette.faded(0.5f) else palette.text,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            row.subtitle?.let {
                Text(it, style = MaterialTheme.typography.bodySmall, color = palette.faded(0.6f), maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        if (row.isLoading) MdiIcon(Icon.PROGRESS_CLOCK, "Loading", 16.dp, palette.accent)
        else if (row.isPlaying) MdiIcon(Icon.PLAY, "Playing", 16.dp, palette.accent)
        else if (row.isCurrent) MdiIcon(Icon.MUSIC_NOTE, "Current track", 16.dp, palette.accent)
        if (row.hasLyrics) MdiIcon(Icon.SUBTITLES, "Has lyrics", 15.dp, palette.faded(0.55f))
        if (row.offlineAvailable) MdiIcon(Icon.DOWNLOAD, "Downloaded", 15.dp, palette.faded(0.55f))
        if (row.isMissing) MdiIcon(Icon.ALERT, "Missing file", 16.dp, palette.error)
        if (row.isSelected) MdiIcon(Icon.CHECK, "Selected", 16.dp, palette.accent)
        row.durationLabel?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = palette.faded(0.6f)) }
        row.insertBefore?.let { ControlIcon(it, ui.dispatch, Icon.CHEVRON_UP, 18.dp) }
        row.addToPlaylist?.let { ControlIcon(it, ui.dispatch, Icon.PLAYLIST_PLUS, 18.dp) }
        row.insertAfter?.let { ControlIcon(it, ui.dispatch, Icon.CHEVRON_DOWN, 18.dp) }
    }
}
