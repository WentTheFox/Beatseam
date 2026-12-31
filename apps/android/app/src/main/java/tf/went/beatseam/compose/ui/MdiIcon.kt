package tf.went.beatseam.compose.ui

import androidx.compose.foundation.layout.size
import androidx.compose.material3.Icon as MaterialIcon
import androidx.compose.material3.LocalContentColor
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import tf.went.beatseam.core.iconPath
import uniffi.beatseam_viewmodel.Icon

private val vectors = mutableMapOf<Icon, ImageVector>()

private fun vector(icon: Icon) = vectors.getOrPut(icon) {
    ImageVector.Builder(icon.name, 24.dp, 24.dp, 24f, 24f)
        .addPath(PathParser().parsePathString(iconPath(icon)).toNodes(), fill = SolidColor(Color.Black))
        .build()
}

@Composable
fun MdiIcon(icon: Icon, label: String?, size: Dp = 24.dp, tint: Color = LocalContentColor.current, modifier: Modifier = Modifier) {
    MaterialIcon(vector(icon), label, modifier.size(size), tint)
}
