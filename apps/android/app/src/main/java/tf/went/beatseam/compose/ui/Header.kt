package tf.went.beatseam.compose.ui

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.material3.Badge
import androidx.compose.material3.BadgedBox
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.unit.dp
import uniffi.beatseam_viewmodel.Action
import uniffi.beatseam_viewmodel.HeaderModel
import uniffi.beatseam_viewmodel.Icon

/** Lyrics menu, notification bell and settings, shown at the top of each screen. */
@Composable
fun HeaderActions(header: HeaderModel, ui: UiActions) {
    var open by remember { mutableStateOf(false) }
    Row(verticalAlignment = Alignment.CenterVertically) {
        header.lyricsMenu?.let { menu ->
            Box {
                IconButton({ open = true }) { MdiIcon(menu.icon, menu.label, 22.dp) }
                DropdownMenu(open, { open = false }) {
                    for (item in menu.items) {
                        DropdownMenuItem({ Text(item.label) }, {
                            open = false
                            ui.dispatch(item.action)
                        }, enabled = item.enabled)
                    }
                }
            }
        }
        IconButton(ui.toggleNotifications) {
            BadgedBox({ header.bell.badgeText?.let { Badge(containerColor = hexColor(header.bell.badgeColor)) { Text(it) } } }) {
                MdiIcon(header.bell.icon, header.bell.label, 22.dp)
            }
        }
        ControlIcon(header.settings, ui.dispatch, Icon.SETTINGS)
    }
}
