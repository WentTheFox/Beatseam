package tf.went.beatseam.compose.ui

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.luminance
import uniffi.beatseam_viewmodel.Colors

/** The view model's colour tokens, as Compose colours. */
data class Palette(val bg: Color, val text: Color, val subtle: Color, val accent: Color) {
    val surface = text.copy(alpha = 0.05f)
    val border = text.copy(alpha = 0.14f)
    val error = Color(0xFFDC2626)
    fun faded(alpha: Float) = text.copy(alpha = alpha)
}

val LocalPalette = staticCompositionLocalOf { Palette(Color.Black, Color.White, Color.Gray, Color(0xFF6366F1)) }

fun hexColor(hex: String) = Color(android.graphics.Color.parseColor(hex))

fun paletteFrom(colors: Colors) =
    Palette(hexColor(colors.background), hexColor(colors.text), hexColor(colors.subtleText), hexColor(colors.accent))

@Composable
fun BeatseamTheme(palette: Palette, content: @Composable () -> Unit) {
    val dark = palette.bg.luminance() < 0.5f
    val base = if (dark) darkColorScheme() else lightColorScheme()
    val onAccent = if (palette.accent.luminance() > 0.45f) Color.Black else Color.White
    val scheme = base.copy(
        primary = palette.accent,
        onPrimary = onAccent,
        background = palette.bg,
        onBackground = palette.text,
        surface = palette.bg,
        onSurface = palette.text,
        onSurfaceVariant = palette.subtle,
        surfaceContainer = palette.bg,
        surfaceContainerHigh = palette.bg,
        surfaceContainerHighest = palette.surface,
        outline = palette.border,
        error = palette.error,
    )
    CompositionLocalProvider(LocalPalette provides palette) {
        MaterialTheme(colorScheme = scheme, content = content)
    }
}
