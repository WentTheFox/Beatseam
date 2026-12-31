package tf.went.beatseam.compose.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.VerticalDivider
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import tf.went.beatseam.compose.AppStore
import uniffi.beatseam_viewmodel.Action
import uniffi.beatseam_viewmodel.AppViewModel
import uniffi.beatseam_viewmodel.ScreenModel
import uniffi.beatseam_viewmodel.ViewportTier

@Composable
fun AppShell(store: AppStore) {
    var playlistRequest by remember { mutableStateOf<PlaylistRequest?>(null) }
    val ui = remember(store) { UiActions(store) { playlistRequest = it } }
    val model = store.model
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val width = maxWidth.value
        LaunchedEffect(width) { store.core.setViewportWidth(width) }
        if (model == null) {
            LinearProgressIndicator(Modifier.align(Alignment.Center))
            return@BoxWithConstraints
        }
        BeatseamTheme(paletteFrom(model.colors)) {
            Surface(Modifier.fillMaxSize()) {
                Box(Modifier.safeDrawingPadding()) {
                    Screens(model, store, ui)
                }
            }
            playlistRequest?.let { request ->
                PlaylistDialog(request, { name ->
                    when (request) {
                        PlaylistRequest.Create -> store.core.createUserPlaylist(name)
                        is PlaylistRequest.Rename -> store.core.renamePlaylist(name)
                        is PlaylistRequest.Delete -> store.core.dispatch(Action.DeletePlaylist)
                    }
                }) { playlistRequest = null }
            }
        }
    }
}

@Composable
private fun Screens(model: AppViewModel, store: AppStore, ui: UiActions) {
    when (model.screen) {
        ScreenModel.RESTORING -> model.restoring?.let { RestoringScreen(it) }
        ScreenModel.ONBOARDING -> model.onboarding?.let { OnboardingScreen(it, ui) }
        ScreenModel.LIBRARY, ScreenModel.PLAYLIST -> MainScreen(model, store, ui)
    }
}

@Composable
private fun MainScreen(model: AppViewModel, store: AppStore, ui: UiActions) {
    val layout = model.layout
    val narrow = layout.tier == ViewportTier.NARROW
    val overlayPlayer = narrow && layout.showNowPlayingPane
    BackHandler(
        model.lyricsSync != null || model.settings != null || model.serverScreen != null || overlayPlayer ||
            model.screen == ScreenModel.PLAYLIST,
    ) { ui.dispatch(Action.Back) }

    Column(Modifier.fillMaxSize()) {
        Row(Modifier.weight(1f)) {
            val showLibrary = if (narrow) !layout.showPlaylistPane else layout.showLibraryPane
            if (showLibrary) {
                Box(Modifier.weight(1f)) { model.library?.let { LibraryPane(it, model.header, ui) } }
            }
            if (layout.showPlaylistPane || layout.tier == ViewportTier.WIDE) {
                if (showLibrary) VerticalDivider()
                Box(Modifier.weight(1f)) {
                    val playlist = model.playlist
                    if (playlist != null) PlaylistPane(playlist, store.rows, model.library, model.header, ui)
                    else layout.playlistPlaceholder?.let { Text(it, Modifier.padding(24.dp)) }
                }
            }
            if (!narrow && layout.showNowPlayingPane) {
                VerticalDivider()
                Box(Modifier.weight(1f)) { model.nowPlaying?.let { NowPlayingPane(it, model.header, ui) } }
            }
        }
        MiniPlayer(model.miniPlayer, ui)
    }

    if (overlayPlayer) model.nowPlaying?.let { Layer { NowPlayingPane(it, model.header, ui) } }
    model.settings?.let { settings ->
        Layer { SettingsScreen(settings, ui) }
        model.serverScreen?.let { Layer { ServerScreen(it, ui) } }
    }
    model.lyricsSync?.let { Layer { LyricsSyncScreen(it, ui) } }
    model.lyricsPicker?.let { Layer { LyricsPickerScreen(it, ui) } }
    if (model.notificationsOpen) NotificationsSheet(model.notifications, ui)
}

/** An opaque full-screen layer that keeps touches from reaching what is under it. */
@Composable
private fun Layer(content: @Composable () -> Unit) {
    Box(
        Modifier.fillMaxSize().background(LocalPalette.current.bg)
            .clickable(remember { MutableInteractionSource() }, indication = null) {},
    ) { content() }
}
