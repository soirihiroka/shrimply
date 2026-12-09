package dev.shrimply.app

import android.animation.ValueAnimator
import android.content.ClipboardManager
import android.content.Context
import android.graphics.Rect
import android.graphics.SurfaceTexture
import android.os.Bundle
import android.text.Selection
import android.text.SpannableStringBuilder
import android.view.ActionMode
import android.view.GestureDetector
import android.view.KeyEvent
import android.view.Menu
import android.view.MenuItem
import android.view.MotionEvent
import android.view.PointerIcon
import android.view.Surface
import android.view.TextureView
import android.view.View
import android.view.accessibility.AccessibilityNodeInfo
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.text.InputType
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.viewinterop.AndroidView
import org.json.JSONObject
import java.util.concurrent.Executors

internal object NativeCodeEditor {
    external fun create(source: String, names: String): Long
    external fun close(id: Long)
    external fun copyToClipboard(id: Long, clipboard: ClipboardManager, cut: Boolean)
    external fun event(id: Long, json: String): String
    external fun attachSurface(id: Long, surface: Surface)
    external fun hideSurface(id: Long)
    external fun detachSurface(id: Long): Long
    external fun retireSurface(handle: Long)
    external fun draw(id: Long, width: Int, height: Int, scale: Float, dark: Boolean, animate: Boolean): Boolean
}

private val expressionSurfaceRetirement = Executors.newSingleThreadExecutor()

@Composable
internal fun ExpressionCodeEditor(
    source: String,
    names: String,
    title: String,
    enabled: Boolean,
    dark: Boolean,
    modifier: Modifier,
    edited: (String) -> Unit,
    committed: () -> Unit,
) {
    AndroidView(
        modifier = modifier,
        factory = { context -> CodeEditorView(context, source, names) },
        onRelease = { it.release() },
        update = { view ->
            view.isEnabled = enabled
            view.contentDescription = title
            view.dark = dark
            view.edited = edited
            view.committed = committed
            view.synchronize(source, names)
        },
    )
}

