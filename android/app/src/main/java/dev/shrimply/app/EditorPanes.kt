package dev.shrimply.app

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.slideInHorizontally
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutHorizontally
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.IconButtonDefaults
import androidx.compose.material3.IconToggleButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.json.JSONObject
import kotlin.math.roundToInt

internal val PaneHandleTargetSize = 48.dp

internal class EditorToolRail(model: JSONObject) {
    val slots = model.getJSONArray("slots")
    private val regularSlotSize = model.getInt("slot_size").dp
    private val compactSlotSize = model.getInt("compact_slot_size").dp
    val padding = model.getInt("padding").dp
    val spacing = model.getInt("spacing").dp
    val buttonSize = compactSlotSize - model.getInt("content_padding").dp * 2
    val shape = RoundedCornerShape(model.getInt("radius").dp)
    val iconSize = model.getInt("icon_size").dp
    val spinnerSize = model.getInt("spinner_size").dp
    val fpsFontSize = model.getInt("fps_font_size").sp

    fun slotSize(compact: Boolean) = if (compact) compactSlotSize else regularSlotSize
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun EditorToolButton(
    rail: EditorToolRail, slotSize: Dp, checked: Boolean, onCheckedChange: (Boolean) -> Unit,
    modifier: Modifier = Modifier, enabled: Boolean = true, content: @Composable () -> Unit,
) {
    IconToggleButton(checked = checked, onCheckedChange = onCheckedChange, enabled = enabled,
        modifier = modifier.padding((slotSize - rail.buttonSize) / 2).size(rail.buttonSize), shape = rail.shape,
        colors = IconButtonDefaults.iconToggleButtonColors(
            checkedContainerColor = MaterialTheme.colorScheme.secondaryContainer,
            checkedContentColor = MaterialTheme.colorScheme.onSecondaryContainer,
        ), content = content)
}

@Composable
internal fun EditorToolDivider(rail: EditorToolRail) {
    HorizontalDivider(Modifier.width(rail.buttonSize))
}

/** Rust supplies pane geometry. Each pane animates only its own visibility. */
@Composable
internal fun EditorPanes(
    inspectorWidth: Float,
    timelineFraction: Float,
    inspectorVisible: Boolean,
    timelineVisible: Boolean,
    preview: @Composable () -> Unit,
    inspector: @Composable () -> Unit,
    timeline: @Composable () -> Unit,
) {
    Layout(modifier = Modifier.clipToBounds(), content = {
        Box { preview() }
        Box {
            AnimatedVisibility(visible = inspectorVisible, modifier = Modifier.fillMaxSize(),
                enter = slideInHorizontally { -it }, exit = slideOutHorizontally { -it }) { inspector() }
        }
        Box {
            AnimatedVisibility(visible = timelineVisible, modifier = Modifier.fillMaxSize(),
                enter = slideInVertically { it }, exit = slideOutVertically { it }) { timeline() }
        }
    }) { measurables, constraints ->
        val bounds = NativeLayout.editorPaneBounds(constraints.maxWidth / density, constraints.maxHeight / density,
            inspectorWidth, timelineFraction, inspectorVisible, timelineVisible).map { (it * density).roundToInt() }
        val panes = measurables.mapIndexed { index, measurable ->
            measurable.measure(Constraints.fixed(bounds[index * 4 + 2], bounds[index * 4 + 3]))
        }
        layout(constraints.maxWidth, constraints.maxHeight) {
            panes.forEachIndexed { index, pane -> pane.place(bounds[index * 4], bounds[index * 4 + 1]) }
        }
    }
}
