package dev.shrimply.app

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.ImageFormat
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraManager
import android.hardware.camera2.CaptureRequest
import android.hardware.camera2.CaptureResult
import android.hardware.camera2.TotalCaptureResult
import android.hardware.camera2.params.ColorSpaceTransform
import android.hardware.camera2.params.OutputConfiguration
import android.hardware.camera2.params.RggbChannelVector
import android.hardware.camera2.params.SessionConfiguration
import android.media.MediaMetadataRetriever
import android.media.MediaRecorder
import android.os.Build
import android.os.Handler
import android.os.HandlerThread
import android.util.Size
import android.view.Surface
import org.json.JSONObject

internal object NativeVideoRecordingPreview {
    external fun openSurface(
        id: String,
        width: Int,
        height: Int,
        displayWidth: Int,
        displayHeight: Int,
        rotationDegrees: Int,
        itemId: String?,
        imageFormat: Int,
    ): Surface

    external fun isCapturing(itemId: String?): Boolean
    external fun setRotation(id: String, rotationDegrees: Int)
    external fun closeSurface(id: String)
}

internal class CameraRecording(
    private val context: Context,
    private val config: JSONObject,
    initialRotation: Int,
    private val deliver: (JSONObject) -> Unit,
) {
    val id: String = config.getString("id")
    private val previewOnly = config.optBoolean("preview_only")
    private val thread = HandlerThread("camera-recording").apply { start() }
    private val handler = Handler(thread.looper)
    private var deviceRotation = initialRotation
    private var previewSize: Size? = null
    private var overrides = config.optJSONObject("features")
    private var request: CaptureRequest.Builder? = null
    private var characteristics: CameraCharacteristics? = null
    private var lastResult: TotalCaptureResult? = null
    private var recordedAt = 0L
    private var lastTelemetry = 0L
    private var recorder: MediaRecorder? = null
    private var previewSurface: Surface? = null
    private var camera: CameraDevice? = null
    private var whiteBalance: CameraWhiteBalance? = null
    private var whiteBalanceOffsets = false
    private var waitingForWhiteBalance = false
    private var automaticColors: Pair<RggbChannelVector, ColorSpaceTransform>? = null
    private var session: CameraCaptureSession? = null
    private var opening = false
    private var started = false
    private var finished = false
    private var terminal: JSONObject? = null
    private lateinit var size: Size

    init { handler.post { attempt(::open) } }

    fun stop() { handler.post { finish(null) } }

    fun updateRotation(rotation: Int) {
        handler.post {
            if (finished || rotation == deviceRotation) return@post
            deviceRotation = rotation
            if (previewSurface != null) {
                val orientation = cameraOrientation()
                NativeVideoRecordingPreview.setRotation(id, orientation)
                if (started && !config.isNull("item_id")) publishReady(orientation)
            }
        }
    }

    private fun cameraOrientation(): Int {
        val sensor = characteristics?.get(CameraCharacteristics.SENSOR_ORIENTATION) ?: 0
        val facing = characteristics?.get(CameraCharacteristics.LENS_FACING)
        val rotation = when (facing) {
            CameraCharacteristics.LENS_FACING_BACK -> -deviceRotation
            CameraCharacteristics.LENS_FACING_FRONT -> deviceRotation
            else -> 0
        }
        return (sensor + rotation + 360) % 360
    }

    private fun publishReady(orientation: Int) {
        val source = if (previewOnly) previewSize ?: size else size
        val transpose = orientation % 180 != 0 && !config.isNull("item_id")
        deliver(event("ready").put("width", if (transpose) source.height else source.width)
            .put("height", if (transpose) source.width else source.height))
    }

    fun applyFeatures(values: JSONObject?) {
        handler.post {
            if (!finished && values?.toString() != overrides?.toString()) {
                overrides = values
                attempt(::submitRequest)
            }
        }
    }

    private val captureResults = object : CameraCaptureSession.CaptureCallback() {
        override fun onCaptureCompleted(session: CameraCaptureSession, request: CaptureRequest, result: TotalCaptureResult) {
            lastResult = result
            if (whiteBalanceOffsets && request.get(CaptureRequest.CONTROL_AWB_MODE) == CaptureRequest.CONTROL_AWB_MODE_AUTO) {
                val gains = result.get(CaptureResult.COLOR_CORRECTION_GAINS)
                val transform = result.get(CaptureResult.COLOR_CORRECTION_TRANSFORM)
                if (gains != null && transform != null) {
                    automaticColors = gains to transform
                    if (waitingForWhiteBalance) attempt(::submitRequest)
                }
            }
            val now = System.nanoTime()
            if (!started || config.isNull("item_id") || now - lastTelemetry < 100_000_000L) return
            lastTelemetry = now
            val values = JSONObject()
            fun put(id: String, kind: String, value: Number?) {
                if (value != null) values.put(id, JSONObject().put("kind", kind).put("value", value))
            }
            put("iso", "int", result.get(CaptureResult.SENSOR_SENSITIVITY))
            put("exposure_us", "int", result.get(CaptureResult.SENSOR_EXPOSURE_TIME)?.div(1000))
            put("zoom", "float", result.get(CaptureResult.CONTROL_ZOOM_RATIO))
            put("focus", "float", result.get(CaptureResult.LENS_FOCUS_DISTANCE))
            if (characteristics?.get(CameraCharacteristics.FLASH_INFO_AVAILABLE) == true)
                result.get(CaptureResult.FLASH_MODE)?.let { mode ->
                    values.put("torch", JSONObject().put("kind", "bool")
                        .put("value", mode == CaptureRequest.FLASH_MODE_TORCH))
                }
            if (Build.VERSION.SDK_INT >= 36 && whiteBalance != null) {
                put("white_balance_temperature", "int", result.get(CaptureResult.COLOR_CORRECTION_COLOR_TEMPERATURE))
                put(WHITE_BALANCE_TINT, "int", result.get(CaptureResult.COLOR_CORRECTION_COLOR_TINT))
            }
            if (values.length() > 0) deliver(event("telemetry").put("values", values)
                .put("elapsed_us", (now - recordedAt) / 1000))
        }
    }

    private fun submitRequest() {
        val builder = request ?: return
        val capture = session ?: return
        val info = characteristics ?: return
        val values = overrides
        if (!config.isNull("item_id")) {
            fun value(name: String) = values?.optJSONObject(name)
            val zoom = info.get(CameraCharacteristics.CONTROL_ZOOM_RATIO_RANGE)
            if (zoom != null) builder.set(CaptureRequest.CONTROL_ZOOM_RATIO,
                zoom.clamp(value("zoom")?.getDouble("value")?.toFloat() ?: 1f))
            if (info.get(CameraCharacteristics.FLASH_INFO_AVAILABLE) == true)
                builder.set(CaptureRequest.FLASH_MODE, if (value("torch")?.getBoolean("value") == true)
                    CaptureRequest.FLASH_MODE_TORCH else CaptureRequest.FLASH_MODE_OFF)
            val ev = info.get(CameraCharacteristics.CONTROL_AE_COMPENSATION_RANGE)
            val evStep = info.get(CameraCharacteristics.CONTROL_AE_COMPENSATION_STEP)?.toDouble()
            if (ev != null && evStep != null && evStep > 0)
                builder.set(CaptureRequest.CONTROL_AE_EXPOSURE_COMPENSATION,
                    ev.clamp(kotlin.math.round((value("exposure_compensation")?.getDouble("value") ?: 0.0) / evStep).toInt()))
            val iso = info.get(CameraCharacteristics.SENSOR_INFO_SENSITIVITY_RANGE)
            val exposure = info.get(CameraCharacteristics.SENSOR_INFO_EXPOSURE_TIME_RANGE)
            if (iso != null && exposure != null && info.get(CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES)
                    ?.contains(CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES_MANUAL_SENSOR) == true) {
                val automatic = value("iso") == null && value("exposure_us") == null
                builder.set(CaptureRequest.CONTROL_AE_MODE,
                    if (automatic) CaptureRequest.CONTROL_AE_MODE_ON else CaptureRequest.CONTROL_AE_MODE_OFF)
                builder.set(CaptureRequest.SENSOR_SENSITIVITY, if (automatic) null else iso.clamp(
                    value("iso")?.getInt("value") ?: lastResult?.get(CaptureResult.SENSOR_SENSITIVITY) ?: iso.lower))
                builder.set(CaptureRequest.SENSOR_EXPOSURE_TIME, if (automatic) null else exposure.clamp(
                    value("exposure_us")?.getLong("value")?.times(1000)
                        ?: lastResult?.get(CaptureResult.SENSOR_EXPOSURE_TIME) ?: 1_000_000_000L / 60))
            }
            val minFocus = info.get(CameraCharacteristics.LENS_INFO_MINIMUM_FOCUS_DISTANCE) ?: 0f
            val afModes = info.get(CameraCharacteristics.CONTROL_AF_AVAILABLE_MODES) ?: intArrayOf()
            if (minFocus > 0 && CaptureRequest.CONTROL_AF_MODE_OFF in afModes &&
                CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_VIDEO in afModes) {
                val automatic = value("focus") == null
                builder.set(CaptureRequest.CONTROL_AF_MODE,
                    if (automatic) CaptureRequest.CONTROL_AF_MODE_CONTINUOUS_VIDEO else CaptureRequest.CONTROL_AF_MODE_OFF)
                builder.set(CaptureRequest.LENS_FOCUS_DISTANCE, if (automatic) null else
                    (value("focus")?.getDouble("value")?.toFloat()
                        ?: lastResult?.get(CaptureResult.LENS_FOCUS_DISTANCE) ?: 0f).coerceIn(0f, minFocus))
            }
            if (Build.VERSION.SDK_INT >= 36) whiteBalance?.let { whiteBalance ->
                val temperature = value("white_balance_temperature")?.getInt("value")
                val tint = value(WHITE_BALANCE_TINT)?.getInt("value")
                val manual = temperature != null || tint != null
                builder.set(CaptureRequest.CONTROL_AWB_MODE,
                    if (manual) CaptureRequest.CONTROL_AWB_MODE_OFF else CaptureRequest.CONTROL_AWB_MODE_AUTO)
                builder.set(CaptureRequest.COLOR_CORRECTION_MODE,
                    if (manual) CaptureRequest.COLOR_CORRECTION_MODE_CCT else CaptureRequest.COLOR_CORRECTION_MODE_FAST)
                val measuredTemperature = lastResult?.get(CaptureResult.COLOR_CORRECTION_COLOR_TEMPERATURE)
                builder.set(CaptureRequest.COLOR_CORRECTION_COLOR_TEMPERATURE,
                    (temperature ?: measuredTemperature ?: 5000).takeIf { manual }?.let(whiteBalance.temperature::clamp))
                if (whiteBalance.supportsTint)
                    builder.set(CaptureRequest.COLOR_CORRECTION_COLOR_TINT,
                        (tint ?: lastResult?.get(CaptureResult.COLOR_CORRECTION_COLOR_TINT))
                            .takeIf { manual }?.let(cameraTintRange::clamp))
            }
            if (whiteBalanceOffsets) applyWhiteBalanceOffsets(builder,
                value(WHITE_BALANCE_OFFSET)?.getInt("value"), value(WHITE_BALANCE_TINT)?.getInt("value"))
        }
        capture.setRepeatingRequest(builder.build(), captureResults, handler)
    }

    private fun applyWhiteBalanceOffsets(builder: CaptureRequest.Builder, temperature: Int?, tint: Int?) {
        val manual = temperature != null || tint != null
        val colors = automaticColors.takeIf { manual }
        waitingForWhiteBalance = manual && colors == null
        builder.set(CaptureRequest.CONTROL_AWB_MODE,
            if (colors == null) CaptureRequest.CONTROL_AWB_MODE_AUTO else CaptureRequest.CONTROL_AWB_MODE_OFF)
        builder.set(CaptureRequest.COLOR_CORRECTION_MODE,
            if (colors == null) CaptureRequest.COLOR_CORRECTION_MODE_FAST else CaptureRequest.COLOR_CORRECTION_MODE_TRANSFORM_MATRIX)
        builder.set(CaptureRequest.COLOR_CORRECTION_GAINS, colors?.first?.let { gains ->
            val warmth = cameraTintRange.clamp(temperature ?: 0) / 100f
            val green = cameraTintRange.clamp(tint ?: 0) / 100f
            fun adjust(gain: Float, offset: Float) = (gain * (1f + offset)).coerceIn(1f, maxOf(3f, gain))
            RggbChannelVector(adjust(gains.red, warmth), adjust(gains.greenEven, green),
                adjust(gains.greenOdd, green), adjust(gains.blue, -warmth))
        })
        builder.set(CaptureRequest.COLOR_CORRECTION_TRANSFORM, colors?.second)
    }

    @SuppressLint("MissingPermission")
    private fun open() {
        val manager = context.getSystemService(CameraManager::class.java)
        val cameraId = config.getString("camera_id")
        val characteristics = manager.getCameraCharacteristics(cameraId)
        this.characteristics = characteristics
        whiteBalance = cameraWhiteBalance(characteristics)
        whiteBalanceOffsets = whiteBalance == null && supportsWhiteBalanceOffsets(characteristics)
        val sizes = cameraRecordingSizes(characteristics)
        val byArea: (Size) -> Long = { it.width.toLong() * it.height.toLong() }
        val resolution = config.optJSONArray("resolution")
        size = if (resolution != null) {
            val selected = Size(resolution.getInt(0), resolution.getInt(1))
            check(selected in sizes) { "The camera does not support the selected resolution" }
            selected
        } else sizes.filter { it.width <= 1920 && it.height <= 1080 }.maxByOrNull(byArea)
            ?: sizes.minByOrNull(byArea) ?: error("The camera has no video recording formats")
        val requestedRate = (config.getDouble("fps_numerator") / config.getDouble("fps_denominator"))
            .toInt().coerceAtLeast(1)
        val ranges = characteristics.get(CameraCharacteristics.CONTROL_AE_AVAILABLE_TARGET_FPS_RANGES).orEmpty()
        val range = ranges.minWithOrNull(compareBy({ kotlin.math.abs(it.upper - requestedRate) }, { it.upper - it.lower }))
        val video = if (previewOnly) null else MediaRecorder(context).also { video ->
            recorder = video
            video.setOnErrorListener { _, what, extra ->
                finish("Camera recording failed ($what, $extra)")
            }
            video.setVideoSource(MediaRecorder.VideoSource.SURFACE)
            video.setOutputFormat(MediaRecorder.OutputFormat.MPEG_4)
            video.setVideoEncoder(MediaRecorder.VideoEncoder.H264)
            video.setVideoSize(size.width, size.height)
            video.setVideoFrameRate(range?.upper ?: requestedRate)
            video.setVideoEncodingBitRate(config.getInt("bitrate"))
            video.setOrientationHint(cameraOrientation())
            video.setOutputFile(config.getString("path"))
            video.prepare()
        }
        val surface = video?.surface
        val itemId = config.optString("item_id").takeIf { !config.isNull("item_id") }
        manager.openCamera(cameraId, object : CameraDevice.StateCallback() {
            override fun onOpened(device: CameraDevice) {
                opening = false
                if (finished) { device.close(); return }
                camera = device
                attempt {
                    val previewSizes = characteristics.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP)
                        ?.getOutputSizes(ImageFormat.PRIVATE).orEmpty()
                    val previewSize = previewSizes.filter { previewOnly || it.width <= 1920 && it.height <= 1080 }
                        .minWithOrNull(compareBy(
                            { kotlin.math.abs(it.width.toDouble() / it.height - size.width.toDouble() / size.height) },
                            { kotlin.math.abs(byArea(it) - byArea(size)) },
                        )) ?: previewSizes.minByOrNull(byArea) ?: size
                    this@CameraRecording.previewSize = previewSize
                    val liveSurface = NativeVideoRecordingPreview.openSurface(
                        id, previewSize.width, previewSize.height, size.width, size.height,
                        cameraOrientation(), itemId, ImageFormat.PRIVATE,
                    )
                    previewSurface = liveSurface
                    request = device.createCaptureRequest(if (previewOnly) CameraDevice.TEMPLATE_PREVIEW else CameraDevice.TEMPLATE_RECORD).apply {
                        if (surface != null) addTarget(surface)
                        addTarget(liveSurface)
                        if (range != null) set(CaptureRequest.CONTROL_AE_TARGET_FPS_RANGE, range)
                    }
                    device.createCaptureSession(SessionConfiguration(
                        SessionConfiguration.SESSION_REGULAR,
                        listOfNotNull(surface, liveSurface).map { OutputConfiguration(it) },
                        { task -> handler.post(task) }, object : CameraCaptureSession.StateCallback() {
                            override fun onConfigured(capture: CameraCaptureSession) {
                                if (finished) { capture.close(); return }
                                session = capture
                                attempt {
                                    submitRequest()
                                    video?.start()
                                    recordedAt = System.nanoTime()
                                    started = true
                                    publishReady(cameraOrientation())
                                }
                            }
                            override fun onConfigureFailed(capture: CameraCaptureSession) {
                                capture.close()
                                if (finished) return
                                finish("Could not configure the camera")
                            }
                        },
                    ))
                }
            }
            override fun onDisconnected(device: CameraDevice) {
                opening = false
                camera = device
                if (finished) { device.close(); return }
                finish("The camera was disconnected")
            }
            override fun onError(device: CameraDevice, error: Int) {
                opening = false
                camera = device
                if (finished) { device.close(); return }
                finish("Could not record video with the selected camera ($error)")
            }
            override fun onClosed(device: CameraDevice) {
                if (finished) deliverTerminal()
            }
        }, handler)
        opening = true
    }

    private fun releasePreviewSurface() {
        val surface = previewSurface ?: return
        previewSurface = null
        surface.release()
        NativeVideoRecordingPreview.closeSurface(id)
    }

    private fun attempt(operation: () -> Unit) {
        try { operation() }
        catch (error: Exception) { finish(error.message ?: error.javaClass.simpleName) }
    }

    private fun event(state: String): JSONObject {
        val event = JSONObject().put("id", id).put("event", state)
        if (::size.isInitialized) event.put("width", size.width).put("height", size.height)
        return event
    }

    private fun deliverTerminal() {
        releasePreviewSurface()
        thread.quitSafely()
        terminal?.let(deliver)
        terminal = null
    }

    private fun finish(error: String?) {
        if (finished) return
        finished = true
        terminal = runCatching {
            if (error != null) return@runCatching event("failed").put("error", error)
            if (previewOnly || !started) return@runCatching event("cancelled")
            recorder?.stop()
            MediaMetadataRetriever().use {
                it.setDataSource(config.getString("path"))
                val duration = it.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)?.toLongOrNull()
                    ?: kotlin.error("The camera recording has no duration")
                val rotation = it.extractMetadata(MediaMetadataRetriever.METADATA_KEY_VIDEO_ROTATION)?.toIntOrNull() ?: 0
                event("finished").put("duration_us", duration * 1000).put("rotation", rotation)
            }
        }.getOrElse { event("failed").put("error", it.message ?: it.javaClass.simpleName) }
        runCatching { session?.stopRepeating() }
        session?.close()
        val activeCamera = camera
        camera = null
        activeCamera?.close()
        recorder?.release()
        if (activeCamera == null && !opening) deliverTerminal()
    }
}
