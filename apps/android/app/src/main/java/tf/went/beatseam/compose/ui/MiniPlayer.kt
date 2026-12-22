package tf.went.beatseam.compose.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import uniffi.beatseam_viewmodel.Icon
import uniffi.beatseam_viewmodel.MiniPlayerModel

@Composable
fun MiniPlayer(mini: MiniPlayerModel, ui: UiActions) {
    val palette = LocalPalette.current
    Column(Modifier.fillMaxWidth()) {
        if (mini.isLoading) {
            LinearProgressIndicator(Modifier.fillMaxWidth().height(2.dp), trackColor = palette.faded(0.25f), gapSize = 0.dp)
        } else LinearProgressIndicator(
            progress = { mini.progress.coerceIn(0f, 1f) },
            Modifier.fillMaxWidth().height(2.dp),
            trackColor = palette.faded(0.25f),
            gapSize = 0.dp,
            drawStopIndicator = {},
        )
        Row(Modifier.padding(horizontal = 12.dp, vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
            Row(
                Modifier.weight(1f).clickable(onClickLabel = "Open now playing", role = Role.Button) { ui.dispatch(mini.openNowPlaying) },
                Arrangement.spacedBy(10.dp),
                Alignment.CenterVertically,
            ) {
                CoverArt(ui.store, mini.artUri, 40.dp)
                Column {
                    Text(mini.title, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    mini.artist?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = palette.subtle, maxLines = 1, overflow = TextOverflow.Ellipsis) }
                }
            }
            ControlIcon(mini.previous, ui.dispatch, Icon.SKIP_PREVIOUS)
            ControlIcon(mini.playPause, ui.dispatch, if (mini.isPlaying) Icon.PAUSE else Icon.PLAY, 28.dp)
            ControlIcon(mini.next, ui.dispatch, Icon.SKIP_NEXT)
        }
    }
}
