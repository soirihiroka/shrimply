package dev.shrimply.app

import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraManager
import android.media.MediaRecorder
import android.util.Size
import org.json.JSONArray
import org.json.JSONObject

private fun feature(id: String, label: String, kind: JSONObject, keyframeable: Boolean = false,
    automatic: String? = null, readOnly: Boolean = false): JSONObject =
    JSONObject().put("id", id).put("label", label).put("kind", kind)
        .put("keyframeable", keyframeable).put("auto_feature_id", automatic).put("read_only", readOnly)

private fun choice(id: String, label: String, options: List<Pair<String, String>>): JSONObject =
    feature(id, label, JSONObject().put("kind", "choice").put("default", options.first().first)
        .put("options", JSONArray(options.map { (value, title) -> JSONObject().put("value", value).put("label", title) })))

private fun fps(rates: List<Int>) = choice("fps", "Frame Rate",
    listOf("" to "Project FPS") + rates.distinct().sorted().map { it.toString() to "$it FPS" })

private fun boolean(id: String, label: String, default: Boolean) =
    feature(id, label, JSONObject().put("kind", "bool").put("default", default))

private fun integer(id: String, label: String, min: Number, max: Number, default: Number, unit: String? = null,
    automatic: String? = null) = feature(id, label,
    JSONObject().put("kind", "int").put("min", min).put("max", max).put("step", 1).put("default", default)
        .put("unit", unit), keyframeable = true, automatic = automatic)

private fun decimal(id: String, label: String, min: Float, max: Float, step: Float, default: Float, unit: String? = null) =
    feature(id, label, JSONObject().put("kind", "float").put("min", min).put("max", max)
        .put("step", step).put("default", default).put("unit", unit), keyframeable = true)

private fun videoSource(id: String, name: String, type: String, features: List<JSONObject>) =
    JSONObject().put("id", id).put("name", name).put("media", "video")
        .put("device_type", type).put("features", JSONArray(features))

internal fun cameraRecordingSizes(info: CameraCharacteristics): List<Size> =
    info.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP)
        ?.getOutputSizes(MediaRecorder::class.java).orEmpty().distinct()

internal fun recordingVideoSources(camera: CameraManager, screen: Size): JSONArray {
    val avc = videoEncoders("video/avc", hardware = true).mapNotNull { (_, caps) -> caps.videoCapabilities }.toList()
    val screenRates = listOf(24, 30, 60).filter { fps ->
        avc.any { video ->
            val width = (screen.width + video.widthAlignment - 1) / video.widthAlignment * video.widthAlignment
            val height = (screen.height + video.heightAlignment - 1) / video.heightAlignment * video.heightAlignment
            video.areSizeAndRateSupported(width, height, fps.toDouble())
        }
    }
    val sources = JSONArray().put(videoSource("screen", "Screen Capture", "android_media_projection",
        listOf(fps(screenRates))))
    val cameras = camera.cameraIdList.mapNotNull { id ->
        runCatching { camera.getCameraCharacteristics(id) }.getOrNull()?.let { info ->
            val label = when (info.get(CameraCharacteristics.LENS_FACING)) {
                CameraCharacteristics.LENS_FACING_FRONT -> "Front Camera"
                CameraCharacteristics.LENS_FACING_BACK -> "Back Camera"
                else -> "External Camera"
            }
            Triple(id, label, info)
        }
    }.filter { (_, _, info) -> cameraRecordingSizes(info).isNotEmpty() }
    val names = cameras.groupingBy { it.second }.eachCount()
    for ((id, name, info) in cameras) {
        val sizes = cameraRecordingSizes(info).sortedByDescending { it.width.toLong() * it.height }
        val rates = info.get(CameraCharacteristics.CONTROL_AE_AVAILABLE_TARGET_FPS_RANGES).orEmpty()
        val features = buildList {
            add(fps(rates.map { it.upper }))
            add(choice("resolution", "Resolution", listOf("" to "Auto") + sizes.map {
                "${it.width}x${it.height}" to "${it.width} × ${it.height}"
            }))
            info.get(CameraCharacteristics.CONTROL_ZOOM_RATIO_RANGE)?.takeIf { it.lower < it.upper }?.let {
                add(decimal("zoom", "Zoom", it.lower, it.upper, 0.01f, it.clamp(1f), "×"))
            }
            if (info.get(CameraCharacteristics.FLASH_INFO_AVAILABLE) == true) add(boolean("torch", "Torch", false))
            val ev = info.get(CameraCharacteristics.CONTROL_AE_COMPENSATION_RANGE)
            val evStep = info.get(CameraCharacteristics.CONTROL_AE_COMPENSATION_STEP)?.toFloat()
            if (ev != null && evStep != null && evStep > 0 && ev.lower < ev.upper) {
                add(decimal("exposure_compensation", "Exposure Compensation", ev.lower * evStep, ev.upper * evStep, evStep, 0f, "EV"))
            }
            val sensitivity = info.get(CameraCharacteristics.SENSOR_INFO_SENSITIVITY_RANGE)
            val exposure = info.get(CameraCharacteristics.SENSOR_INFO_EXPOSURE_TIME_RANGE)
            val manual = info.get(CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES)
                ?.contains(CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES_MANUAL_SENSOR) == true
            if (manual && sensitivity != null && exposure != null) {
                add(boolean("auto_exposure", "Automatic Exposure", true))
                add(integer("iso", "ISO", sensitivity.lower, sensitivity.upper, sensitivity.lower, automatic = "auto_exposure"))
                val lower = ((exposure.lower + 999) / 1000).coerceAtLeast(1)
                val upper = (exposure.upper / 1000).coerceAtLeast(lower)
                add(integer("exposure_us", "Exposure Time", lower, upper, (1_000_000L / 60).coerceIn(lower, upper),
                    "µs", automatic = "auto_exposure"))
            }
            val modes = info.get(CameraCharacteristics.CONTROL_AF_AVAILABLE_MODES) ?: intArrayOf()
            val focus = info.get(CameraCharacteristics.LENS_INFO_MINIMUM_FOCUS_DISTANCE) ?: 0f
            if (focus > 0 && CameraCharacteristics.CONTROL_AF_MODE_OFF in modes &&
                CameraCharacteristics.CONTROL_AF_MODE_CONTINUOUS_VIDEO in modes) {
                add(boolean("auto_focus", "Automatic Focus", true))
                add(feature("focus", "Focus Distance", JSONObject().put("kind", "float").put("min", 0)
                    .put("max", focus).put("step", 0.01).put("default", 0).put("unit", "dpt"),
                    keyframeable = true, automatic = "auto_focus"))
            }
            if (info.get(CameraCharacteristics.CONTROL_AWB_LOCK_AVAILABLE) == true)
                add(boolean("white_balance_lock", "Lock White Balance", false))
        }
        sources.put(videoSource(id, if (names.getValue(name) == 1) name else "$name ($id)", "android_camera2", features))
    }
    return sources
}
