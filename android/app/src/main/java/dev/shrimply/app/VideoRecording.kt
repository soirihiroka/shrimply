package dev.shrimply.app

import android.Manifest
import android.app.Activity
import android.content.pm.PackageManager
import android.hardware.camera2.CameraManager
import android.hardware.display.DisplayManager
import android.media.AudioDeviceCallback
import android.media.AudioDeviceInfo
import android.media.AudioManager
import android.media.projection.MediaProjectionManager
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import android.util.Size
import android.view.Surface
import android.view.WindowManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.LocalActivity
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.coroutines.launch
import org.json.JSONObject

/** Consent and native surfaces forward lifecycle events to Rust's recording job. */
@Composable
internal fun VideoRecordingAction(timeline: TimelineSession, onError: (String) -> Unit) {
    val event by timeline.snapshot
    val recording = event.optJSONObject("video_recording")
    val context = LocalContext.current
    val activity = checkNotNull(LocalActivity.current)
    val scope = rememberCoroutineScope()
    val main = remember { Handler(Looper.getMainLooper()) }
    val currentError by rememberUpdatedState(onError)
    var requested by rememberSaveable { mutableStateOf<String?>(null) }
    var pending by rememberSaveable { mutableStateOf<String?>(null) }
    var camera by remember(timeline.identity) { mutableStateOf<CameraRecording?>(null) }
    val cameraManager = remember(context) { context.getSystemService(CameraManager::class.java) }
    val audioManager = remember(context) { context.getSystemService(AudioManager::class.java) }
    val lifecycle by LocalLifecycleOwner.current.lifecycle.currentStateFlow.collectAsState()
    var inventoryRevision by remember { mutableIntStateOf(0) }
    val bounds = activity.windowManager.maximumWindowMetrics.bounds
    val screenSize = Size(bounds.width(), bounds.height())
    val receive: (JSONObject) -> Unit = { value -> main.post { scope.launch {
        val id = value.getString("id")
        val terminal = when (value.getString("event")) {
            "finished", "failed", "cancelled" -> true
            else -> false
        }
        try {
            timeline.request("video_recording_event", *value.keys().asSequence().map { it to value.get(it) }.toList().toTypedArray())
        } catch (cancelled: CancellationException) { throw cancelled }
        catch (error: Exception) { currentError(error.message ?: error.javaClass.simpleName) }
        finally {
            if (terminal) {
                if (camera?.id == id) camera = null
                ScreenRecordingService.acknowledge(id)
            }
        }
    } } }
    fun displayRotation() = when (activity.display?.rotation) {
            Surface.ROTATION_90 -> 90
            Surface.ROTATION_180 -> 180
            Surface.ROTATION_270 -> 270
            else -> 0
    }
    fun startCamera(config: JSONObject) {
        camera = CameraRecording(context.applicationContext, config, displayRotation(), receive)
    }
    DisposableEffect(activity, camera) {
        val activeCamera = camera ?: return@DisposableEffect onDispose {}
        val manager = activity.getSystemService(DisplayManager::class.java)
        val listener = object : DisplayManager.DisplayListener {
            override fun onDisplayAdded(displayId: Int) {}
            override fun onDisplayRemoved(displayId: Int) {}
            override fun onDisplayChanged(displayId: Int) {
                if (activity.display?.displayId == displayId) activeCamera.updateRotation(displayRotation())
            }
        }
        manager.registerDisplayListener(listener, main)
        activeCamera.updateRotation(displayRotation())
        onDispose { manager.unregisterDisplayListener(listener) }
    }
    DisposableEffect(cameraManager, audioManager, timeline.identity) {
        val availability = object : CameraManager.AvailabilityCallback() {
            override fun onCameraAvailable(cameraId: String) { inventoryRevision++ }
            override fun onCameraUnavailable(cameraId: String) { inventoryRevision++ }
        }
        val inputs = object : AudioDeviceCallback() {
            override fun onAudioDevicesAdded(devices: Array<out AudioDeviceInfo>) {
                if (devices.any { it.isSource }) inventoryRevision++
            }
            override fun onAudioDevicesRemoved(devices: Array<out AudioDeviceInfo>) {
                if (devices.any { it.isSource }) inventoryRevision++
            }
        }
        cameraManager.registerAvailabilityCallback(availability, main)
        audioManager.registerAudioDeviceCallback(inputs, main)
        onDispose {
            cameraManager.unregisterAvailabilityCallback(availability)
            audioManager.unregisterAudioDeviceCallback(inputs)
            camera?.stop()
        }
    }
    LaunchedEffect(timeline.identity, screenSize, inventoryRevision) {
        try {
            val (devices, encoders) = withContext(Dispatchers.IO) {
                recordingVideoSources(cameraManager, screenSize) to streamingHardwareEncoders()
            }
            val name = Settings.Global.getString(context.contentResolver, "device_name")?.trim()
                ?.takeIf { it.isNotEmpty() && !it.equals("Shrimply", ignoreCase = true) }
                ?: android.os.Build.MODEL
            timeline.request("recording_sources", "video" to devices, "encoders" to encoders, "host_name" to name)
        } catch (cancelled: CancellationException) { throw cancelled }
        catch (error: Exception) { currentError(error.message ?: error.javaClass.simpleName) }
    }
    val microphone = Manifest.permission.RECORD_AUDIO
    var microphonePrompt by rememberSaveable { mutableStateOf(false) }
    var microphoneRequested by rememberSaveable { mutableStateOf(false) }
    val microphonePermission = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        microphonePrompt = false
        scope.launch { timeline.request("live_microphone_permission", "granted" to granted) }
    }
    val requestMicrophone = event.optJSONObject("playback")?.optBoolean("request_microphone") == true
    LaunchedEffect(timeline.identity, lifecycle, requestMicrophone, pending) {
        if (!requestMicrophone) microphoneRequested = false
        if (lifecycle != Lifecycle.State.RESUMED || microphonePrompt) return@LaunchedEffect
        if (context.checkSelfPermission(microphone) == PackageManager.PERMISSION_GRANTED)
            timeline.request("live_microphone_permission", "granted" to true)
        else if (requestMicrophone && !microphoneRequested && pending == null) {
            microphoneRequested = true
            microphonePrompt = true
            microphonePermission.launch(microphone)
        }
    }
    val cameraPermissionMessage = tr("Camera permission is required to record video.")
    val permission = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        val config = pending?.let(::JSONObject)
        pending = null
        if (config != null) {
            val id = config.getString("id")
            val current = timeline.snapshot.value.optJSONObject("video_recording")
            if (current?.optString("id") == id && current.optString("state") == "start") {
                if (granted) startCamera(config)
                else receive(JSONObject().put("id", id).put("event", "failed")
                    .put("error", cameraPermissionMessage).put("permission_denied", true))
            }
        }
    }
    val consent = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
        val config = pending?.let(::JSONObject)
        pending = null
        if (config != null) {
            val id = config.getString("id")
            val current = timeline.snapshot.value.optJSONObject("video_recording")
            if (current?.optString("id") == id && current.optString("state") == "start" && result.resultCode == Activity.RESULT_OK && result.data != null) {
                val bounds = activity.windowManager.maximumWindowMetrics.bounds
                val native = JSONObject(config.toString()).put("screen_width", bounds.width()).put("screen_height", bounds.height())
                    .put("density_dpi", activity.resources.configuration.densityDpi)
                ScreenRecordingService.start(context, timeline.identity, native, result.resultCode, result.data!!, receive)
            } else receive(JSONObject().put("id", id).put("event", "cancelled"))
        }
    }
    val id = recording?.optString("id")
    val window = activity.window
    val keepAwake = camera != null || id != null ||
        event.optJSONObject("playback")?.optBoolean("local_recording") == true
    DisposableEffect(window, keepAwake) {
        val flag = WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON
        val added = keepAwake && (window.attributes.flags and flag) == 0
        if (added) window.addFlags(flag)
        onDispose { if (added) window.clearFlags(flag) }
    }
    DisposableEffect(timeline.identity, id) {
        if (id != null) ScreenRecordingService.observe(timeline.identity, id, receive)
        onDispose {}
    }
    val features = recording?.optJSONObject("features")?.toString()
    LaunchedEffect(id, features, camera) {
        camera?.takeIf { it.id == id }?.applyFeatures(features?.let(::JSONObject))
    }
    LaunchedEffect(id, recording?.optString("state"), lifecycle, microphonePrompt) {
        val value = recording ?: return@LaunchedEffect
        if (value.getString("state") == "stop") {
            val activeCamera = camera?.takeIf { it.id == value.getString("id") }
            if (activeCamera != null) activeCamera.stop()
            else if (!ScreenRecordingService.stop(value.getString("id"))) {
                pending = null
                receive(JSONObject().put("id", value.getString("id")).put("event", "cancelled"))
            }
        } else if (lifecycle == Lifecycle.State.RESUMED && !microphonePrompt && requested != value.getString("id")) {
            requested = value.getString("id")
            if (!value.isNull("camera_id")) {
                if (context.checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED)
                    startCamera(value)
                else {
                    pending = value.toString()
                    permission.launch(Manifest.permission.CAMERA)
                }
            } else {
                pending = value.toString()
                consent.launch(context.getSystemService(MediaProjectionManager::class.java).createScreenCaptureIntent())
            }
        }
    }
}
