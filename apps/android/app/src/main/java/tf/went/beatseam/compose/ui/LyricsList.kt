package tf.went.beatseam.compose.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import uniffi.beatseam_viewmodel.LyricsModel

@Composable
fun LyricsList(lyrics: LyricsModel, ui: UiActions, modifier: Modifier = Modifier) {
    val palette = LocalPalette.current
    val state = rememberLazyListState()
    LaunchedEffect(lyrics.trackFileId, lyrics.currentLineIndex) {
        val current = lyrics.currentLineIndex?.toInt() ?: return@LaunchedEffect
        state.animateScrollToItem((current - 1).coerceAtLeast(0))
    }
    LazyColumn(modifier.fillMaxWidth().padding(horizontal = 24.dp), state) {
        lyrics.error?.let { item { Text(it, color = palette.error) } }
        if (lyrics.loading) {
            item {
                Text("Loading lyrics...", color = palette.faded(0.65f))
                LinearProgressIndicator(Modifier.fillMaxWidth())
            }
        } else if (!lyrics.available) {
            lyrics.placeholder?.let { item { Text(it, color = palette.faded(0.6f)) } }
            lyrics.linkControl?.let { item { ControlButton(it, ui.dispatch) } }
        } else {
            items(lyrics.lines) { line ->
                val seek = line.seekAction
                Column(
                    Modifier.fillMaxWidth().clip(RoundedCornerShape(6.dp))
                        .background(if (line.isCurrent) palette.accent.copy(alpha = 0.16f) else Color.Transparent)
                        .clickable(enabled = seek != null) { seek?.let(ui.dispatch) }
                        .padding(horizontal = 10.dp, vertical = 6.dp),
                ) {
                    Text(
                        line.text.ifEmpty { "♪" },
                        style = MaterialTheme.typography.titleMedium,
                        fontWeight = if (line.isCurrent) FontWeight.SemiBold else FontWeight.Normal,
                        color = palette.faded(line.opacity),
                    )
                    line.translation?.let {
                        Text(it, style = MaterialTheme.typography.bodySmall, color = palette.faded(line.translationOpacity ?: (line.opacity * 0.75f)))
                    }
                }
            }
        }
    }
}
