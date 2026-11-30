package dev.shrimply.app

import android.Manifest
import android.content.pm.PackageManager
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalContext
import kotlinx.coroutines.CompletableDeferred

private const val LocalNetworkPermissionApi = 37

@Composable
internal fun rememberProjectServerAccess(): suspend () -> Unit {
    if (Build.VERSION.SDK_INT < LocalNetworkPermissionApi) return {}
    val context = LocalContext.current
    val permissionDenied = tr("Local network access is required to connect to a project server.")
    val permission = Manifest.permission.ACCESS_LOCAL_NETWORK
    val pending = remember { mutableStateOf<CompletableDeferred<Boolean>?>(null) }
    val request = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        pending.value?.complete(granted)
        pending.value = null
    }
    return {
        if (context.checkSelfPermission(permission) != PackageManager.PERMISSION_GRANTED) {
            val result = pending.value ?: CompletableDeferred<Boolean>().also {
                pending.value = it
                request.launch(permission)
            }
            check(result.await()) { permissionDenied }
        }
    }
}
