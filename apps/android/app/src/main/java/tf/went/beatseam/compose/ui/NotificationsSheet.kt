package tf.went.beatseam.compose.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import uniffi.beatseam_viewmodel.Icon
import uniffi.beatseam_viewmodel.NotificationsModel

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun NotificationsSheet(notifications: NotificationsModel, ui: UiActions) {
    val palette = LocalPalette.current
    ModalBottomSheet(onDismissRequest = ui.toggleNotifications) {
        LazyColumn(Modifier.padding(horizontal = 16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            item {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(notifications.panelTitle, Modifier.weight(1f), style = MaterialTheme.typography.titleLarge)
                    ControlButton(notifications.clearAll, ui.dispatch)
                }
            }
            if (notifications.rows.isEmpty()) item { Text(notifications.emptyMessage, Modifier.padding(vertical = 24.dp)) }
            items(notifications.rows, { it.id }) { row ->
                Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
                    MdiIcon(row.icon, null, 20.dp, if (row.isError) palette.error else palette.text)
                    Column(Modifier.weight(1f)) {
                        Text(row.title)
                        row.detail?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = palette.faded(0.7f)) }
                        Text(listOfNotNull(row.statusText, row.metaLabel).joinToString(" · "), style = MaterialTheme.typography.bodySmall, color = palette.faded(0.5f))
                        if (row.showProgressBar) {
                            val fraction = row.progressFraction
                            if (fraction == null) LinearProgressIndicator(Modifier.fillMaxWidth())
                            else LinearProgressIndicator({ fraction }, Modifier.fillMaxWidth())
                        }
                        row.action?.let { ControlButton(it, ui.dispatch) }
                    }
                    ControlIcon(row.dismiss, ui.dispatch, Icon.CLOSE, 16.dp)
                }
            }
        }
    }
}
