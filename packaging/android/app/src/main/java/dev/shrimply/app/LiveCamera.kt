package dev.shrimply.app

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.hardware.camera2.CameraCaptureSession
import android.hardware.camera2.CameraCharacteristics
import android.hardware.camera2.CameraDevice
import android.hardware.camera2.CameraManager
import android.hardware.camera2.params.OutputConfiguration
import android.hardware.camera2.params.SessionConfiguration
import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaCodecList
import android.media.MediaFormat
import android.media.MediaMuxer
import android.os.Bundle
import android.os.Handler
import android.os.HandlerThread
import android.util.Log
import android.view.Surface
import org.json.JSONArray
import java.io.File
import java.util.concurrent.Executor

// All camera, codec and muxer state lives on one handler thread. The camera
// feeds an encoder surface directly. Only encoded bytes cross the JNI bridge.
class LiveCamera(private val activity: NoriActivity, val token: Long, private val id: String) {
    private val thread = HandlerThread("LiveCamera").apply { start() }
    private val handler = Handler(thread.looper)
    private val executor = Executor { task -> handler.post(task) }
    private var closed = false
    private var camera: CameraDevice? = null
    private var session: CameraCaptureSession? = null
    private var surface: Surface? = null
    private var encoder: MediaCodec? = null
    private var output: MediaFormat? = null
    private var header = ByteArray(0)
    private var rotation = 0
    private var file: File? = null
    private var muxer: MediaMuxer? = null
    private var track = 0
    private var startUs = 0L
    private var lastUs = 0L

    companion object {
        fun devices(context: Context): JSONArray {
            val manager = requireNotNull(context.getSystemService(CameraManager::class.java))
            val list = JSONArray()
            for (id in manager.cameraIdList) {
                val facing = manager.getCameraCharacteristics(id).get(CameraCharacteristics.LENS_FACING)
                val name = when (facing) {
                    CameraCharacteristics.LENS_FACING_BACK -> "Back camera"
                    CameraCharacteristics.LENS_FACING_FRONT -> "Front camera"
                    else -> "External camera"
                }
                list.put(JSONArray().put(id).put("$name ($id)"))
            }
            return list
        }
    }

    private inline fun checked(action: () -> Unit) {
        if (closed) return
        try {
            action()
        } catch (e: Exception) {
            fail(e.message ?: e.toString())
        }
    }

    private fun fail(reason: String) {
        if (closed) return
        release()
        activity.cameraEvent(token, "error:$reason", 0)
    }

    fun close() { handler.post { release() } }

    private fun release() {
        if (closed) return
        closed = true
        session?.close()
        camera?.close()
        runCatching { encoder?.release() }
        surface?.release()
        runCatching { muxer?.release() }
        file?.delete()
        thread.quitSafely()
    }

    fun open() {
        handler.post {
            checked {
                check(activity.checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) {
                    "Camera permission was denied"
                }
                val manager = requireNotNull(activity.getSystemService(CameraManager::class.java))
                val properties = manager.getCameraCharacteristics(id)
                val angle = properties.get(CameraCharacteristics.SENSOR_ORIENTATION) ?: 0
                val front = properties.get(CameraCharacteristics.LENS_FACING) == CameraCharacteristics.LENS_FACING_FRONT
                val display = (activity.display?.rotation ?: 0) * 90
                rotation = (angle + (if (front) display else -display) + 360) % 360
                val sizes = requireNotNull(properties.get(CameraCharacteristics.SCALER_STREAM_CONFIGURATION_MAP))
                    .getOutputSizes(MediaCodec::class.java)
                val size = requireNotNull(sizes.filter { it.width <= 1280 && it.height <= 720 }
                    .maxByOrNull { it.width * it.height }) { "No compatible video capture size" }
                val mime = MediaFormat.MIMETYPE_VIDEO_AVC
                val format = MediaFormat.createVideoFormat(mime, size.width, size.height).apply {
                    setInteger(MediaFormat.KEY_COLOR_FORMAT, MediaCodecInfo.CodecCapabilities.COLOR_FormatSurface)
                    setInteger(MediaFormat.KEY_FRAME_RATE, 30)
                    setInteger(MediaFormat.KEY_BIT_RATE, 4_000_000)
                    setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, 1)
                    setInteger(MediaFormat.KEY_MAX_B_FRAMES, 0)
                }
                val codec = MediaCodecList(MediaCodecList.REGULAR_CODECS).codecInfos.firstOrNull {
                    it.isEncoder && it.isHardwareAccelerated && mime in it.supportedTypes &&
                        it.getCapabilitiesForType(mime).isFormatSupported(format)
                } ?: error("No hardware AVC camera encoder available")
                val enc = MediaCodec.createByCodecName(codec.name)
                encoder = enc
                enc.setCallback(callback, handler)
                enc.configure(format, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
                surface = enc.createInputSurface()
                enc.start()
                Log.i("LiveCamera", "Using ${codec.name} for $size, rotation $rotation")
                manager.openCamera(id, executor, object : CameraDevice.StateCallback() {
                    override fun onOpened(device: CameraDevice) {
                        if (closed) { device.close(); return }
                        camera = device
                        checked { configure(device, requireNotNull(surface)) }
                    }
                    override fun onDisconnected(device: CameraDevice) {
                        device.close()
                        fail("Camera disconnected")
                    }
                    override fun onError(device: CameraDevice, error: Int) {
                        device.close()
                        fail("Camera error $error")
                    }
                })
            }
        }
    }

