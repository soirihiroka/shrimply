package dev.shrimply.nori

import android.app.NativeActivity
import android.content.res.Configuration
import android.graphics.Insets
import android.os.Build
import android.os.Bundle
import android.view.Choreographer
import android.view.WindowInsets
import android.view.WindowInsetsAnimation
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
    private external fun preview(progress: Float, edge: Int, deltaY: Float, cancelled: Boolean)
    private external fun themeChanged()

    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        themeChanged()
    }

    private external fun frameReady(
        left: Int, top: Int, right: Int, bottom: Int, imeBottom: Int,
        scheduled: Boolean, keyboardClosed: Boolean
    )

    // Retain the main looper's clock. postFrameCallback is thread-safe.
    private val clock = Choreographer.getInstance()
    private var safe = Insets.NONE
    private var imeBottom = 0
    private var imeVisible = false
    private val render = Choreographer.FrameCallback {
        frameReady(safe.left, safe.top, safe.right, safe.bottom, imeBottom, true, false)
    }

    val motion by lazy { NoriMotion(this) }

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        window.setDecorFitsSystemWindows(false)
        val callback = if (Build.VERSION.SDK_INT >= 34) {
            object : OnBackAnimationCallback {
                private var startY = 0f
                override fun onBackStarted(event: BackEvent) {
                    startY = event.touchY
                    onBackProgressed(event)
                }
                override fun onBackProgressed(event: BackEvent) =
                    preview(event.progress, event.swipeEdge, event.touchY - startY, false)
                override fun onBackCancelled() = preview(0f, 0, 0f, true)
                override fun onBackInvoked() = back()
            }
        } else OnBackInvokedCallback { back() }
        fun registerBack() = onBackInvokedDispatcher.registerOnBackInvokedCallback(
            OnBackInvokedDispatcher.PRIORITY_DEFAULT, callback
        )
        registerBack()
        val decor = window.decorView
        val ime = WindowInsets.Type.ime()
        var animation: WindowInsetsAnimation? = null
        fun updateInsets(insets: WindowInsets) {
            val visible = insets.isVisible(ime)
            val closed = imeVisible && !visible && animation == null
            if (visible && !imeVisible) {
                onBackInvokedDispatcher.unregisterOnBackInvokedCallback(callback)
                imeVisible = true
            } else if (closed) {
                registerBack()
                imeVisible = false
            }
            val next = insets.getInsets(
                WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout()
            )
            val keyboard = insets.getInsets(ime).bottom
            if (next != safe || imeBottom != keyboard || closed) {
                imeBottom = keyboard
                safe = next
                frameReady(safe.left, safe.top, safe.right, safe.bottom, keyboard, false, closed)
            }
        }
        // Layout receives the end state before the first animated frame. Use
        // the actual insets while Android owns the predictive IME gesture.
        decor.setWindowInsetsAnimationCallback(object : WindowInsetsAnimation.Callback(
            WindowInsetsAnimation.Callback.DISPATCH_MODE_CONTINUE_ON_SUBTREE
        ) {
            override fun onPrepare(event: WindowInsetsAnimation) {
                if (event.typeMask and ime != 0) animation = event
            }

            override fun onProgress(
                insets: WindowInsets,
                running: MutableList<WindowInsetsAnimation>
            ): WindowInsets {
                if (animation != null) updateInsets(insets)
                return insets
            }

            override fun onEnd(event: WindowInsetsAnimation) {
                if (animation !== event) return
                animation = null
                decor.rootWindowInsets?.let(::updateInsets)
            }
        })
        decor.setOnApplyWindowInsetsListener { view, insets ->
            if (animation == null) updateInsets(insets)
            view.onApplyWindowInsets(insets)
        }
        decor.requestApplyInsets()
    }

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
        "ime" -> {
            runOnUiThread {
                val controller = window.insetsController ?: return@runOnUiThread
                if (data == "show") controller.show(WindowInsets.Type.ime())
                else controller.hide(WindowInsets.Type.ime())
            }
            null
        }
        "close" -> {
            runOnUiThread { finish() }
            null
        }
        else -> error("Unknown Nori request $action")
    }
}
