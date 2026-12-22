package tf.went.beatseam.compose.ui

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.sin
import kotlin.math.sqrt
import uniffi.beatseam_viewmodel.CrossfadeArtModel

/** The record, its label art and the tonearm, with the same geometry as the other renderers. */
@Composable
fun CrossfadeArt(ui: UiActions, art: CrossfadeArtModel) {
    val palette = LocalPalette.current
    // Snapshots arrive a few times a second; between them the disc keeps turning at the speed they report.
    var spin by remember { mutableFloatStateOf(art.discAngleDeg) }
    LaunchedEffect(art.discAngleDeg, art.currentTurnsPerSecond) {
        spin = art.discAngleDeg
        if (art.currentTurnsPerSecond <= 0.0) return@LaunchedEffect
        val start = withFrameNanos { it }
        while (true) {
            withFrameNanos {
                spin = art.discAngleDeg + ((it - start) / 1e9 * art.currentTurnsPerSecond * 360.0).toFloat()
            }
        }
    }
    val armAngle by animateFloatAsState(art.tonearmRotationDeg, tween(220), label = "tonearm")
    val size = art.size.dp
    val label = size * art.labelDiameterFraction
    Box(
        Modifier.size(size).semantics { contentDescription = if (art.crossfading) "Record crossfading" else "Record" },
        Alignment.Center,
    ) {
        Canvas(Modifier.size(size)) {
            val radius = this.size.minDimension / 2
            for (i in 0 until 24) {
                drawArc(
                    if (i % 2 == 0) Color(0xFF111111) else Color(0xFF1C1C1C),
                    spin + i * 15f, 15.5f, useCenter = true,
                    topLeft = Offset.Zero, size = Size(radius * 2, radius * 2),
                )
            }
            for (diameter in art.grooveRingDiameters) {
                drawCircle(palette.faded(0.1f), radius * diameter, style = Stroke(1.dp.toPx()))
            }
            drawCircle(palette.accent, radius * art.labelDiameterFraction)
            drawCircle(Color.Black, radius * art.holeDiameterFraction)
        }
        art.currentArtUri?.let { CoverArt(ui.store, it, label, round = true) }
        art.nextArtUri?.takeIf { art.nextGain > 0.01f }?.let {
            CoverArt(ui.store, it, label, round = true, alpha = art.nextGain.coerceIn(0f, 1f))
        }
        Canvas(Modifier.size(size)) {
            val inset = 8.dp.toPx()
            val lift = if (art.tonearmLifted) this.size.width * art.tonearmLift else 0f
            val pivot = Offset(this.size.width - inset, inset - lift)
            val length = this.size.width * (sqrt(2.0) / 2).toFloat()
            val phi = (PI + Math.toRadians(armAngle.toDouble())).toFloat()
            val tip = Offset(pivot.x + length * cos(phi), pivot.y + length * sin(phi))
            drawLine(Color(0xFF374151), pivot, tip, 3.dp.toPx(), StrokeCap.Round)
            drawCircle(Color(0xFF1F2937), 3.5.dp.toPx(), pivot)
            drawCircle(Color(0xFF111827), 2.5.dp.toPx(), tip)
        }
    }
}
