package dev.shrimply.app

import androidx.compose.foundation.focusable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.PointerType
import androidx.compose.ui.input.pointer.PointerIcon
import androidx.compose.ui.input.pointer.pointerHoverIcon
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.launch
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.isActive
import kotlinx.coroutines.withContext
import org.json.JSONObject

@Composable
internal fun NumberInput(label: String, value: Int, minimum: Int, maximum: Int, step: Int,
    enabled: Boolean, unit: String = "", showLabel: Boolean = true, onValueChange: (Int) -> Unit) {
    val focus = LocalFocusManager.current
    var editing by remember { mutableStateOf(false) }
    var draft by remember { mutableStateOf("") }
    val typography = MaterialTheme.typography.bodyMedium.copy(
        color = MaterialTheme.colorScheme.onSurface, fontFeatureSettings = "tnum")
    InspectorField(if (showLabel) label else "", minimumFieldWidth = 120.dp) { modifier ->
        InspectorInput(modifier, enabled) {
            val decrease = tr("Decrease")
            val increase = tr("Increase")
            IconButton(onClick = { focus.clearFocus(); onValueChange((value - step).coerceAtLeast(minimum)) },
                enabled = enabled && value > minimum, modifier = Modifier.semantics { contentDescription = decrease }) {
                Text("−", style = typography)
            }
            BasicTextField(value = if (editing) draft else value.toString(), onValueChange = { text ->
                if (text.isEmpty() || text.all { it in '0'..'9' } && text.length <= maximum.toString().length) {
                    draft = text
                    text.toIntOrNull()?.let { onValueChange(it.coerceIn(minimum, maximum)) }
                }
            }, enabled = enabled, singleLine = true, textStyle = typography.copy(textAlign = TextAlign.End),
                cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number, imeAction = ImeAction.Done),
                keyboardActions = KeyboardActions(onDone = { focus.clearFocus() }),
                modifier = Modifier.weight(1f).semantics { contentDescription = label }.onFocusChanged {
                    if (it.isFocused && !editing) draft = value.toString()
                    editing = it.isFocused
                })
            if (unit.isNotEmpty()) Text(unit, color = MaterialTheme.colorScheme.onSurfaceVariant)
            IconButton(onClick = { focus.clearFocus(); onValueChange((value + step).coerceAtMost(maximum)) },
                enabled = enabled && value < maximum, modifier = Modifier.semantics { contentDescription = increase }) {
                Text("+", style = typography)
            }
        }
    }
}

