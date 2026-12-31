package tf.went.beatseam.compose.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import uniffi.beatseam_viewmodel.OnboardingModel

@Composable
fun OnboardingScreen(onboarding: OnboardingModel, ui: UiActions) {
    val palette = LocalPalette.current
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(24.dp),
        Arrangement.spacedBy(12.dp),
        Alignment.CenterHorizontally,
    ) {
        Text(onboarding.title, style = MaterialTheme.typography.headlineMedium)
        Text(onboarding.lead, textAlign = TextAlign.Center)
        Text(onboarding.cardTitle, style = MaterialTheme.typography.titleMedium)
        onboarding.setupRequired?.let {
            Text(it.hint)
            ControlButton(it.createAccount, ui.dispatch, true)
        }
        onboarding.signIn?.let { SignInForm(it, ui) }
        onboarding.createAccountLink?.let { ControlButton(it, ui.dispatch) }
        ControlButton(onboarding.useLocalFolders, ui.dispatch)
        Text(onboarding.footnote, style = MaterialTheme.typography.bodySmall, color = palette.faded(0.6f), textAlign = TextAlign.Center)
    }
}
