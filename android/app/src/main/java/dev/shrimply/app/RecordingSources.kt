package dev.shrimply.app

import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraManager
import android.hardware.camera2.CaptureRequest
import android.hardware.camera2.CaptureResult
import android.media.MediaRecorder
import android.os.Build
import android.util.Range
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

private fun boolean(id: String, label: String, default: Boolean, keyframeable: Boolean = false) =
    feature(id, label, JSONObject().put("kind", "bool").put("default", default), keyframeable)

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

internal data class CameraWhiteBalance(val temperature: Range<Int>, val supportsTint: Boolean)

internal val cameraTintRange = Range(-50, 50)
internal const val WHITE_BALANCE_OFFSET = "white_balance_temperature_offset"
internal const val WHITE_BALANCE_TINT = "white_balance_tint"

internal fun supportsWhiteBalanceOffsets(info: CameraCharacteristics): Boolean {
    val requests = info.availableCaptureRequestKeys.orEmpty()
    val results = info.availableCaptureResultKeys.orEmpty()
    return info.get(CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES)
        ?.contains(CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES_MANUAL_POST_PROCESSING) == true &&
        info.get(CameraCharacteristics.CONTROL_AWB_AVAILABLE_MODES)
            ?.contains(CaptureRequest.CONTROL_AWB_MODE_OFF) == true &&
        CaptureRequest.COLOR_CORRECTION_GAINS in requests &&
        CaptureRequest.COLOR_CORRECTION_TRANSFORM in requests &&
        CaptureResult.COLOR_CORRECTION_GAINS in results &&
        CaptureResult.COLOR_CORRECTION_TRANSFORM in results
}

internal fun cameraWhiteBalance(info: CameraCharacteristics): CameraWhiteBalance? {
    if (Build.VERSION.SDK_INT < 36 ||
        info.get(CameraCharacteristics.COLOR_CORRECTION_AVAILABLE_MODES)
            ?.contains(CaptureRequest.COLOR_CORRECTION_MODE_CCT) != true ||
        info.get(CameraCharacteristics.CONTROL_AWB_AVAILABLE_MODES)
            ?.contains(CaptureRequest.CONTROL_AWB_MODE_OFF) != true) return null
    val keys = info.availableCaptureRequestKeys.orEmpty()
    if (CaptureRequest.COLOR_CORRECTION_COLOR_TEMPERATURE !in keys) return null
    val temperature = info.get(CameraCharacteristics.COLOR_CORRECTION_COLOR_TEMPERATURE_RANGE)
        ?.takeIf { it.lower < it.upper } ?: return null
    return CameraWhiteBalance(temperature, CaptureRequest.COLOR_CORRECTION_COLOR_TINT in keys)
}

internal fun recordingVideoSources(camera: CameraManager, screen: Size): JSONArray {
    val encoders = ScreenEncoders("video/avc")
    val screenRates = listOf(24, 30, 60).filter { encoders.select(screen, it.toDouble()) != null }
    val sources = JSONArray().put(videoSource("screen", "Screen Capture", "android_media_projection",
        listOf(fps(screenRates), feature("pick_screen", "Pick Screen", JSONObject()
            .put("kind", "action").put("label", "Pick Screen")))))
    val cameras = runCatching { camera.cameraIdList }.getOrDefault(emptyArray()).mapNotNull { id ->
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
            if (info.get(CameraCharacteristics.FLASH_INFO_AVAILABLE) == true)
                add(boolean("torch", "Torch", false, keyframeable = true))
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
            val whiteBalance = cameraWhiteBalance(info)
            if (whiteBalance != null) {
                val temperature = whiteBalance.temperature
                add(boolean("auto_white_balance", "Automatic White Balance", true))
                add(integer("white_balance_temperature", "White Balance Temperature",
                    temperature.lower, temperature.upper, temperature.clamp(5000),
                    "K", automatic = "auto_white_balance"))
                if (whiteBalance.supportsTint) {
                    add(integer(WHITE_BALANCE_TINT, "White Balance Tint",
                        cameraTintRange.lower, cameraTintRange.upper, 0, automatic = "auto_white_balance"))
                }
            } else if (supportsWhiteBalanceOffsets(info)) {
                add(boolean("auto_white_balance", "Automatic White Balance", true))
                add(integer(WHITE_BALANCE_OFFSET, "White Balance Temperature Offset",
                    cameraTintRange.lower, cameraTintRange.upper, 0, "%", automatic = "auto_white_balance"))
                add(integer(WHITE_BALANCE_TINT, "White Balance Tint",
                    cameraTintRange.lower, cameraTintRange.upper, 0, "%", automatic = "auto_white_balance"))
            }
        }
        sources.put(videoSource(id, if (names.getValue(name) == 1) name else "$name ($id)", "android_camera2", features))
    }
    return sources
}
