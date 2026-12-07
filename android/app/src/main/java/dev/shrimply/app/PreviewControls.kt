package dev.shrimply.app

import android.graphics.Rect
import android.view.ActionMode
import android.view.Menu
import android.view.MenuItem
import android.view.MotionEvent
import android.view.InputDevice
import android.view.KeyEvent
import android.view.View
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.focusable
import androidx.compose.foundation.background
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.graphics.Color
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.composed
import androidx.compose.ui.input.pointer.pointerInteropFilter
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInWindow
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.DpOffset
import org.json.JSONObject
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.launch
import kotlin.math.roundToInt

internal val ColorScheme.previewBackground: Color get() = surfaceContainerLowest

private class PreviewRail(model: JSONObject, compact: Boolean) {
    val slots = model.getJSONArray("slots")
    val size = model.getInt(if (compact) "compact_slot_size" else "slot_size").dp
    val padding = model.getInt("padding").dp
    val spacing = model.getInt("spacing").dp
    val contentPadding = model.getInt("content_padding").dp
    val shape = RoundedCornerShape(model.getInt("radius").dp)
    val iconSize = model.getInt("icon_size").dp
    val spinnerSize = model.getInt("spinner_size").dp
    val fpsFontSize = model.getInt("fps_font_size").sp
}

@Composable
private fun PreviewRailContent(rail: PreviewRail, content: @Composable () -> Unit) {
    Box(Modifier.fillMaxSize().padding(rail.contentPadding), contentAlignment = Alignment.Center) { content() }
}

