package tf.went.beatseam.compose.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import uniffi.beatseam_viewmodel.Action
import uniffi.beatseam_viewmodel.Icon
import uniffi.beatseam_viewmodel.SettingsModel
import uniffi.beatseam_viewmodel.SettingsToggle

/** Discord presence is left out: this app has no bridge to the Discord app yet. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun SettingsScreen(settings: SettingsModel, ui: UiActions) {
    val palette = LocalPalette.current
    var confirmReset by remember { mutableStateOf(false) }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 16.dp, vertical = 8.dp), Arrangement.spacedBy(8.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            ControlIcon(settings.back, ui.dispatch, Icon.BACK)
            Text(settings.title, style = MaterialTheme.typography.headlineSmall)
        }
        settings.serverRow?.let { row ->
            Row(Modifier.fillMaxWidth().clickable(role = Role.Button) { ui.dispatch(row.action) }.padding(vertical = 8.dp)) {
                Text(row.label, Modifier.weight(1f))
                row.value?.let { Text(it, color = palette.faded(0.6f)) }
            }
        }
        settings.serverHint?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = palette.faded(0.6f)) }

        Section(settings.themeTitle)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            for (choice in settings.themeChoices) {
                FilterChip(choice.selected, { ui.dispatch(choice.action) }, { Text(choice.label) })
            }
        }
        Section(settings.accentTitle)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            for (swatch in settings.accentSwatches) {
                Box(
                    Modifier.size(40.dp).clip(CircleShape).background(hexColor(swatch.hex))
                        .border(if (swatch.selected) 3.dp else 0.dp, palette.text.copy(alpha = if (swatch.selected) 1f else 0f), CircleShape)
                        .semantics {
                            contentDescription = swatch.id
                            selected = swatch.selected
                        }
                        .clickable(role = Role.RadioButton) { ui.dispatch(swatch.action) },
                )
            }
        }
        Section(settings.playbackTitle)
        Toggle(settings.volumeNormalization, ui)
        Text("${settings.crossfadeLabel}: ${settings.crossfadeValueLabel}")
        SeekBar(settings.crossfadeSeconds.toFloat(), settings.crossfadeMin.toFloat()..settings.crossfadeMax.toFloat(), true) {
            ui.dispatch(Action.SetCrossfadeSeconds(Math.round(it).toDouble()))
        }
        Section(settings.volumeTitle)
        Text("${settings.volumeLabel}: ${settings.volumeValueLabel}")
        SeekBar(settings.volume.toFloat(), settings.volumeMin.toFloat()..settings.volumeMax.toFloat(), true) {
            ui.dispatch(Action.SetVolume(it.toDouble()))
        }
        Toggle(settings.showVolumeButton, ui)
        Section(settings.lyricsTitle)
        Toggle(settings.lyricsEnabled, ui)
        Section(settings.aboutTitle)
        for (link in settings.aboutLinks) {
            Row(Modifier.fillMaxWidth().clickable(role = Role.Button) { ui.dispatch(Action.OpenUrl(link.url)) }.padding(vertical = 8.dp)) {
                Text(link.label, Modifier.weight(1f))
                Text(link.value, color = palette.accent)
            }
        }
        TextButton({ confirmReset = true }) { Text(settings.resetButton.label, color = palette.error) }
    }
    if (confirmReset) {
        val confirm = settings.resetConfirm
        AlertDialog(
            onDismissRequest = { confirmReset = false },
            title = { Text(confirm.title) },
            text = { Text(confirm.message) },
            confirmButton = {
                TextButton({
                    confirmReset = false
                    ui.dispatch(confirm.confirm.action)
                }) { Text(confirm.confirm.label) }
            },
            dismissButton = { TextButton({ confirmReset = false }) { Text(confirm.cancel.label) } },
        )
    }
}

@Composable
private fun Section(title: String) {
    Text(title, Modifier.padding(top = 12.dp), style = MaterialTheme.typography.titleMedium, color = LocalPalette.current.accent)
}

@Composable
private fun Toggle(toggle: SettingsToggle, ui: UiActions) {
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
        Text(toggle.label, Modifier.weight(1f))
        Switch(toggle.value, { ui.dispatch(toggle.action) }, Modifier.semantics { contentDescription = toggle.label })
    }
}
