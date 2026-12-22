package tf.went.beatseam.compose.ui

import androidx.compose.material3.Slider
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue

/** A slider that follows [value] except while it is being dragged, and reports once on release. */
@Composable
fun SeekBar(value: Float, range: ClosedFloatingPointRange<Float>, enabled: Boolean, onChange: (Float) -> Unit) {
    var dragged by remember { mutableStateOf<Float?>(null) }
    Slider(
        value = (dragged ?: value).coerceIn(range.start, range.endInclusive),
        onValueChange = { dragged = it },
        onValueChangeFinished = {
            dragged?.let(onChange)
            dragged = null
        },
        valueRange = range,
        enabled = enabled,
    )
}
