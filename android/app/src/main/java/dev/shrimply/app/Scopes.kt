package dev.shrimply.app

import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.DpOffset
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException

@Composable
internal fun ScopesPane(timeline: TimelineSession, parade: Boolean, onMode: (Boolean) -> Unit,
    onError: (String) -> Unit, modifier: Modifier) {
    var menu by remember { mutableStateOf<Pair<Offset, Boolean>?>(null) }
    val inputSource = LocalMenuInputSource.current
    LaunchedEffect(timeline, parade) {
        try {
            timeline.request("preview_scope_mode", "parade" to parade)
        } catch (error: CancellationException) {
            throw error
        } catch (error: Exception) {
            onError(error.message.orEmpty())
        }
    }
    val label = tr("RGB color scope")
    Box(modifier.semantics { contentDescription = label }
        .contextClick(PointerEventPass.Initial) { menu = it to false }
        .pointerInput(inputSource) {
            detectTapGestures(onLongPress = { menu = it to NativeLayout.menuUsesBottomSheet(inputSource.value) })
        }) {
        NativeVideoSurface(timeline, Int.MAX_VALUE, Modifier.matchParentSize())
        menu?.let { (point, bottomSheet) ->
            val offset = with(LocalDensity.current) { DpOffset(point.x.toDp(), point.y.toDp()) }
            AdaptiveMenu(expanded = true, bottomSheet = bottomSheet, dismiss = { menu = null }, offset = offset, atPoint = true) {
                listOf(false to tr("Waveform"), true to tr("RGB Parade")).forEach { (selected, title) ->
                    DropdownMenuItem(text = { Text(title) }, onClick = {
                        onMode(selected)
                        menu = null
                    }, trailingIcon = if (selected == parade) {
                        { Icon(iconVector("object-select-symbolic"), null, Modifier.size(16.dp)) }
                    } else null)
                }
            }
        }
    }
}
