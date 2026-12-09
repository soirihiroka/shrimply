package dev.shrimply.app

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.isCtrlPressed
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp

@Composable
internal fun SearchInput(value: String, onValueChange: (String) -> Unit, enabled: Boolean, label: String,
    modifier: Modifier = Modifier,
) {
    var focused by remember { mutableStateOf(false) }
    InspectorInput(modifier, enabled, focused = focused) {
        TextInput(value, onValueChange, enabled, label,
            Modifier.weight(1f).onFocusChanged { focused = it.isFocused }, placeholder = label)
    }
}

@Composable
internal fun TextInput(
    value: String, onValueChange: (String) -> Unit, enabled: Boolean, description: String,
    modifier: Modifier = Modifier, multiline: Boolean = false, placeholder: String = "",
    style: TextStyle = MaterialTheme.typography.bodyMedium,
    onEscape: (() -> Unit)? = null, onSubmit: (() -> Unit)? = null,
    initialSelection: TextRange = TextRange.Zero,
) {
    var field by remember { mutableStateOf(TextFieldValue(value, initialSelection)) }
    val displayed = field.copy(text = value)
    SideEffect {
        if (displayed.selection != field.selection || displayed.composition != field.composition) field = displayed
    }
    var lastText by remember(value) { mutableStateOf(value) }
    BasicTextField(
        value = displayed, onValueChange = {
            field = it
            if (it.text != lastText) {
                lastText = it.text
                onValueChange(it.text)
            }
        }, enabled = enabled,
        modifier = modifier.padding(vertical = 6.dp)
            .semantics { contentDescription = description }
            .onPreviewKeyEvent {
                val enter = it.key == Key.Enter || it.key == Key.NumPadEnter
                when {
                    onSubmit != null && enter && (!multiline || it.isCtrlPressed) -> {
                        if (it.type == KeyEventType.KeyDown) onSubmit()
                        true
                    }
                    it.key == Key.Escape && onEscape != null -> {
                        if (it.type == KeyEventType.KeyDown) onEscape()
                        true
                    }
                    else -> false
                }
            },
        textStyle = style.copy(color = MaterialTheme.colorScheme.onSurface),
        cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
        singleLine = !multiline, maxLines = if (multiline) 8 else 1,
        keyboardOptions = KeyboardOptions(imeAction = if (multiline || onSubmit == null) ImeAction.Default else ImeAction.Done),
        keyboardActions = KeyboardActions(onDone = { if (onSubmit == null) defaultKeyboardAction(ImeAction.Done) else onSubmit() }),
        decorationBox = { inner ->
            Box(contentAlignment = Alignment.CenterStart, propagateMinConstraints = true) {
                if (value.isEmpty() && placeholder.isNotEmpty()) Text(placeholder, style = style,
                    color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
                inner()
            }
        },
    )
}