/** Native fields render Rust values and forward raw input; Rust owns all math. */
@Composable
internal fun NumberInput(timeline: TimelineSession, control: JSONObject, active: Boolean,
    trailing: (@Composable () -> Unit)?, send: (JSONObject) -> Unit,
    request: (suspend (JSONObject) -> JSONObject)? = null) {
    val enabled = active && control.getBoolean("editable")
    val owner = control.getJSONObject("command").toString()
    val events = remember(timeline.identity, owner) { Channel<JSONObject>(Channel.UNLIMITED) }
    val command = remember(timeline.identity, owner) { control.getJSONObject("command") }
    var response by remember(owner) { mutableStateOf<JSONObject?>(null) }
    var failure by remember(owner) { mutableStateOf<String?>(null) }
    val sendRequest by rememberUpdatedState(request)
    val captured by rememberUpdatedState(response?.optBoolean("capture") == true)
    val density = LocalDensity.current.density
    val context = LocalContext.current
    val resizeCursor = remember(context) { PointerIcon(android.view.PointerIcon.getSystemIcon(context, android.view.PointerIcon.TYPE_HORIZONTAL_DOUBLE_ARROW)) }
    val model = response?.optJSONObject("number") ?: control
    val fields = model.getJSONArray("fields")
    val editingAxis = response?.takeUnless { it.isNull("editing_axis") }?.getInt("editing_axis")
    var draft by remember(owner) { mutableStateOf(TextFieldValue()) }
    val focus = remember { FocusRequester() }

    LaunchedEffect(control.getJSONArray("fields").toString(), control.optJSONObject("lock")?.toString(), control.optBoolean("interaction_active")) {
        if (!control.optBoolean("interaction_active")) response = null
    }
    LaunchedEffect(enabled) {
        if (!enabled) events.send(JSONObject().put("event", "cancel"))
    }
    LaunchedEffect(editingAxis) {
        if (editingAxis != null) {
            val value = fields.getJSONObject(editingAxis).getString("edit_value")
            draft = TextFieldValue(value, TextRange(0, value.length))
            focus.requestFocus()
        }
    }
    suspend fun execute(event: JSONObject): JSONObject {
        val payload = JSONObject(command.toString())
        event.keys().forEach { payload.put(it, event.get(it)) }
        return sendRequest?.invoke(payload) ?: timeline.request(payload)
    }
    suspend fun receive(event: JSONObject) {
        try { response = execute(event); failure = null }
        catch (cancelled: CancellationException) { throw cancelled }
        catch (error: Exception) { response = null; failure = error.message }
    }
    val scope = rememberCoroutineScope()
    // Queue text before the next native focus/selection event, without awaiting each keystroke.
    val submit: (JSONObject) -> Unit = { event -> scope.launch(start = CoroutineStart.UNDISPATCHED) { receive(event) } }
    LaunchedEffect(timeline.identity, owner) {
        var pending: JSONObject? = null
        try {
            while (isActive) {
                var event = pending ?: events.receive()
                pending = null
                // Replace consecutive motion snapshots while preserving edges.
                while (event.optString("event") == "move") {
                    val next = events.tryReceive().getOrNull() ?: break
                    if (next.optString("event") == "move" && next.optInt("contacts") == event.optInt("contacts")) event = next else { pending = next; break }
                }
                receive(event)
            }
        } finally {
            withContext(NonCancellable) {
                try {
                    pending?.let { execute(it) }
                    while (true) execute(events.tryReceive().getOrNull() ?: break)
                } catch (_: Exception) { /* Rust reports conflicting project edits. */ }
                finally {
                    try { execute(JSONObject().put("event", "release")) }
                    catch (_: Exception) { /* The owning project may already be closed. */ }
                }
            }
        }
    }
    val valueStyle = MaterialTheme.typography.bodyMedium.copy(textAlign = TextAlign.End, fontFeatureSettings = "tnum")
    val lock = model.optJSONObject("lock")
    val toggle = lock ?: control.optJSONObject("automatic")
    val renderFields: @Composable (Modifier) -> Unit = { modifier ->
        Row(modifier, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            if (toggle != null) {
                val checked = toggle.getBoolean("checked")
                val locked = if (lock != null) checked else !checked
                val colors = MaterialTheme.colorScheme
                val container = if (locked) Color.Transparent else colors.secondaryContainer
                val content = if (locked) colors.onSurfaceVariant else colors.onSecondaryContainer
                IconToggleButton(checked = checked,
                    enabled = if (lock != null) enabled else active && toggle.getBoolean("enabled"),
                    colors = IconButtonDefaults.iconToggleButtonColors(
                        containerColor = container, checkedContainerColor = container,
                        contentColor = content, checkedContentColor = content,
                    ),
                    onCheckedChange = {
                        if (lock != null) events.trySend(JSONObject().put("event", "lock"))
                        else send(toggle.getJSONObject("command"))
                    }, modifier = Modifier.size(40.dp)) {
                    Icon(iconVector(toggle.getString("icon")), toggle.getString("label"), Modifier.size(16.dp))
                }
            }
            for (axis in 0 until fields.length()) {
                val field = fields.getJSONObject(axis)
                val editing = editingAxis == axis
                val interaction = if (editing) Modifier else Modifier.pointerHoverIcon(resizeCursor)
                    .semantics { if (enabled) onClick { events.trySend(JSONObject().put("event", "edit").put("axis", axis)); true } else disabled() }
                    .onPreviewKeyEvent {
                        if (enabled && it.type == KeyEventType.KeyDown && (it.key == Key.Enter || it.key == Key.NumPadEnter || it.key == Key.Spacebar)) {
                            events.trySend(JSONObject().put("event", "edit").put("axis", axis)); true
                        } else false
                    }.focusable(enabled)
                    .pointerInput(timeline.identity, owner, axis, enabled, density) {
                        if (!enabled) return@pointerInput
                        awaitEachGesture {
                            val down = awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
                            events.trySend(JSONObject().put("event", "begin").put("axis", axis)
                                .put("x", down.position.x / density).put("y", down.position.y / density)
                                .put("touch", down.type == PointerType.Touch).put("contacts", 1))
                            try {
                                while (true) {
                                    val event = awaitPointerEvent(PointerEventPass.Initial)
                                    val change = event.changes.firstOrNull { it.id == down.id }
                                    if (change == null) { events.trySend(JSONObject().put("event", "cancel")); break }
                                    events.trySend(JSONObject().put("event", if (change.pressed) "move" else "end")
                                        .put("x", change.position.x / density).put("y", change.position.y / density)
                                        .put("contacts", event.changes.count { it.pressed }))
                                    if (captured) change.consume()
                                    if (!change.pressed) break
                                }
                            } finally {
                                // Native cancellation and disposal never retain a provisional edit.
                                if (currentEvent.changes.any { it.id == down.id && it.pressed }) events.trySend(JSONObject().put("event", "cancel"))
                            }
                        }
                    }
                InspectorInput(Modifier.weight(1f).then(interaction), enabled, focused = editing) {
                    if (field.getString("icon").isNotEmpty()) Icon(iconVector(field.getString("icon")), null,
                        Modifier.size(16.dp).graphicsLayer { rotationZ = field.getDouble("icon_rotation").toFloat() })
                    if (field.getString("prefix").isNotEmpty()) Text(field.getString("prefix"), color = MaterialTheme.colorScheme.onSurfaceVariant)
                    Box(Modifier.weight(1f), contentAlignment = Alignment.CenterEnd) {
                        if (editing) {
                            var hadFocus by remember(owner, axis) { mutableStateOf(false) }
                            BasicTextField(value = draft, onValueChange = {
                                draft = it
                                submit(JSONObject().put("event", "text").put("axis", axis).put("text", it.text))
                            }, enabled = enabled, singleLine = true,
                                cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
                                textStyle = valueStyle.copy(color = LocalContentColor.current),
                                keyboardOptions = KeyboardOptions(keyboardType = if (field.getString("keyboard") == "decimal") KeyboardType.Decimal else KeyboardType.Text, imeAction = ImeAction.Done),
                                keyboardActions = KeyboardActions(onDone = { submit(JSONObject().put("event", "commit").put("axis", axis).put("text", draft.text)) }),
                                modifier = Modifier.fillMaxWidth().focusRequester(focus)
                                    .onFocusChanged { state ->
                                        if (hadFocus && !state.isFocused) submit(JSONObject().put("event", "commit").put("axis", axis).put("text", draft.text))
                                        hadFocus = state.isFocused
                                    }.onPreviewKeyEvent {
                                        if (it.type == KeyEventType.KeyDown && it.key == Key.Escape) {
                                            events.trySend(JSONObject().put("event", "cancel")); true
                                        } else false
                                    })
                        } else Text(field.getString("display"), Modifier.fillMaxWidth(), maxLines = 1,
                            overflow = TextOverflow.Ellipsis, style = valueStyle)
                    }
                    if (field.getString("suffix").isNotEmpty()) Text(field.getString("suffix"), color = MaterialTheme.colorScheme.onSurfaceVariant)
                }
            }
        }
    }
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        val minimumWidth = 56.dp * fields.length() + 4.dp * (fields.length() - 1).coerceAtLeast(0) +
            if (toggle == null) 0.dp else 44.dp
        InspectorField(control.getString("label"), minimumFieldWidth = minimumWidth,
            trailing = trailing, field = renderFields)
        val message = failure ?: response?.optString("validation_message").orEmpty()
        if (message.isNotEmpty()) Text(message, color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodySmall)
    }
}