    private fun configure(device: CameraDevice, input: Surface) {
        val request = device.createCaptureRequest(CameraDevice.TEMPLATE_RECORD).apply { addTarget(input) }.build()
        val callbacks = object : CameraCaptureSession.StateCallback() {
            override fun onConfigured(active: CameraCaptureSession) {
                if (closed) { active.close(); return }
                session = active
                checked { active.setRepeatingRequest(request, null, handler) }
            }
            override fun onConfigureFailed(active: CameraCaptureSession) = fail("Camera configuration failed")
        }
        device.createCaptureSession(SessionConfiguration(SessionConfiguration.SESSION_REGULAR,
            listOf(OutputConfiguration(input)), executor, callbacks))
    }

    private fun requestKeyframe() {
        encoder?.setParameters(Bundle().apply { putInt(MediaCodec.PARAMETER_KEY_REQUEST_SYNC_FRAME, 0) })
    }

    fun record(destination: File) {
        handler.post {
            checked {
                check(file == null && !destination.exists()) { "Recording destination already in use" }
                file = destination
                requestKeyframe()
            }
        }
    }

    fun finish() {
        handler.post {
            checked {
                val writer = requireNotNull(muxer) { "No camera frames recorded" }
                writer.stop()
                writer.release()
                muxer = null
                file = null
                activity.cameraEvent(token, "finished", lastUs - startUs + 1_000_000L / 30)
            }
        }
    }

    private val callback = object : MediaCodec.Callback() {
        override fun onInputBufferAvailable(codec: MediaCodec, index: Int) = Unit
        override fun onError(codec: MediaCodec, error: MediaCodec.CodecException) = fail(error.diagnosticInfo)
        override fun onOutputFormatChanged(codec: MediaCodec, format: MediaFormat) = checked {
            output = format
            header = listOf("csd-0", "csd-1").mapNotNull { format.getByteBuffer(it)?.duplicate() }
                .fold(ByteArray(0)) { bytes, buffer -> bytes + ByteArray(buffer.remaining()).also { buffer.get(it) } }
            val width = format.getInteger(MediaFormat.KEY_WIDTH)
            val height = format.getInteger(MediaFormat.KEY_HEIGHT)
            activity.cameraEvent(token, "ready", (width.toLong() shl 32) or height.toLong())
        }

        override fun onOutputBufferAvailable(codec: MediaCodec, index: Int, info: MediaCodec.BufferInfo) {
            checked {
                try {
                    if (info.size == 0 || info.flags and MediaCodec.BUFFER_FLAG_CODEC_CONFIG != 0) return@checked
                    val buffer = requireNotNull(codec.getOutputBuffer(index))
                    val key = info.flags and MediaCodec.BUFFER_FLAG_KEY_FRAME != 0
                    val ptsUs = info.presentationTimeUs
                    val prefix = if (key) header.size else 0
                    val bytes = ByteArray(prefix + info.size)
                    if (key) header.copyInto(bytes)
                    buffer.duplicate().get(bytes, prefix, info.size)
                    if (activity.cameraPacket(token, ptsUs, rotation, key, bytes)) requestKeyframe()
                    val destination = file ?: return@checked
                    if (muxer == null) {
                        if (!key) return@checked
                        val writer = MediaMuxer(destination.path, MediaMuxer.OutputFormat.MUXER_OUTPUT_MPEG_4)
                        muxer = writer
                        track = writer.addTrack(requireNotNull(output))
                        writer.start()
                        startUs = ptsUs
                        activity.cameraEvent(token, "started", 0)
                    }
                    lastUs = ptsUs
                    info.presentationTimeUs = ptsUs - startUs
                    requireNotNull(muxer).writeSampleData(track, buffer, info)
                } finally {
                    codec.releaseOutputBuffer(index, false)
                }
            }
        }
    }
}
