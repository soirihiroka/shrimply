package dev.shrimply.app

import android.media.MediaCodecInfo
import android.media.MediaCodecList
import android.util.Size
import org.json.JSONArray

internal fun videoEncoders(mime: String, hardware: Boolean): Sequence<Pair<MediaCodecInfo, MediaCodecInfo.CodecCapabilities>> {
    val codecs = runCatching { MediaCodecList(MediaCodecList.ALL_CODECS).codecInfos }.getOrDefault(emptyArray())
    return codecs.asSequence().mapNotNull { codec ->
        val matches = if (hardware) codec.isHardwareAccelerated && !codec.isSoftwareOnly else codec.isSoftwareOnly
        if (!codec.isEncoder || !matches || codec.supportedTypes.none { it.equals(mime, ignoreCase = true) }) {
            return@mapNotNull null
        }
        val capabilities = runCatching { codec.getCapabilitiesForType(mime) }.getOrNull() ?: return@mapNotNull null
        codec to capabilities
    }
}

internal fun streamingHardwareEncoders(): JSONArray = JSONArray().apply {
    for ((mime, format) in listOf("video/hevc" to "hevc", "video/avc" to "h264")) {
        for ((codec, caps) in videoEncoders(mime, hardware = true)) {
            if (caps.encoderCapabilities?.isBitrateModeSupported(MediaCodecInfo.EncoderCapabilities.BITRATE_MODE_CBR) != true) continue
            val formats = caps.colorFormats
            val nv12 = MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420SemiPlanar in formats
            if (nv12 || MediaCodecInfo.CodecCapabilities.COLOR_FormatYUV420Planar in formats) {
                put(JSONArray(listOf(format, codec.name, nv12)))
            }
        }
    }
}

internal data class SurfaceEncoder(
    val name: String,
    val width: Int,
    val height: Int,
    val bitrate: android.util.Range<Int>,
)

internal class ScreenEncoders(mime: String) {
    private val candidates = videoEncoders(mime, hardware = true).mapNotNull { (codec, caps) ->
        if (MediaCodecInfo.CodecCapabilities.COLOR_FormatSurface !in caps.colorFormats) null
        else caps.videoCapabilities?.let { codec.name to it }
    }.toList()

    fun select(size: Size, fps: Double): SurfaceEncoder? = candidates.firstNotNullOfOrNull { (name, video) ->
        val width = align(size.width, video.widthAlignment)
        val height = align(size.height, video.heightAlignment)
        if (video.areSizeAndRateSupported(width, height, fps)) {
            SurfaceEncoder(name, width, height, video.bitrateRange)
        } else null
    }

    private fun align(value: Int, multiple: Int): Int = (value + multiple - 1) / multiple * multiple
}
