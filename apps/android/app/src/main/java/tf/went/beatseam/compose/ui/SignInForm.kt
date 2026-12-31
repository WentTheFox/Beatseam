package tf.went.beatseam.compose.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import uniffi.beatseam_viewmodel.Action
import uniffi.beatseam_viewmodel.ServerSignInModel

/** The server address field and the device-code flow. */
@Composable
fun SignInForm(signIn: ServerSignInModel, ui: UiActions) {
    val palette = LocalPalette.current
    var address by rememberSaveable { mutableStateOf(signIn.address.orEmpty()) }
    Column(Modifier.fillMaxWidth(), Arrangement.spacedBy(8.dp), Alignment.CenterHorizontally) {
        Text(signIn.hint, color = palette.faded(0.7f))
        signIn.statusError?.let { Text(it, color = palette.error) }
        if (signIn.address != null) {
            OutlinedTextField(
                address,
                {
                    address = it
                    ui.store.core.setServerAddress(it)
                },
                Modifier.fillMaxWidth(),
                enabled = signIn.addressEditable,
                placeholder = { signIn.addressPlaceholder?.let { Text(it) } },
                singleLine = true,
            )
        }
        signIn.awaiting?.let { code ->
            Text(code.userCode, style = MaterialTheme.typography.displaySmall)
            Text(code.verificationUri)
            Text(code.hint, color = palette.faded(0.7f))
            ControlButton(code.openPage, ui.dispatch, true)
            Text(code.waitingLabel, color = palette.faded(0.7f))
            LinearProgressIndicator(Modifier.fillMaxWidth())
        }
        signIn.startingLabel?.let { Text(it) }
        signIn.deniedError?.let { Text(it, color = palette.error) }
        signIn.expiredError?.let { Text(it, color = palette.error) }
        signIn.errorMessage?.let { Text(it, color = palette.error) }
        if (signIn.awaiting == null) {
            // The address typed here is newer than the one baked into the control.
            ControlButton(
                signIn.signIn,
                { ui.dispatch(if (it is Action.SignIn) Action.SignIn(address) else it) },
                true,
            )
        }
        signIn.cancel?.let { ControlButton(it, ui.dispatch) }
    }
}
