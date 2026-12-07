package dev.shrimply.app

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.size
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp

private val activityIconSize = 16.dp

@Composable
internal fun ActivityIndicator(
    icon: String,
    label: String,
    busy: Boolean,
    rotateIcon: Boolean = false,
) {
    if (busy && !rotateIcon) {
        CircularProgressIndicator(
            Modifier.size(activityIconSize).semantics { contentDescription = label },
            strokeWidth = 2.dp,
        )
        return
    }

    val rotation = if (busy) {
        val transition = rememberInfiniteTransition(label = "Activity icon")
        val angle by transition.animateFloat(
            initialValue = 0f,
            targetValue = 360f,
            animationSpec = infiniteRepeatable(tween(1000, easing = LinearEasing)),
            label = "Activity icon rotation",
        )
        angle
    } else {
        0f
    }
    Icon(iconVector(icon), label, Modifier.size(activityIconSize).clipToBounds().rotate(rotation))
}
