package dev.shrimply.app

import androidx.compose.foundation.layout.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import org.json.JSONObject

/** Native tag entry and pills forward Rust's opaque commands. */
@Composable
internal fun Tags(control: JSONObject, enabled: Boolean, send: (JSONObject) -> Unit) {
    var draft by rememberSaveable(control.getString("id")) { mutableStateOf("") }
    val tags = control.getJSONArray("tags").objects()
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        InspectorField(control.getString("label")) { modifier ->
            InspectorInput(modifier, enabled) {
                InspectorTextEntry(draft, { draft = it }, enabled,
                    description = control.getString("add_label"), placeholder = control.getString("placeholder")) {
                    if (draft.isNotBlank()) {
                        send(JSONObject(control.getJSONObject("add_command").toString()).put("value", draft))
                        draft = ""
                    }
                }
            }
        }
        if (tags.isNotEmpty()) FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            tags.forEach { tag -> key(tag.getString("value")) {
                InputChip(selected = false, onClick = { send(tag.getJSONObject("command")) }, enabled = enabled,
                    shape = MaterialTheme.shapes.small, border = null,
                    colors = InputChipDefaults.inputChipColors(containerColor = MaterialTheme.colorScheme.surfaceContainerHigh),
                    label = { Text(tag.getString("value")) }, trailingIcon = {
                        Icon(iconVector(control.getString("remove_icon")), tag.getString("remove_label"), Modifier.size(16.dp))
                    })
            } }
        }
    }
}
