package dev.shrimply.app

import androidx.compose.foundation.layout.size
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

@Composable
internal fun ActivityIndicator(icon: String, label: String, busy: Boolean, iconSize: Dp = 16.dp, spinnerSize: Dp = 16.dp) {
    if (busy) {
        CircularProgressIndicator(
            Modifier.size(spinnerSize).semantics { contentDescription = label },
            strokeWidth = 2.dp,
        )
    } else {
        Icon(iconVector(icon), label, Modifier.size(iconSize))
    }
}
