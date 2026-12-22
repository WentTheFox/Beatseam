package tf.went.beatseam.compose.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import uniffi.beatseam_viewmodel.Action
import uniffi.beatseam_viewmodel.HeaderModel
import uniffi.beatseam_viewmodel.Icon
import uniffi.beatseam_viewmodel.NowPlayingModel

@Composable
fun NowPlayingPane(now: NowPlayingModel, header: HeaderModel, ui: UiActions) {
    val palette = LocalPalette.current
    Column(Modifier.fillMaxSize(), horizontalAlignment = Alignment.CenterHorizontally) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 4.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            now.back?.let { ControlIcon(it, ui.dispatch, Icon.BACK) }
            Text(now.headerTitle, Modifier.weight(1f).padding(start = 8.dp), style = MaterialTheme.typography.titleMedium, fontWeight = FontWeight.SemiBold)
            HeaderActions(header, ui)
        }
        CrossfadeArt(ui, now.art)
        Text(
            now.title, Modifier.padding(start = 24.dp, end = 24.dp, top = 8.dp),
            style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis,
        )
        if (now.isLoading) Text("Loading...", style = MaterialTheme.typography.bodySmall, color = palette.faded(0.65f))
        now.upNextTitle?.let {
            Text("Up next: $it", style = MaterialTheme.typography.bodySmall, color = palette.faded(0.6f), maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        Column(Modifier.padding(horizontal = 24.dp)) {
            SeekBar(now.positionSeconds.toFloat(), 0f..now.durationSeconds.toFloat().coerceAtLeast(1f), now.seekEnabled) {
                ui.dispatch(Action.SeekTo(it.toDouble()))
            }
            Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
                Text(now.positionLabel, style = MaterialTheme.typography.bodySmall, color = palette.faded(0.65f))
                Text(now.durationLabel, style = MaterialTheme.typography.bodySmall, color = palette.faded(0.65f))
            }
        }
        TransportControls(now.controls, ui)
        TextButton({ ui.dispatch(Action.ToggleLyricsEnabled) }) {
            Text(if (now.lyricsEnabled) "Hide lyrics" else "Show lyrics")
        }
        val lyrics = now.lyrics
        if (now.lyricsEnabled && lyrics != null) LyricsList(lyrics, ui, Modifier.weight(1f)) else Spacer(Modifier.weight(1f))
    }
}
