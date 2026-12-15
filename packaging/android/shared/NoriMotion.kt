package dev.shrimply.app

import android.content.Context
import android.view.MotionEvent
import android.view.VelocityTracker
import android.view.ViewConfiguration
import android.widget.OverScroller
import java.util.concurrent.TimeUnit
import kotlin.math.abs

// Called on Nori's event thread. The NDK queue owns the original events.
class NoriMotion internal constructor(private val context: Context) {
    private val tracker = VelocityTracker.obtain()
    private val scroller = OverScroller(context)
    private val density get() = context.resources.displayMetrics.density
    private var downTime = 0L

    fun sample(down: Boolean, up: Boolean, nanos: Long, y: Float): Float {
        val time = TimeUnit.NANOSECONDS.toMillis(nanos)
        if (down) {
            scroller.forceFinished(true)
            tracker.clear()
            downTime = time
        }
        val action = when {
            down -> MotionEvent.ACTION_DOWN
            up -> MotionEvent.ACTION_UP
            else -> MotionEvent.ACTION_MOVE
        }
        val event = MotionEvent.obtain(downTime, time, action, 0f, y, 0)
        tracker.addMovement(event)
        event.recycle()
        if (!up) return 0f
        val config = ViewConfiguration.get(context)
        tracker.computeCurrentVelocity(TimeUnit.SECONDS.toMillis(1).toInt(), config.scaledMaximumFlingVelocity.toFloat())
        val velocity = tracker.yVelocity
        return if (abs(velocity) > config.scaledMinimumFlingVelocity) velocity / density else 0f
    }

    fun fling() {
        // Nori owns the scroll bounds and transfers any overflow to EdgeEffect.
        scroller.fling(0, 0, 0, tracker.yVelocity.toInt(), 0, 0, Int.MIN_VALUE, Int.MAX_VALUE)
    }

    var delta = 0f
        private set
    val speed get() = scroller.currVelocity / density

    fun advance(): Boolean {
        val previous = scroller.currY
        if (!scroller.computeScrollOffset()) return false
        delta = (scroller.currY - previous) / density
        return true
    }
}