@Composable
private fun PreviewRailReadout(rail: PreviewRail, modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    Surface(modifier.size(rail.size), shape = rail.shape, color = MaterialTheme.colorScheme.surfaceContainer) {
        PreviewRailContent(rail, content)
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun PreviewRailToggle(
    rail: PreviewRail, checked: Boolean, onCheckedChange: (Boolean) -> Unit, modifier: Modifier = Modifier,
    enabled: Boolean = true, content: @Composable () -> Unit,
) {
    IconToggleButton(checked = checked, onCheckedChange = onCheckedChange, enabled = enabled,
        modifier = modifier.size(rail.size), shape = rail.shape,
        colors = IconButtonDefaults.iconToggleButtonColors(
            containerColor = MaterialTheme.colorScheme.surfaceContainer,
            checkedContainerColor = MaterialTheme.colorScheme.secondaryContainer,
            disabledContainerColor = MaterialTheme.colorScheme.surfaceContainer,
        )) { PreviewRailContent(rail, content) }
}

/** Native widgets bind Rust's preview presentation and opaque commands. */
@Composable
internal fun PreviewControls(timeline: TimelineSession, modifier: Modifier = Modifier, compact: Boolean = false, pendingOperation: String? = null) {
    val snapshot by timeline.snapshot
    val controls = snapshot.optJSONObject("preview_controls") ?: return
    if (!controls.getBoolean("visible")) return
    val rail = PreviewRail(controls.getJSONObject("rail"), compact)
    val scope = rememberCoroutineScope()
    var failure by remember { mutableStateOf<String?>(null) }
    fun send(command: JSONObject) {
        scope.launch {
            try { timeline.request(command) } catch (error: Exception) { failure = error.message }
        }
    }
    Surface(modifier.width(rail.size), color = MaterialTheme.colorScheme.previewBackground) {
        Column(Modifier.verticalScroll(rememberScrollState()).padding(vertical = rail.padding),
            verticalArrangement = Arrangement.spacedBy(rail.spacing), horizontalAlignment = Alignment.CenterHorizontally) {
            for (index in 0 until rail.slots.length()) {
                val slot = rail.slots.getString(index)
                key(slot) {
                    when (slot) {
                        "status" -> PreviewRailReadout(rail) {
                            val loading = controls.getBoolean("loading") || pendingOperation != null
                            ActivityIndicator(
                                controls.getString("status_icon"),
                                pendingOperation?.ifEmpty { controls.getString("loading_status") } ?: controls.getString("status"),
                                busy = loading, iconSize = rail.iconSize, spinnerSize = rail.spinnerSize,
                            )
                        }
                        "frame_rate" -> {
                            val label = tr("Performance")
                            PreviewRailToggle(rail, checked = controls.getBoolean("performance_active"),
                                modifier = Modifier.semantics { contentDescription = label },
                                onCheckedChange = { send(JSONObject().put("op", "toggle_performance_inspector")) }) {
                                Text(controls.getString("frame_rate"), fontFamily = FontFamily.Monospace,
                                    fontSize = rail.fpsFontSize, maxLines = 1, softWrap = false)
                            }
                        }
                        "speed" -> PreviewRailReadout(rail, Modifier.semantics { contentDescription = controls.getString("speed_label") }) {
                            Text(controls.getString("speed"), fontSize = 11.sp)
                        }
                        "divider" -> HorizontalDivider()
                        "guides" -> {
                            val guide = controls.getJSONObject("guide")
                            PreviewRailToggle(rail, checked = guide.getBoolean("active"), enabled = guide.getBoolean("enabled"),
                                onCheckedChange = { send(guide.getJSONObject("command")) }) {
                                Icon(iconVector(guide.getString("icon")), guide.getString("label"), Modifier.size(rail.iconSize))
                            }
                        }
                        "text_selection" -> controls.optJSONObject("text_selection")?.let { text ->
                            PreviewRailToggle(rail, checked = text.getBoolean("active"),
                                onCheckedChange = { send(text.getJSONObject("command")) }) {
                                val recognizing = text.getBoolean("recognizing")
                                ActivityIndicator(
                                    text.getString("icon"),
                                    text.getString(if (recognizing) "recognizing_label" else "label"),
                                    busy = recognizing, iconSize = rail.iconSize, spinnerSize = rail.spinnerSize,
                                )
                            }
                        }
                        else -> error("Unknown preview rail slot: $slot")
                    }
                }
            }
            controls.optJSONObject("paint")?.let { paint ->
                PreviewPaintControls(paint, rail, controls.getString("close_label"), ::send)
            }
        }
    }
    failure?.let { message ->
        AlertDialog(onDismissRequest = { failure = null }, text = { Text(message) }, confirmButton = {
            TextButton(onClick = { failure = null }) { Text(controls.getString("close_label")) }
        })
    }
}

/** Paint controls carry Rust labels, values and commands; native code only renders them. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun PreviewPaintControls(paint: JSONObject, rail: PreviewRail, closeLabel: String, send: (JSONObject) -> Unit) {
    val buttons = paint.getJSONArray("buttons")
    for (index in 0 until buttons.length()) {
        val control = buttons.getJSONObject(index)
        if (control.getBoolean("separator")) HorizontalDivider()
        val anchor: @Composable (open: () -> Unit) -> Unit = { open ->
            PreviewRailToggle(rail, checked = control.getBoolean("active"),
                onCheckedChange = { if (control.isNull("editor")) send(control.getJSONObject("command")) else open() }) {
                when {
                    !control.isNull("color") -> {
                        val rgba = control.getJSONArray("color")
                        Box(Modifier.size(18.dp).background(Color(rgba.getDouble(0).toFloat(), rgba.getDouble(1).toFloat(),
                            rgba.getDouble(2).toFloat(), rgba.getDouble(3).toFloat()), CircleShape)
                            .semantics { contentDescription = control.getString("label") })
                    }
                    !control.isNull("icon") -> Icon(iconVector(control.getString("icon")), control.getString("label"), Modifier.size(rail.iconSize))
                    else -> Text(control.getString("text"), fontSize = 11.sp,
                        modifier = Modifier.semantics { contentDescription = control.getString("label") })
                }
            }
        }
        if (control.isNull("editor")) anchor {} else AdaptiveMenuAnchor(anchor = anchor) { dismiss ->
            val field = control.getJSONObject("editor")
            var value by remember { mutableFloatStateOf(field.getDouble("value").toFloat()) }
            Column(Modifier.widthIn(min = 240.dp).padding(horizontal = 24.dp, vertical = 16.dp)) {
                Text(field.getString("label"), style = MaterialTheme.typography.titleMedium)
                Slider(value = value, onValueChange = { value = it },
                    valueRange = field.getDouble("minimum").toFloat()..field.getDouble("maximum").toFloat(),
                    steps = ((field.getDouble("maximum") - field.getDouble("minimum")) / field.getDouble("step")).toInt() - 1,
                    onValueChangeFinished = { send(JSONObject(control.getJSONObject("command").toString()).put("value", value)) })
                TextButton(onClick = dismiss, modifier = Modifier.align(Alignment.End)) { Text(closeLabel) }
            }
        }
    }
}

/** Native widgets display Rust's menu contract without interpreting its actions. */
@Composable
internal fun BoxScope.PreviewContextMenu(timeline: TimelineSession) {
    val snapshot by timeline.snapshot
    val menu = snapshot.optJSONObject("preview_context")
    val scope = rememberCoroutineScope()
    val context = LocalContext.current
    var failure by remember { mutableStateOf<String?>(null) }
    val send: (JSONObject) -> Unit = { command -> scope.launch {
        try {
            copyPreviewText(context, timeline.request(command))
        } catch (error: Exception) { failure = error.message }
    } }
    val touchSelection = menu?.optJSONObject("touch_selection")
    if (menu != null && touchSelection != null) {
        if (!touchSelection.getBoolean("touch_active")) {
            TouchTextActions(menu, touchSelection, send)
        }
    } else if (menu != null) AdaptiveMenu(expanded = true, bottomSheet = menu.getBoolean("bottom_sheet"),
        dismiss = { send(menu.getJSONObject("dismiss")) }, atPoint = true,
        offset = DpOffset(menu.getDouble("x").dp, menu.getDouble("y").dp)) {
        val items = menu.getJSONArray("items")
        for (index in 0 until items.length()) {
            val item = items.getJSONObject(index)
            DropdownMenuItem(text = { Text(item.getString("label")) }, enabled = item.getBoolean("enabled"),
                trailingIcon = if (item.isNull("checked")) null else { { Checkbox(checked = item.getBoolean("checked"), onCheckedChange = null) } },
                onClick = { send(item.getJSONObject("command")) })
        }
    }
    failure?.let { message -> AlertDialog(onDismissRequest = { failure = null }, text = { Text(message) },
        confirmButton = { TextButton(onClick = { failure = null }) { Text(snapshot.getJSONObject("preview_controls").getString("close_label")) } }) }
}

@Composable
private fun BoxScope.TouchTextActions(menu: JSONObject, selection: JSONObject, send: (JSONObject) -> Unit) {
    val view = LocalView.current
    val density = LocalDensity.current.density
    val currentSend by rememberUpdatedState(send)
    val bounds = selection.getJSONArray("bounds")
    var origin by remember { mutableStateOf<androidx.compose.ui.geometry.Offset?>(null) }
    Box(Modifier.matchParentSize().onGloballyPositioned { coordinates ->
        val viewPosition = IntArray(2)
        view.getLocationInWindow(viewPosition)
        origin = coordinates.positionInWindow() - androidx.compose.ui.geometry.Offset(
            viewPosition[0].toFloat(), viewPosition[1].toFloat(),
        )
    })
    val position = origin ?: return
    val rect = Rect(
        (position.x + bounds.getDouble(0) * density).roundToInt(),
        (position.y + bounds.getDouble(1) * density).roundToInt(),
        (position.x + bounds.getDouble(2) * density).roundToInt(),
        (position.y + bounds.getDouble(3) * density).roundToInt(),
    )
    val currentRect by rememberUpdatedState(rect)
    val serial = menu.getLong("serial")
    var actionMode by remember(view, serial) { mutableStateOf<ActionMode?>(null) }
    DisposableEffect(view, serial) {
        val items = menu.getJSONArray("items")
        var disposing = false
        var actionSent = false
        val mode = view.startActionMode(object : ActionMode.Callback2() {
            override fun onCreateActionMode(mode: ActionMode, actions: Menu): Boolean {
                for (index in 0 until items.length()) {
                    val item = items.getJSONObject(index)
                    actions.add(Menu.NONE, index, index, item.getString("label")).apply {
                        isEnabled = item.getBoolean("enabled")
                        setShowAsAction(MenuItem.SHOW_AS_ACTION_IF_ROOM)
                    }
                }
                return true
            }

            override fun onPrepareActionMode(mode: ActionMode, actions: Menu): Boolean = false

            override fun onActionItemClicked(mode: ActionMode, item: MenuItem): Boolean {
                if (!actionSent) {
                    actionSent = true
                    currentSend(items.getJSONObject(item.itemId).getJSONObject("command"))
                }
                return true
            }

            override fun onGetContentRect(mode: ActionMode, view: View, outRect: Rect) {
                outRect.set(currentRect)
            }

            override fun onDestroyActionMode(mode: ActionMode) {
                if (!disposing && !actionSent) currentSend(menu.getJSONObject("dismiss"))
            }
        }, ActionMode.TYPE_FLOATING)
        actionMode = mode
        onDispose {
            disposing = true
            mode?.finish()
        }
    }
    LaunchedEffect(actionMode, rect) { actionMode?.invalidateContentRect() }
}

private fun copyPreviewText(context: android.content.Context, result: JSONObject) {
    if (result.isNull("clipboard_text")) return
    val clipboard = context.getSystemService(android.content.ClipboardManager::class.java)
    clipboard.setPrimaryClip(android.content.ClipData.newPlainText("", result.getString("clipboard_text")))
}

/** Raw contacts and buttons enter Rust's shared touch/guide handlers. */
@OptIn(ExperimentalComposeUiApi::class)
internal fun Modifier.previewInput(timeline: TimelineSession): Modifier = composed {
    val density = LocalDensity.current.density
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val viewConfiguration = android.view.ViewConfiguration.get(context)
    val focus = remember { FocusRequester() }
    var size by remember { mutableStateOf(IntSize.Zero) }
    var pressedButtons by remember { mutableIntStateOf(0) }
    var wasFocused by remember { mutableStateOf(false) }
    var lastClickTime by remember { mutableStateOf(0L) }
    var lastClickPosition by remember { mutableStateOf(androidx.compose.ui.geometry.Offset.Zero) }
    var clickCount by remember { mutableIntStateOf(0) }
    DisposableEffect(timeline.identity) {
        onDispose { timeline.input(floatArrayOf(14f, 0f, 0f, 0f, 0f, 0f)) }
    }
    focusRequester(focus).onPreviewKeyEvent { key ->
        val event = key.nativeKeyEvent
        if (event.isSystem || event.keyCode == KeyEvent.KEYCODE_TAB) return@onPreviewKeyEvent false
        if (event.action != KeyEvent.ACTION_DOWN && event.action != KeyEvent.ACTION_UP) return@onPreviewKeyEvent false
        if (event.action == KeyEvent.ACTION_DOWN && event.keyCode == KeyEvent.KEYCODE_C && event.isCtrlPressed &&
            !event.isShiftPressed && !event.isAltPressed && !event.isMetaPressed &&
            timeline.snapshot.value.optJSONObject("preview_controls")?.optJSONObject("text_selection")?.optBoolean("has_selection") == true) {
            scope.launch { copyPreviewText(context, timeline.request("preview_copy_text")) }
            return@onPreviewKeyEvent true
        }
        val flags = (if (event.isShiftPressed) 4 else 0) or (if (event.isCtrlPressed) 8 else 0) or
            (if (event.isAltPressed) 16 else 0) or (if (event.isMetaPressed) 32 else 0)
        timeline.input(floatArrayOf(42f, event.keyCode.toFloat(),
            event.getUnicodeChar(event.metaState and KeyEvent.META_CTRL_MASK.inv()).toFloat(), flags.toFloat(),
            if (event.action == KeyEvent.ACTION_UP) 1f else 0f, event.repeatCount.toFloat()))
        true
    }.onFocusChanged { state ->
        if (wasFocused && !state.isFocused) {
            pressedButtons = 0
            timeline.input(floatArrayOf(14f, 0f, 0f, 0f, 0f, 0f))
        }
        wasFocused = state.isFocused
    }.focusable().onSizeChanged { size = it }.pointerInteropFilter { event ->
        val action = event.actionMasked
        if (action == MotionEvent.ACTION_DOWN) focus.requestFocus()
        val tool = event.getToolType(0)
        val pen = tool == MotionEvent.TOOL_TYPE_STYLUS || tool == MotionEvent.TOOL_TYPE_ERASER
        val touchpad = event.isFromSource(InputDevice.SOURCE_TOUCHPAD)
        val pointer = event.isFromSource(InputDevice.SOURCE_MOUSE) || touchpad || pen
        if (pointer) {
            if (action == MotionEvent.ACTION_DOWN) pressedButtons = event.buttonState
            val buttons = if (action == MotionEvent.ACTION_UP) pressedButtons else event.buttonState
            if (!pen && action == MotionEvent.ACTION_DOWN) {
                val position = androidx.compose.ui.geometry.Offset(event.x, event.y)
                clickCount = if (event.eventTime - lastClickTime <= android.view.ViewConfiguration.getDoubleTapTimeout() &&
                    (position - lastClickPosition).getDistance() <= viewConfiguration.scaledDoubleTapSlop
                ) (clickCount + 1).coerceAtMost(3) else 1
                lastClickTime = event.eventTime
                lastClickPosition = position
            }
            val flags = (if (pen) 1 else 0) or (if (buttons and MotionEvent.BUTTON_TERTIARY != 0) 2 else 0) or
                (if (event.metaState and KeyEvent.META_SHIFT_MASK != 0) 4 else 0) or (if (event.metaState and KeyEvent.META_CTRL_MASK != 0) 8 else 0) or
                (if (event.metaState and KeyEvent.META_ALT_MASK != 0) 16 else 0) or (if (event.metaState and KeyEvent.META_META_MASK != 0) 32 else 0) or
                (if (touchpad) 64 else 0) or (if (tool == MotionEvent.TOOL_TYPE_ERASER) 128 else 0) or
                (if (!pen && action == MotionEvent.ACTION_DOWN) clickCount shl 8 else 0)
            val kind = when (action) {
                MotionEvent.ACTION_DOWN -> if (event.buttonState and (MotionEvent.BUTTON_SECONDARY or MotionEvent.BUTTON_STYLUS_PRIMARY) != 0) 19f else 11f
                MotionEvent.ACTION_MOVE -> 12f
                MotionEvent.ACTION_UP -> 13f
                MotionEvent.ACTION_CANCEL -> 14f
                MotionEvent.ACTION_SCROLL -> 31f
                MotionEvent.ACTION_HOVER_MOVE, MotionEvent.ACTION_HOVER_ENTER -> 32f
                MotionEvent.ACTION_HOVER_EXIT -> 33f
                else -> return@pointerInteropFilter false
            }
            if (pen && kind != 19f && kind != 31f) {
                // Split full native history into the JNI queue's bounded packets.
                val historyCount = if (action == MotionEvent.ACTION_MOVE) event.historySize else 0
                var start = 0
                while (start <= historyCount) {
                    val count = minOf(MAX_PREVIEW_PEN_SAMPLES, historyCount + 1 - start)
                    val batch = FloatArray(count * PREVIEW_PEN_STRIDE)
                    for (index in 0 until count) {
                        val at = start + index
                        val historical = at < historyCount
                        val offset = index * PREVIEW_PEN_STRIDE
                        val time = if (historical) event.getHistoricalEventTime(at) else event.eventTime
                        batch[offset] = if (historical) 37f else when (kind) { 32f -> 40f; 33f -> 41f; else -> kind + 25f }
                        batch[offset + 1] = (if (historical) event.getHistoricalX(at) else event.x) / density
                        batch[offset + 2] = (if (historical) event.getHistoricalY(at) else event.y) / density
                        batch[offset + 3] = if (historical) event.getHistoricalPressure(at) else event.pressure
                        batch[offset + 4] = if (historical) event.getHistoricalAxisValue(MotionEvent.AXIS_TILT, at) else event.getAxisValue(MotionEvent.AXIS_TILT)
                        batch[offset + 5] = if (historical) event.getHistoricalOrientation(at) else event.orientation
                        batch[offset + 6] = size.width / density
                        batch[offset + 7] = size.height / density
                        batch[offset + 8] = flags.toFloat()
                        batch[offset + 9] = (time and 0xffffL).toFloat()
                        batch[offset + 10] = ((time ushr 16) and 0xffffL).toFloat()
                    }
                    timeline.input(batch)
                    start += count
                }
            } else {
                timeline.input(floatArrayOf(kind, event.x / density, event.y / density,
                    if (action == MotionEvent.ACTION_SCROLL) event.getAxisValue(MotionEvent.AXIS_HSCROLL) * (if (touchpad) viewConfiguration.scaledHorizontalScrollFactor / density else 1f) else size.width / density,
                    if (action == MotionEvent.ACTION_SCROLL) -event.getAxisValue(MotionEvent.AXIS_VSCROLL) * (if (touchpad) viewConfiguration.scaledVerticalScrollFactor / density else 1f) else size.height / density,
                    flags.toFloat()))
            }
        } else {
            val batch = FloatArray(event.pointerCount * 6)
            for (index in 0 until event.pointerCount) {
                val phase = when {
                    action == MotionEvent.ACTION_CANCEL -> 18f
                    index == event.actionIndex && (action == MotionEvent.ACTION_DOWN || action == MotionEvent.ACTION_POINTER_DOWN) -> 15f
                    index == event.actionIndex && (action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_POINTER_UP) -> 17f
                    else -> 16f
                }
                val offset = index * 6
                batch[offset] = phase
                batch[offset + 1] = event.getX(index) / density
                batch[offset + 2] = event.getY(index) / density
                batch[offset + 3] = event.getPointerId(index).toFloat()
                batch[offset + 4] = size.width / density
                batch[offset + 5] = size.height / density
            }
            timeline.input(batch)
        }
        true
    }
}

// Twelve values per sample, bounded by the native queue's 192-value packet limit.
private const val PREVIEW_PEN_STRIDE = 12
private const val MAX_PREVIEW_PEN_SAMPLES = 16
