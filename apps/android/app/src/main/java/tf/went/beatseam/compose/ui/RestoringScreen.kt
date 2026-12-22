package tf.went.beatseam.compose.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import uniffi.beatseam_viewmodel.Icon
import uniffi.beatseam_viewmodel.RestoringModel
import uniffi.beatseam_viewmodel.StepVisualState

@Composable
fun RestoringScreen(restoring: RestoringModel) {
    val palette = LocalPalette.current
    Column(Modifier.fillMaxSize(), Arrangement.spacedBy(10.dp, Alignment.CenterVertically), Alignment.CenterHorizontally) {
        Text(restoring.appTitle, style = MaterialTheme.typography.headlineMedium)
        for (step in restoring.steps) {
            Row(Modifier, Arrangement.spacedBy(8.dp), Alignment.CenterVertically) {
                when (step.state) {
                    StepVisualState.DONE -> MdiIcon(Icon.CHECK, "Done", 16.dp, palette.accent)
                    StepVisualState.CURRENT -> MdiIcon(Icon.PROGRESS_CLOCK, "In progress", 16.dp, palette.text)
                    StepVisualState.PENDING -> MdiIcon(Icon.MINUS, "Waiting", 16.dp, palette.faded(0.4f))
                }
                Text(step.label, color = if (step.state == StepVisualState.PENDING) palette.faded(0.4f) else palette.text)
            }
        }
    }
}
