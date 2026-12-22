package tf.went.beatseam.compose.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.FilledIconButton
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import uniffi.beatseam_viewmodel.Action
import uniffi.beatseam_viewmodel.Icon
import uniffi.beatseam_viewmodel.PlayerControlsModel

@Composable
fun TransportControls(controls: PlayerControlsModel, ui: UiActions) {
    val palette = LocalPalette.current
    var volumeOpen by remember { mutableStateOf(false) }
    Column {
        Row(Modifier.fillMaxWidth(), Arrangement.SpaceEvenly, Alignment.CenterVertically) {
            IconButton({ ui.dispatch(controls.toggleShuffle) }, enabled = !controls.disabled) {
                MdiIcon(controls.shuffleIcon, controls.shuffleLabel, 22.dp, if (controls.shuffleEnabled) palette.accent else palette.faded(0.55f))
            }
            ControlIcon(controls.previous, ui.dispatch, Icon.SKIP_PREVIOUS, 30.dp)
            FilledIconButton({ ui.dispatch(controls.playPause.action) }, Modifier.size(64.dp), controls.playPause.enabled) {
                MdiIcon(
                    if (controls.playPause.label == "Pause") Icon.PAUSE else Icon.PLAY,
                    controls.playPause.label, 30.dp, MaterialTheme.colorScheme.onPrimary,
                )
            }
            ControlIcon(controls.next, ui.dispatch, Icon.SKIP_NEXT, 30.dp)
            IconButton({ ui.dispatch(controls.cycleLoop) }, enabled = !controls.disabled) {
                MdiIcon(controls.loopIcon, controls.loopLabel, 22.dp, if (controls.loopActive) palette.accent else palette.faded(0.55f))
            }
            if (controls.showVolumeButton) {
                IconButton({ volumeOpen = !volumeOpen }) { MdiIcon(controls.volumeIcon, "Volume", 22.dp) }
            }
        }
        if (controls.showVolumeButton && volumeOpen) {
            Column(Modifier.padding(horizontal = 24.dp)) {
                SeekBar(controls.volume.toFloat(), controls.volumeMin.toFloat()..controls.volumeMax.toFloat(), true) {
                    ui.dispatch(Action.SetVolume(it.toDouble()))
                }
            }
        }
    }
}
