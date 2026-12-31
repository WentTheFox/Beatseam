package tf.went.beatseam.compose.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.unit.Dp
import tf.went.beatseam.compose.AppStore
import uniffi.beatseam_viewmodel.Icon

@Composable
fun CoverArt(store: AppStore, key: String?, size: Dp, round: Boolean = false, alpha: Float = 1f) {
    val palette = LocalPalette.current
    val image = remember(key) { key?.let(store::cover) }
    val shape = if (round) CircleShape else RoundedCornerShape(size / 8)
    val modifier = Modifier.size(size).graphicsLayer { this.alpha = alpha }.clip(shape)
    if (image != null) {
        Image(image, null, modifier, contentScale = ContentScale.Crop)
    } else {
        Box(modifier.background(palette.surface), Alignment.Center) {
            MdiIcon(Icon.MUSIC_NOTE, null, size / 2, palette.faded(0.4f))
        }
    }
}
