package dev.shrimply.app

import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.size
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException
import kotlin.math.roundToInt

@Composable
internal fun ScopesPane(timeline: TimelineSession, parade: Boolean, onMode: (Boolean) -> Unit,
    onError: (String) -> Unit, modifier: Modifier) {
    var point by remember { mutableStateOf<Offset?>(null) }
    val openMenu: (Offset) -> Unit = { point = it }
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
        .contextClick(PointerEventPass.Initial, open = openMenu)
        .pointerInput(Unit) { detectTapGestures(onLongPress = openMenu) }) {
        NativeVideoSurface(timeline, Int.MAX_VALUE, Modifier.matchParentSize())
        point?.let { anchor ->
            Box(Modifier.offset { IntOffset(anchor.x.roundToInt(), anchor.y.roundToInt()) }.size(1.dp)) {
                DropdownMenu(expanded = true, onDismissRequest = { point = null }) {
                    listOf(false to tr("Waveform"), true to tr("RGB Parade")).forEach { (selected, title) ->
                        DropdownMenuItem(text = { Text(title) }, onClick = {
                            onMode(selected)
                            point = null
                        }, trailingIcon = if (selected == parade) {
                            { Icon(iconVector("object-select-symbolic"), null, Modifier.size(16.dp)) }
                        } else null)
                    }
                }
            }
        }
    }
}
