package dev.shrimply.app

import android.graphics.SurfaceTexture
import android.opengl.EGL14
import android.opengl.EGLConfig
import android.opengl.EGLExt
import android.opengl.EGLSurface
import android.opengl.GLES11Ext.GL_TEXTURE_EXTERNAL_OES
import android.opengl.GLES20
import android.os.Handler
import android.os.Looper
import android.util.Log
import android.view.Surface
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.util.concurrent.atomic.AtomicBoolean

/** Draws one MediaProjection texture to the encoder and, when enabled, the editor preview. */
internal class ScreenRecordingSurfaces(
    private val width: Int,
    private val height: Int,
    private val readablePreview: Boolean,
) : AutoCloseable {
    private val display = EGL14.eglGetDisplay(EGL14.EGL_DEFAULT_DISPLAY)
    private var config: EGLConfig? = null
    private var initialized = false
    private var context = EGL14.EGL_NO_CONTEXT
    private var encoder = EGL14.EGL_NO_SURFACE
    private var preview = EGL14.EGL_NO_SURFACE
    private var texture: SurfaceTexture? = null
    private var input: Surface? = null
    private val pending = AtomicBoolean(false)
    private var lastTimestamp = 0L
    private var previewShowing = false
    private val positions = ByteBuffer.allocateDirect(8 * Float.SIZE_BYTES)
        .order(ByteOrder.nativeOrder()).asFloatBuffer().apply {
            put(floatArrayOf(-1f, -1f, 1f, -1f, -1f, 1f, 1f, 1f))
            rewind()
        }
    private val transform = FloatArray(16)
    private var transformLocation = -1

    fun open(encoderSurface: Surface): Surface {
        requireEgl(display != EGL14.EGL_NO_DISPLAY && EGL14.eglInitialize(display, null, 0, null, 0))
        initialized = true
        val configs = arrayOfNulls<EGLConfig>(1)
        val count = IntArray(1)
        val attributes = intArrayOf(
            EGL14.EGL_SURFACE_TYPE, EGL14.EGL_WINDOW_BIT,
            EGL14.EGL_RENDERABLE_TYPE, EGL14.EGL_OPENGL_ES2_BIT,
            EGL14.EGL_RED_SIZE, 8, EGL14.EGL_GREEN_SIZE, 8, EGL14.EGL_BLUE_SIZE, 8,
            EGL14.EGL_ALPHA_SIZE, if (readablePreview) 8 else 0,
            EGLExt.EGL_RECORDABLE_ANDROID, EGL14.EGL_TRUE, EGL14.EGL_NONE,
        )
        requireEgl(EGL14.eglChooseConfig(display, attributes, 0, configs, 0, configs.size, count, 0))
        val config = checkNotNull(configs.first()) { "No EGL configuration for screen recording" }
        this.config = config
        context = EGL14.eglCreateContext(display, config, EGL14.EGL_NO_CONTEXT,
            intArrayOf(EGL14.EGL_CONTEXT_CLIENT_VERSION, 2, EGL14.EGL_NONE), 0)
        requireEgl(context != EGL14.EGL_NO_CONTEXT)
        val windowAttributes = intArrayOf(EGL14.EGL_NONE)
        encoder = EGL14.eglCreateWindowSurface(display, config, encoderSurface, windowAttributes, 0)
        requireEgl(encoder != EGL14.EGL_NO_SURFACE)
        makeCurrent(encoder)

        val textureNames = IntArray(1)
        GLES20.glGenTextures(1, textureNames, 0)
        GLES20.glBindTexture(GL_TEXTURE_EXTERNAL_OES, textureNames[0])
        GLES20.glTexParameteri(GL_TEXTURE_EXTERNAL_OES, GLES20.GL_TEXTURE_MIN_FILTER, GLES20.GL_LINEAR)
        GLES20.glTexParameteri(GL_TEXTURE_EXTERNAL_OES, GLES20.GL_TEXTURE_MAG_FILTER, GLES20.GL_LINEAR)
        GLES20.glTexParameteri(GL_TEXTURE_EXTERNAL_OES, GLES20.GL_TEXTURE_WRAP_S, GLES20.GL_CLAMP_TO_EDGE)
        GLES20.glTexParameteri(GL_TEXTURE_EXTERNAL_OES, GLES20.GL_TEXTURE_WRAP_T, GLES20.GL_CLAMP_TO_EDGE)
        val program = GLES20.glCreateProgram()
        GLES20.glAttachShader(program, compile(GLES20.GL_VERTEX_SHADER, """
            attribute vec2 position;
            uniform mat4 transform;
            varying vec2 uv;
            void main() {
                uv = (transform * vec4(position * 0.5 + 0.5, 0.0, 1.0)).xy;
                gl_Position = vec4(position, 0.0, 1.0);
            }
        """.trimIndent()))
        GLES20.glAttachShader(program, compile(GLES20.GL_FRAGMENT_SHADER, """
            #extension GL_OES_EGL_image_external : require
            precision mediump float;
            uniform samplerExternalOES frame;
            varying vec2 uv;
            void main() { gl_FragColor = texture2D(frame, uv); }
        """.trimIndent()))
        GLES20.glLinkProgram(program)
        val linked = IntArray(1)
        GLES20.glGetProgramiv(program, GLES20.GL_LINK_STATUS, linked, 0)
        check(linked[0] != 0) { GLES20.glGetProgramInfoLog(program) }
        GLES20.glUseProgram(program)
        val position = GLES20.glGetAttribLocation(program, "position")
        GLES20.glEnableVertexAttribArray(position)
        GLES20.glVertexAttribPointer(position, 2, GLES20.GL_FLOAT, false, 0, positions)
        transformLocation = GLES20.glGetUniformLocation(program, "transform")

        val source = SurfaceTexture(textureNames[0])
        texture = source
        source.setDefaultBufferSize(width, height)
        source.setOnFrameAvailableListener({ pending.set(true) }, Handler(Looper.getMainLooper()))
        return Surface(source).also { input = it }
    }

    fun attachPreview(surface: Surface) {
        preview = EGL14.eglCreateWindowSurface(display, checkNotNull(config), surface,
            intArrayOf(EGL14.EGL_NONE), 0)
        requireEgl(preview != EGL14.EGL_NO_SURFACE)
    }

    fun draw(showPreview: Boolean) {
        val source = checkNotNull(texture)
        var newFrame = false
        if (pending.getAndSet(false)) {
            makeCurrent(encoder)
            source.updateTexImage()
            source.getTransformMatrix(transform)
            if (source.timestamp > lastTimestamp) {
                lastTimestamp = source.timestamp
                drawTo(encoder)
                newFrame = true
            }
        }
        if (showPreview && preview != EGL14.EGL_NO_SURFACE && lastTimestamp > 0 && (newFrame || !previewShowing)) {
            try {
                drawTo(preview)
            } catch (error: IllegalStateException) {
                Log.w("ScreenRecording", "Could not draw the screen recording preview", error)
                makeCurrent(encoder)
                EGL14.eglDestroySurface(display, preview)
                preview = EGL14.EGL_NO_SURFACE
            }
        }
        previewShowing = showPreview
    }

    private fun drawTo(output: EGLSurface) {
        makeCurrent(output)
        GLES20.glViewport(0, 0, width, height)
        GLES20.glUniformMatrix4fv(transformLocation, 1, false, transform, 0)
        GLES20.glDrawArrays(GLES20.GL_TRIANGLE_STRIP, 0, 4)
        requireEgl(EGLExt.eglPresentationTimeANDROID(display, output, lastTimestamp))
        requireEgl(EGL14.eglSwapBuffers(display, output))
    }

    private fun makeCurrent(output: EGLSurface) {
        requireEgl(EGL14.eglMakeCurrent(display, output, output, context))
    }

    private fun compile(type: Int, code: String): Int {
        val shader = GLES20.glCreateShader(type)
        GLES20.glShaderSource(shader, code)
        GLES20.glCompileShader(shader)
        val compiled = IntArray(1)
        GLES20.glGetShaderiv(shader, GLES20.GL_COMPILE_STATUS, compiled, 0)
        check(compiled[0] != 0) { GLES20.glGetShaderInfoLog(shader) }
        return shader
    }

    private fun requireEgl(success: Boolean) {
        check(success) { "Screen recording EGL error ${EGL14.eglGetError().toString(16)}" }
    }

    override fun close() {
        texture?.setOnFrameAvailableListener(null)
        input?.release()
        texture?.release()
        if (!initialized) return
        initialized = false
        EGL14.eglMakeCurrent(display, EGL14.EGL_NO_SURFACE, EGL14.EGL_NO_SURFACE, EGL14.EGL_NO_CONTEXT)
        if (preview != EGL14.EGL_NO_SURFACE) EGL14.eglDestroySurface(display, preview)
        if (encoder != EGL14.EGL_NO_SURFACE) EGL14.eglDestroySurface(display, encoder)
        if (context != EGL14.EGL_NO_CONTEXT) EGL14.eglDestroyContext(display, context)
        EGL14.eglTerminate(display)
    }
}
