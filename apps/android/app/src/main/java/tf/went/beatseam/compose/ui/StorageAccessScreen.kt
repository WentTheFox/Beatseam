package tf.went.beatseam.compose.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp

@Composable
fun StorageAccessScreen(onRequest: () -> Unit) {
    MaterialTheme(darkColorScheme()) {
        Surface(Modifier.fillMaxSize()) {
            Column(Modifier.padding(32.dp), Arrangement.spacedBy(16.dp, Alignment.CenterVertically), Alignment.CenterHorizontally) {
                Text("Allow file access", style = MaterialTheme.typography.headlineSmall)
                Text(
                    "Beatseam reads your music and lyrics straight from your folders, so it needs access to all files.",
                    textAlign = TextAlign.Center,
                )
                Button(onRequest) { Text("Open settings") }
            }
        }
    }
}
