package tf.went.beatseam.compose.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import uniffi.beatseam_viewmodel.Icon
import uniffi.beatseam_viewmodel.ServerScreenModel

@Composable
fun ServerScreen(server: ServerScreenModel, ui: UiActions) {
    val palette = LocalPalette.current
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 16.dp, vertical = 8.dp), Arrangement.spacedBy(8.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            ControlIcon(server.back, ui.dispatch, Icon.BACK)
            Text(server.title, style = MaterialTheme.typography.headlineSmall)
        }
        server.active?.let { account ->
            Text("${account.signedInLabel} ${account.userName}")
            Text(account.urlLabel, color = palette.faded(0.6f))
            Text(account.syncStatus)
            account.error?.let { Text(it, color = palette.error) }
            ControlButton(account.syncNow, ui.dispatch, true)
            account.manageAccount?.let { ControlButton(it, ui.dispatch) }
            ControlButton(account.signOut, ui.dispatch)
        }
        server.signIn?.let { SignInForm(it, ui) }
    }
}
