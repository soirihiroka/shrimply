package dev.shrimply.app

import androidx.compose.animation.core.LinearOutSlowInEasing
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.*
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.DpOffset
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CancellationException

@Composable
internal fun PreviewWithScopes(
    open: Boolean,
    divider: Dp,
    dividerColor: Color,
    modifier: Modifier,
    scopes: @Composable () -> Unit,
    preview: @Composable () -> Unit,
) {
    var sideWidth by rememberSaveable { mutableFloatStateOf(0f) }
    var bottomHeight by rememberSaveable { mutableFloatStateOf(0f) }
    val duration = remember { NativeLayout.panelAnimationDuration() }
    val progress by animateFloatAsState(if (open) 1f else 0f,
        animationSpec = tween(duration, easing = LinearOutSlowInEasing), label = "Scopes")
    BoxWithConstraints(modifier.clipToBounds()) {
        val stacked = NativeLayout.scopesStacked(maxWidth.value)
        val total = if (stacked) maxHeight.value else maxWidth.value
        val extent = NativeLayout.scopesExtent(total, stacked, if (stacked) bottomHeight else sideWidth)
        val size = (extent * progress).dp
        Layout(modifier = Modifier.fillMaxSize(), content = {
            Box { preview() }
            if (size > 0.dp) {
                Box(Modifier.background(dividerColor))
                Box { scopes() }
            }
        }) { children, constraints ->
            val width = constraints.maxWidth
            val height = constraints.maxHeight
            val scope = size.roundToPx()
            val separator = if (children.size > 1) divider.roundToPx() else 0
            val previewWidth = if (stacked) width else (width - scope - separator).coerceAtLeast(0)
            val previewHeight = if (stacked) (height - scope - separator).coerceAtLeast(0) else height
            val video = children[0].measure(Constraints.fixed(previewWidth, previewHeight))
            val line = children.getOrNull(1)?.measure(
                Constraints.fixed(if (stacked) width else separator, if (stacked) separator else height))
            val plot = children.getOrNull(2)?.measure(
                Constraints.fixed(if (stacked) width else scope, if (stacked) scope else height))
            layout(width, height) {
                video.place(0, 0)
                line?.place(if (stacked) 0 else previewWidth, if (stacked) previewHeight else 0)
                plot?.place(if (stacked) 0 else width - scope, if (stacked) height - scope else 0)
            }
        }
        if (open && progress == 1f && extent > 0f) {
            val density = LocalDensity.current.density
            val interaction = remember { MutableInteractionSource() }
            val center = PaneHandleTargetSize / 2 - size - divider / 2
            Box(Modifier.align(if (stacked) Alignment.BottomCenter else Alignment.CenterEnd)
                .offset(x = if (stacked) 0.dp else center, y = if (stacked) center else 0.dp)
                .size(PaneHandleTargetSize)
                .draggable(
                    state = rememberDraggableState { delta ->
                        val next = NativeLayout.scopesExtent(total, stacked, (extent - delta / density).coerceAtLeast(1f))
                        if (stacked) bottomHeight = next else sideWidth = next
                    },
                    orientation = if (stacked) Orientation.Vertical else Orientation.Horizontal,
                    interactionSource = interaction,
                ), contentAlignment = Alignment.Center) {
                VerticalDragHandle(Modifier.rotate(if (stacked) 90f else 0f), interactionSource = interaction)
            }
        }
    }
}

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
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