private class CodeEditorView(context: Context, source: String, names: String) :
    TextureView(context), TextureView.SurfaceTextureListener {
    private val density = resources.displayMetrics.density
    private val keyboard = context.getSystemService(InputMethodManager::class.java)
    private val clipboard = context.getSystemService(ClipboardManager::class.java)
    private var id = NativeCodeEditor.create(source, names)
    private var textActions: ActionMode? = null
    private val caretBounds = Rect()
    private val longPress = GestureDetector(context, object : GestureDetector.SimpleOnGestureListener() {
        override fun onDown(event: MotionEvent) = true
        override fun onLongPress(event: MotionEvent) {
            if (isEnabled && event("pointer_long_press", pointer = pointer(event))) {
                requestFocus()
                openTextActions()
            }
        }
    })
    private var names = names
    private var text = source
    private var externalSource = source
    private var start = 0
    private var end = 0
    private var anchor = 0
    private var caret = 0
    private var markedStart = -1
    private var markedEnd = -1
    private var nativeSurface: Surface? = null
    private var surfaceWidth = 0
    private var surfaceHeight = 0
    private var visible = false
    private var released = false
    private var dirty = true
    private var framePosted = false
    private val frame: Runnable = Runnable {
        framePosted = false
        if (!released && visible && nativeSurface != null) {
            val state = JSONObject(NativeCodeEditor.event(id, "{\"op\":\"frame\"}"))
            check(state.isNull("surface_error")) { state.getString("surface_error") }
            if (state.optBoolean("selection")) event("query")
            if (dirty || state.optBoolean("redraw")) {
                dirty = false
                if (NativeCodeEditor.draw(id, surfaceWidth, surfaceHeight, density, dark, ValueAnimator.areAnimatorsEnabled())) {
                    scheduleFrame()
                }
            }
            if (state.optBoolean("pending")) scheduleFrame()
        }
    }
    var edited: (String) -> Unit = {}
    var committed: () -> Unit = {}
    var dark = false
        set(value) {
            if (field != value) { field = value; redraw() }
        }

    init {
        isFocusableInTouchMode = true
        isClickable = true
        importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_YES
        surfaceTextureListener = this
    }

    fun release() {
        textActions?.finish()
        clearFocus()
        released = true
        removeCallbacks(frame)
        framePosted = false
        if (nativeSurface == null) closeEditor()
    }

    override fun onDetachedFromWindow() {
        removeCallbacks(frame)
        framePosted = false
        super.onDetachedFromWindow()
    }

    private fun scheduleFrame() {
        if (!released && visible && nativeSurface != null && !framePosted) {
            framePosted = true
            postOnAnimation(frame)
        }
    }

    private fun redraw() {
        dirty = true
        scheduleFrame()
    }

    fun synchronize(source: String, names: String) {
        if (this.names != names) {
            this.names = names
            event("names", value = names)
        }
        if (externalSource != source) {
            externalSource = source
            event("sync", value = source)
        }
    }

    private fun event(op: String, first: Int = 0, second: Int = 0, flags: Int = 0, value: String = "", pointer: JSONObject? = null, key: JSONObject? = null): Boolean {
        if (released || id == 0L) return false
        val input = JSONObject().put("op", op).put("first", first).put("second", second)
            .put("flags", flags).put("text", value)
        if (pointer != null) input.put("pointer", pointer)
        if (key != null) input.put("key", key)
        val result = JSONObject(NativeCodeEditor.event(id, input.toString()))
        if (key != null && !result.optBoolean("handled")) return false
        text = result.getString("text")
        start = result.getInt("start")
        end = result.getInt("end")
        anchor = result.getInt("anchor")
        caret = result.getInt("caret")
        markedStart = result.getInt("marked_start")
        markedEnd = result.getInt("marked_end")
        val x = (result.getDouble("x") * density).toInt()
        val y = (result.getDouble("y") * density).toInt()
        caretBounds.set(x, y, x + 2, y + (result.getDouble("height") * density).toInt())
        if (hasFocus()) keyboard.updateSelection(this, anchor, caret, markedStart, markedEnd)
        textActions?.invalidateContentRect()
        if (result.getBoolean("changed")) {
            tooltipText = null
            edited(result.getString("source"))
        }
        redraw()
        return result.getBoolean("handled")
    }

    override fun onFocusChanged(focused: Boolean, direction: Int, previous: android.graphics.Rect?) {
        super.onFocusChanged(focused, direction, previous)
        event("focus", if (focused) 1 else 0)
        if (!focused) {
            textActions?.finish()
            committed()
        }
    }

    override fun onVisibilityAggregated(isVisible: Boolean) {
        super.onVisibilityAggregated(isVisible)
        visible = isVisible
        if (isVisible) {
            redraw()
        } else {
            removeCallbacks(frame)
            framePosted = false
            if (nativeSurface != null) NativeCodeEditor.hideSurface(id)
        }
    }

    override fun onSurfaceTextureAvailable(texture: SurfaceTexture, width: Int, height: Int) {
        if (released) return
        val surface = Surface(texture)
        nativeSurface = surface
        NativeCodeEditor.attachSurface(id, surface)
        onSurfaceTextureSizeChanged(texture, width, height)
    }

    override fun onSurfaceTextureSizeChanged(texture: SurfaceTexture, width: Int, height: Int) {
        surfaceWidth = width
        surfaceHeight = height
        redraw()
    }

    override fun onSurfaceTextureDestroyed(texture: SurfaceTexture): Boolean {
        val surface = nativeSurface ?: return true
        val worker = NativeCodeEditor.detachSurface(id)
        nativeSurface = null
        if (released) closeEditor()
        // TextureView hands us the consumer. Keep both ends alive while the
        // worker releases its native swapchain, off the UI thread.
        expressionSurfaceRetirement.execute {
            NativeCodeEditor.retireSurface(worker)
            surface.release()
            texture.release()
        }
        return false
    }

    override fun onSurfaceTextureUpdated(texture: SurfaceTexture) = Unit

    private fun closeEditor() {
        if (id == 0L) return
        surfaceTextureListener = null
        NativeCodeEditor.close(id)
        id = 0L
    }

    private fun pointer(event: MotionEvent): JSONObject = JSONObject()
        .put("id", event.getPointerId(0))
        .put("x", (event.x / density).toDouble())
        .put("y", (event.y / density).toDouble())
        .put("touch", event.getToolType(0) == MotionEvent.TOOL_TYPE_FINGER)
        .put("time", event.eventTime)
        .put("shift", event.metaState and KeyEvent.META_SHIFT_ON != 0)
        .put("control", event.metaState and KeyEvent.META_CTRL_ON != 0)
        .put("alt", event.metaState and KeyEvent.META_ALT_ON != 0)
        .put("meta", event.metaState and KeyEvent.META_META_ON != 0)

    override fun onTouchEvent(event: MotionEvent): Boolean {
        if (released || !isEnabled) return false
        val pointer = pointer(event)
        val touch = pointer.getBoolean("touch")
        if (touch) longPress.onTouchEvent(event)
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                textActions?.finish()
                parent.requestDisallowInterceptTouchEvent(true)
                if (!touch) requestFocus()
                event("pointer_down", pointer = pointer)
            }
            MotionEvent.ACTION_MOVE -> {
                if (!event("pointer_move", pointer = pointer) && touch) {
                    parent.requestDisallowInterceptTouchEvent(false)
                }
            }
            MotionEvent.ACTION_UP -> {
                parent.requestDisallowInterceptTouchEvent(false)
                if (event("pointer_up", pointer = pointer)) {
                    requestFocus()
                    performClick()
                    keyboard.showSoftInput(this, 0)
                }
            }
            MotionEvent.ACTION_POINTER_DOWN, MotionEvent.ACTION_CANCEL -> {
                event("pointer_cancel", pointer = pointer)
                parent.requestDisallowInterceptTouchEvent(false)
            }
        }
        return true
    }

    override fun performClick(): Boolean { super.performClick(); return true }

    override fun onResolvePointerIcon(event: MotionEvent, pointerIndex: Int): PointerIcon? =
        if (isEnabled) PointerIcon.getSystemIcon(context, PointerIcon.TYPE_TEXT)
        else super.onResolvePointerIcon(event, pointerIndex)

    override fun onHoverEvent(event: MotionEvent): Boolean {
        if (released || id == 0L) return super.onHoverEvent(event)
        val input = if (event.actionMasked == MotionEvent.ACTION_HOVER_EXIT) {
            JSONObject().put("op", "hover_leave")
        } else {
            JSONObject().put("op", "hover").put("pointer", pointer(event))
        }
        val reply = JSONObject(NativeCodeEditor.event(id, input.toString()))
        if (reply.optBoolean("redraw")) redraw()
        val text = reply.opt("text") as? String
        if (text != tooltipText) {
            tooltipText = null
            if (text != null) tooltipText = text
        }
        return super.onHoverEvent(event)
    }

    override fun onGenericMotionEvent(event: MotionEvent): Boolean {
        if (event.actionMasked != MotionEvent.ACTION_SCROLL) return super.onGenericMotionEvent(event)
        val handled = event("scroll", pointer = JSONObject().put("id", 0)
            .put("x", (-event.getAxisValue(MotionEvent.AXIS_HSCROLL) * 24f).toDouble())
            .put("y", (-event.getAxisValue(MotionEvent.AXIS_VSCROLL) * 24f).toDouble()))
        if (handled) tooltipText = null
        return handled
    }

    override fun onKeyDown(keyCode: Int, key: KeyEvent): Boolean {
        if (!isEnabled) return false
        val character = key.getUnicodeChar(key.metaState and (KeyEvent.META_CTRL_MASK or KeyEvent.META_META_MASK).inv())
        val name = if (character > 0 && Character.isValidCodePoint(character)) String(Character.toChars(character))
            else KeyEvent.keyCodeToString(keyCode).removePrefix("KEYCODE_")
        val shortcut = JSONObject().put("key", name)
            .put("control", key.isCtrlPressed).put("shift", key.isShiftPressed)
            .put("alt", key.isAltPressed).put("meta", key.isMetaPressed)
        if (event("shortcut", key = shortcut)) return true
        if (key.isCtrlPressed) {
            when (keyCode) {
                KeyEvent.KEYCODE_C -> return copy(false)
                KeyEvent.KEYCODE_X -> return copy(true)
                KeyEvent.KEYCODE_V -> return paste()
            }
        }
        val op = when (keyCode) {
            KeyEvent.KEYCODE_DPAD_LEFT -> "left"
            KeyEvent.KEYCODE_DPAD_RIGHT -> "right"
            KeyEvent.KEYCODE_DPAD_UP -> "up"
            KeyEvent.KEYCODE_DPAD_DOWN -> "down"
            KeyEvent.KEYCODE_MOVE_HOME -> "home"
            KeyEvent.KEYCODE_MOVE_END -> "end"
            KeyEvent.KEYCODE_DEL -> "backspace"
            KeyEvent.KEYCODE_FORWARD_DEL -> "delete"
            KeyEvent.KEYCODE_ENTER -> "newline"
            KeyEvent.KEYCODE_TAB -> "tab"
            KeyEvent.KEYCODE_ESCAPE -> "dismiss"
            KeyEvent.KEYCODE_SPACE -> "complete".takeIf { key.isCtrlPressed }
            KeyEvent.KEYCODE_SLASH -> "comment".takeIf { key.isCtrlPressed }
            KeyEvent.KEYCODE_A -> "all".takeIf { key.isCtrlPressed }
            KeyEvent.KEYCODE_S -> "format".takeIf { key.isCtrlPressed && !key.isShiftPressed && !key.isAltPressed }
            KeyEvent.KEYCODE_Z -> when {
                key.isCtrlPressed -> if (key.isShiftPressed) "redo" else "undo"
                key.isAltPressed -> "toggle-wrap"
                else -> null
            }
            else -> null
        }
        if (op != null) {
            val flags = (if (key.isShiftPressed) 1 else 0) or (if (key.isCtrlPressed) 2 else 0)
            return event(op, flags = flags)
        }
        val codepoint = key.unicodeChar
        return if (codepoint > 0 && !Character.isISOControl(codepoint) && Character.isValidCodePoint(codepoint) && !key.isCtrlPressed) {
            event("type", value = String(Character.toChars(codepoint)))
        } else super.onKeyDown(keyCode, key)
    }

    private fun openTextActions() {
        textActions?.finish()
        textActions = startActionMode(object : ActionMode.Callback2() {
            override fun onCreateActionMode(mode: ActionMode, menu: Menu): Boolean {
                menu.add(0, android.R.id.cut, 0, android.R.string.cut)
                menu.add(0, android.R.id.copy, 1, android.R.string.copy)
                menu.add(0, android.R.id.paste, 2, android.R.string.paste)
                menu.add(0, android.R.id.selectAll, 3, android.R.string.selectAll)
                return true
            }

            override fun onPrepareActionMode(mode: ActionMode, menu: Menu): Boolean {
                menu.findItem(android.R.id.cut).isEnabled = start != end
                menu.findItem(android.R.id.copy).isEnabled = start != end
                return true
            }

            override fun onGetContentRect(mode: ActionMode, view: View, outRect: Rect) {
                outRect.set(caretBounds)
            }

            override fun onActionItemClicked(mode: ActionMode, item: MenuItem): Boolean {
                when (item.itemId) {
                    android.R.id.cut -> copy(true)
                    android.R.id.copy -> copy(false)
                    android.R.id.paste -> paste()
                    android.R.id.selectAll -> return event("all")
                    else -> return false
                }
                mode.finish()
                return true
            }

            override fun onDestroyActionMode(mode: ActionMode) {
                if (textActions === mode) textActions = null
            }
        }, ActionMode.TYPE_FLOATING)
    }

    private fun copy(cut: Boolean): Boolean {
        if (released) return false
        NativeCodeEditor.copyToClipboard(id, clipboard, cut)
        return event("query")
    }

    private fun paste(): Boolean {
        val value = clipboard.primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(context)
        if (value != null) event("paste", value = value.toString())
        return true
    }

    override fun onCheckIsTextEditor() = !released && isEnabled

    override fun onCreateInputConnection(info: EditorInfo): BaseInputConnection? {
        if (!onCheckIsTextEditor()) return null
        info.inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_MULTI_LINE or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
        info.imeOptions = EditorInfo.IME_FLAG_NO_EXTRACT_UI
        info.initialSelStart = anchor
        info.initialSelEnd = caret
        info.setInitialSurroundingText(text)
        return object : BaseInputConnection(this, true) {
            override fun getEditable() = SpannableStringBuilder(text).apply { Selection.setSelection(this, anchor, caret) }

            override fun setSelection(start: Int, end: Int) = event("selection", start, end)
            override fun commitText(text: CharSequence, newCursorPosition: Int) = event("commit", first = newCursorPosition, value = text.toString())
            override fun setComposingText(text: CharSequence, newCursorPosition: Int) = event("compose", first = newCursorPosition, value = text.toString())
            override fun setComposingRegion(start: Int, end: Int) = event("compose_region", start, end)
            override fun finishComposingText() = event("finish_compose")
            override fun deleteSurroundingText(beforeLength: Int, afterLength: Int): Boolean =
                event("delete_around", (start - beforeLength).coerceAtLeast(0), (end + afterLength).coerceAtMost(text.length))

            override fun deleteSurroundingTextInCodePoints(beforeLength: Int, afterLength: Int): Boolean {
                val first = text.offsetByCodePoints(start, -beforeLength.coerceAtMost(text.codePointCount(0, start)))
                val last = text.offsetByCodePoints(end, afterLength.coerceAtMost(text.codePointCount(end, text.length)))
                return event("delete_around", first, last)
            }

            override fun performContextMenuAction(id: Int): Boolean = when (id) {
                android.R.id.selectAll -> event("all")
                android.R.id.copy -> copy(false)
                android.R.id.cut -> copy(true)
                android.R.id.paste -> paste()
                else -> false
            }
        }
    }

    override fun onInitializeAccessibilityNodeInfo(info: AccessibilityNodeInfo) {
        super.onInitializeAccessibilityNodeInfo(info)
        info.className = "android.widget.EditText"
        info.text = text
        info.isEditable = isEnabled
        info.isMultiLine = true
        info.setTextSelection(start, end)
        info.addAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_SET_SELECTION)
        if (isEnabled) info.addAction(AccessibilityNodeInfo.AccessibilityAction.ACTION_SET_TEXT)
    }

    override fun performAccessibilityAction(action: Int, arguments: Bundle?): Boolean {
        if (!isEnabled) return super.performAccessibilityAction(action, arguments)
        return when (action) {
            AccessibilityNodeInfo.ACTION_SET_TEXT -> arguments?.getCharSequence(
                AccessibilityNodeInfo.ACTION_ARGUMENT_SET_TEXT_CHARSEQUENCE
            )?.let { event("replace", 0, text.length, value = it.toString()) } ?: false
            AccessibilityNodeInfo.ACTION_SET_SELECTION -> arguments?.let {
                event("selection", it.getInt(AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_START_INT),
                    it.getInt(AccessibilityNodeInfo.ACTION_ARGUMENT_SELECTION_END_INT))
            } ?: false
            else -> super.performAccessibilityAction(action, arguments)
        }
    }
}
