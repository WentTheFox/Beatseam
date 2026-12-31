package tf.went.beatseam.compose.ui

import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Button
import androidx.compose.material3.IconButton
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import uniffi.beatseam_viewmodel.Action
import uniffi.beatseam_viewmodel.Control
import uniffi.beatseam_viewmodel.Icon

/** A view model control drawn as a labelled button. */
@Composable
fun ControlButton(control: Control, dispatch: (Action) -> Unit, primary: Boolean = false, label: String = control.label, modifier: Modifier = Modifier) {
    val content: @Composable () -> Unit = {
        control.icon?.let {
            MdiIcon(it, null, 18.dp)
            Spacer(Modifier.width(6.dp))
        }
        Text(label)
    }
    if (primary) {
        Button({ dispatch(control.action) }, modifier, control.enabled) { content() }
    } else {
        OutlinedButton({ dispatch(control.action) }, modifier, control.enabled) { content() }
    }
}

/** A view model control drawn as an icon-only button; its label is what TalkBack reads. */
@Composable
fun ControlIcon(control: Control, dispatch: (Action) -> Unit, icon: Icon? = control.icon, size: Dp = 22.dp, tint: Color = Color.Unspecified) {
    IconButton({ dispatch(control.action) }, enabled = control.enabled) {
        val color = if (tint == Color.Unspecified) LocalPalette.current.text else tint
        MdiIcon(icon ?: Icon.CLOSE, control.label, size, color.copy(alpha = if (control.enabled) color.alpha else 0.35f))
    }
}
