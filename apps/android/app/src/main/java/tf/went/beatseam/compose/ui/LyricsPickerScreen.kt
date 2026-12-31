package tf.went.beatseam.compose.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import uniffi.beatseam_viewmodel.Icon
import uniffi.beatseam_viewmodel.LyricsPickerModel

/** Choosing the current track's lyrics file from the ones the server has. */
@Composable
fun LyricsPickerScreen(picker: LyricsPickerModel, ui: UiActions) {
    val palette = LocalPalette.current
    // Outside the model: what is typed only narrows what this screen shows.
    var query by remember { mutableStateOf("") }
    BackHandler { ui.dispatch(picker.close.action) }
    val needle = query.trim().lowercase()
    val shown = picker.candidates.filter { it.name.lowercase().contains(needle) }
    val note = picker.busyMessage
        ?: if (shown.isEmpty()) (if (picker.candidates.isEmpty()) picker.emptyMessage else picker.noMatchMessage) else null
    Column(Modifier.fillMaxSize().padding(16.dp), Arrangement.spacedBy(12.dp)) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Text(picker.title, Modifier.weight(1f), style = MaterialTheme.typography.titleLarge, fontWeight = FontWeight.Bold)
            ControlIcon(picker.close, ui.dispatch, Icon.CLOSE)
        }
        OutlinedTextField(
            query, { query = it }, Modifier.fillMaxWidth(),
            placeholder = { Text(picker.searchPlaceholder) }, singleLine = true,
        )
        picker.remove?.let { ControlButton(it, ui.dispatch) }
        note?.let { Text(it, color = palette.faded(0.6f)) }
        LazyColumn(Modifier.fillMaxSize(), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            items(shown) { candidate ->
                Row(
                    Modifier.fillMaxWidth().clip(RoundedCornerShape(10.dp))
                        .background(if (candidate.current) palette.accent.copy(alpha = 0.18f) else palette.surface)
                        .clickable(role = Role.Button) { ui.dispatch(candidate.select) }.padding(12.dp),
                    Arrangement.spacedBy(12.dp),
                    Alignment.CenterVertically,
                ) {
                    MdiIcon(Icon.SUBTITLES, null, 18.dp, palette.faded(0.7f))
                    Text(candidate.name, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
        }
    }
}
