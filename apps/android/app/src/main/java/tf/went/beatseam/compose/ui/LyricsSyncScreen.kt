package tf.went.beatseam.compose.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import kotlin.math.abs
import kotlinx.coroutines.delay
import uniffi.beatseam_viewmodel.Action
import uniffi.beatseam_viewmodel.EdgeZoneModel
import uniffi.beatseam_viewmodel.LyricsSyncModel

/** Tap to mark a line, swipe down to go back, up to insert a break, sideways to skip. */
@Composable
fun LyricsSyncScreen(sync: LyricsSyncModel, ui: UiActions) {
    val palette = LocalPalette.current
    var tooltip by remember { mutableStateOf<String?>(null) }
    val dispatch by rememberUpdatedState(ui.dispatch)
    Column(Modifier.fillMaxSize().padding(8.dp), horizontalAlignment = Alignment.CenterHorizontally) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            TextButton({ ui.dispatch(Action.SyncCancel) }) { Text("Cancel") }
            Text(sync.progressLabel, Modifier.weight(1f), textAlign = TextAlign.Center)
            Button({ ui.dispatch(Action.SyncSave) }, enabled = !sync.saving) { Text("Save") }
        }
        Row(Modifier.weight(1f).fillMaxWidth()) {
            EdgeZone(sync.edgeBackward, ui)
            Column(
                Modifier.weight(1f).fillMaxHeight()
                    .pointerInput(Unit) { detectTapGestures { dispatch(Action.SyncMark) } }
                    .pointerInput(Unit) {
                        var total = Offset.Zero
                        detectDragGestures(
                            onDragStart = { total = Offset.Zero },
                            onDragEnd = {
                                val threshold = 48.dp.toPx()
                                if (maxOf(abs(total.x), abs(total.y)) < threshold) return@detectDragGestures
                                dispatch(
                                    if (abs(total.x) > abs(total.y)) Action.SyncSkip
                                    else if (total.y > 0) Action.SyncBack
                                    else Action.SyncBreak,
                                )
                            },
                        ) { _, amount -> total += amount }
                    }
                    // TalkBack can't perform the swipes, so each one is also offered as an action.
                    .semantics {
                        customActions = listOf(
                            CustomAccessibilityAction("Mark line") { dispatch(Action.SyncMark); true },
                            CustomAccessibilityAction(sync.back.label) { dispatch(sync.back.action); true },
                            CustomAccessibilityAction(sync.insertBreak.label) { dispatch(sync.insertBreak.action); true },
                            CustomAccessibilityAction(sync.skipLine.label) { dispatch(sync.skipLine.action); true },
                        )
                    },
                Arrangement.spacedBy(16.dp, Alignment.CenterVertically),
                Alignment.CenterHorizontally,
            ) {
                if (sync.finished) {
                    Text(sync.allLinesSyncedLabel, style = MaterialTheme.typography.titleLarge)
                } else {
                    sync.previousText?.let { Text(it, color = palette.faded(0.45f), textAlign = TextAlign.Center) }
                    Text(sync.currentText, style = MaterialTheme.typography.headlineSmall, color = palette.accent, textAlign = TextAlign.Center)
                    sync.nextText?.let { Text(it, color = palette.faded(0.7f), textAlign = TextAlign.Center) }
                    for (line in sync.upcoming) Text(line, color = palette.faded(0.35f), textAlign = TextAlign.Center)
                }
            }
            EdgeZone(sync.edgeForward, ui)
        }
        tooltip?.let { Text(it, textAlign = TextAlign.Center, color = palette.accent) }
        Row(Modifier.fillMaxWidth(), Arrangement.SpaceEvenly) {
            for (item in sync.legend) {
                Column(
                    Modifier.clickable { tooltip = if (tooltip == item.description) null else item.description }.padding(8.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    MdiIcon(item.icon, item.description, 22.dp, if (tooltip == item.description) palette.accent else palette.text)
                    Text(item.label, style = MaterialTheme.typography.bodySmall)
                }
            }
        }
        Row(Modifier.fillMaxWidth(), Arrangement.SpaceBetween) {
            Text(sync.positionLabel, style = MaterialTheme.typography.bodySmall)
            Text(sync.durationLabel, style = MaterialTheme.typography.bodySmall)
        }
    }
}

/** Taps in quick succession add up to one seek, sent when the taps stop. */
@Composable
private fun EdgeZone(zone: EdgeZoneModel, ui: UiActions) {
    var taps by remember { mutableIntStateOf(0) }
    LaunchedEffect(taps) {
        if (taps == 0) return@LaunchedEffect
        delay(700)
        ui.dispatch(Action.SyncSeekBy(zone.direction * taps * 5.0))
        taps = 0
    }
    Box(
        Modifier.width(56.dp).fillMaxHeight().clickable(enabled = !zone.disabled, onClickLabel = zone.accessibilityLabel) { taps++ },
        Alignment.Center,
    ) {
        Column(horizontalAlignment = Alignment.CenterHorizontally) {
            MdiIcon(zone.icon, zone.accessibilityLabel, 24.dp, LocalPalette.current.faded(0.5f))
            if (taps > 0) Text("${if (zone.direction < 0) "-" else "+"}${taps * 5}s")
        }
    }
}
