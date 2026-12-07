package dev.shrimply.app

import androidx.compose.foundation.layout.size
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp

private val activityIconSize = 16.dp

@Composable
internal fun ActivityIndicator(icon: String, label: String, busy: Boolean) {
    if (busy) {
        CircularProgressIndicator(
            Modifier.size(activityIconSize).semantics { contentDescription = label },
            strokeWidth = 2.dp,
        )
    } else {
        Icon(iconVector(icon), label, Modifier.size(activityIconSize))
    }
}
