package dev.shrimply.nori

import android.app.NativeActivity
import android.content.res.Configuration
import android.graphics.Insets
import android.os.Build
import android.os.Bundle
import android.view.Choreographer
import android.view.WindowInsets
import android.window.BackEvent
import android.window.OnBackAnimationCallback
import android.window.OnBackInvokedCallback
import android.window.OnBackInvokedDispatcher
import dev.shrimply.app.NoriMotion
import dev.shrimply.app.applySystemBarsAppearance
import dev.shrimply.app.fontResources
import dev.shrimply.app.hexColor
import dev.shrimply.app.materialPalette
import dev.shrimply.app.touchSettings

class DemoActivity : NativeActivity() {
    companion object {
        init { System.loadLibrary("nori_demo") }
    }

    private external fun back()
    private external fun preview(progress: Float)
    private external fun themeChanged()

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        themeChanged()
    }

    private external fun frameReady(left: Int, top: Int, right: Int, bottom: Int, imeBottom: Int)

    // Retain the main looper's clock. postFrameCallback is thread-safe.
    private val clock = Choreographer.getInstance()
    private var safe = Insets.NONE
    private var imeBottom = 0
    private var imeVisible = false
    private val render = Choreographer.FrameCallback {
        frameReady(safe.left, safe.top, safe.right, safe.bottom, imeBottom)
    }

    val motion by lazy { NoriMotion(this) }

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        window.setDecorFitsSystemWindows(false)
        val callback = if (Build.VERSION.SDK_INT >= 34) {
            object : OnBackAnimationCallback {
                override fun onBackStarted(event: BackEvent) = preview(event.progress)
                override fun onBackProgressed(event: BackEvent) = preview(event.progress)
                override fun onBackCancelled() = preview(0f)
                override fun onBackInvoked() = back()
            }
        } else OnBackInvokedCallback { back() }
        fun registerBack() = onBackInvokedDispatcher.registerOnBackInvokedCallback(
            OnBackInvokedDispatcher.PRIORITY_DEFAULT, callback
        )
        registerBack()
        window.decorView.setOnApplyWindowInsetsListener { view, insets ->
            val visible = insets.isVisible(WindowInsets.Type.ime())
            val closed = imeVisible && !visible
            if (visible != imeVisible) {
                // The IME owns the predictive gesture until its dismissal commits.
                if (visible) onBackInvokedDispatcher.unregisterOnBackInvokedCallback(callback)
                else registerBack()
                imeVisible = visible
            }
            val next = insets.getInsets(
                WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout()
            )
            val keyboard = insets.getInsets(WindowInsets.Type.ime()).bottom
            if (next != safe || imeBottom != keyboard || closed) {
                imeBottom = keyboard
                safe = next
                insetsChanged(closed)
            }
            view.onApplyWindowInsets(insets)
        }
        window.decorView.requestApplyInsets()
    }

    private external fun insetsChanged(keyboardClosed: Boolean)

    fun requestFrame() = clock.postFrameCallback(render)

    override fun onDestroy() {
        clock.removeFrameCallback(render)
        super.onDestroy()
    }

    fun nori(action: String, data: String): String? = when (action) {
        "fonts" -> fontResources
        "accent" -> hexColor(android.R.color.system_accent1_500)
        "materialPalette" -> materialPalette()
        "dark" -> resources.configuration.isNightModeActive.toString()
        "touchSettings" -> touchSettings()
        "systemBars" -> {
            runOnUiThread { window.applySystemBarsAppearance(data != "light") }
            null
        }
        "close" -> {
            runOnUiThread { finish() }
            null
        }
        else -> error("Unknown Nori request $action")
    }
}
