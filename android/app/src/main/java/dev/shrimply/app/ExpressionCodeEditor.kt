package dev.shrimply.app

import android.content.ClipboardManager
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Rect
import android.os.Bundle
import android.text.Selection
import android.text.SpannableStringBuilder
import android.view.ActionMode
import android.view.GestureDetector
import android.view.InputDevice
import android.view.KeyEvent
import android.view.Menu
import android.view.MenuItem
import android.view.MotionEvent
import android.view.PointerIcon
import android.view.View
import android.view.ViewConfiguration
import android.view.accessibility.AccessibilityNodeInfo
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.text.InputType
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.viewinterop.AndroidView
import org.json.JSONObject
import java.nio.ByteBuffer

internal object NativeCodeEditor {
    external fun create(source: String, names: String): Long
    external fun close(id: Long)
    external fun copyToClipboard(id: Long, clipboard: ClipboardManager, cut: Boolean)
    external fun event(id: Long, event: String, first: Int, second: Int, flags: Int, text: String, time: Long): String
    external fun draw(id: Long, pixels: ByteBuffer, width: Int, height: Int, stride: Int, scale: Float, dark: Boolean)
}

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

private class CodeEditorView(context: Context, source: String, names: String) : View(context) {
    private val density = resources.displayMetrics.density
    private val touchSlop = ViewConfiguration.get(context).scaledTouchSlop / density
    private val keyboard = context.getSystemService(InputMethodManager::class.java)
    private val clipboard = context.getSystemService(ClipboardManager::class.java)
    private var id = NativeCodeEditor.create(source, names)
    private var textActions: ActionMode? = null
    private val caretBounds = Rect()
    private val longPress = GestureDetector(context, object : GestureDetector.SimpleOnGestureListener() {
        override fun onDown(event: MotionEvent) = true
        override fun onLongPress(event: MotionEvent) {
            if (!isEnabled || pointerMoved) return
            requestFocus()
            pointerMoved = true
            event("hold", (event.x / density).toBits(), (event.y / density).toBits())
            openTextActions()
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
    private var bitmap: Bitmap? = null
    private var pixels: ByteBuffer? = null
    private var firstTouchX = 0f
    private var firstTouchY = 0f
    private var firstTouchTime = 0L
    private var pointerMoved = false
    private var scrolling = false
    private var previousX = 0f
    private var previousY = 0f
    var edited: (String) -> Unit = {}
    var committed: () -> Unit = {}
    var dark = false
        set(value) {
            if (field != value) { field = value; invalidate() }
        }

    init {
        isFocusableInTouchMode = true
        isClickable = true
        importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_YES
    }

    fun release() {
        textActions?.finish()
        clearFocus()
        if (id == 0L) return
        NativeCodeEditor.close(id)
        id = 0L
        bitmap?.recycle()
        bitmap = null
        pixels = null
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

    private fun event(op: String, first: Int = 0, second: Int = 0, flags: Int = 0, value: String = "", time: Long = 0): Boolean {
        if (id == 0L) return false
        val result = JSONObject(NativeCodeEditor.event(id, op, first, second, flags, value, time))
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
        if (result.getBoolean("changed")) edited(text)
        invalidate()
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

    override fun onDraw(canvas: Canvas) {
        super.onDraw(canvas)
        if (id == 0L || width < 1 || height < 1) return
        if (bitmap?.width != width || bitmap?.height != height) {
            bitmap?.recycle()
            bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
            pixels = ByteBuffer.allocateDirect(checkNotNull(bitmap).rowBytes * height)
        }
        val image = checkNotNull(bitmap)
        val buffer = checkNotNull(pixels)
        NativeCodeEditor.draw(id, buffer, width, height, image.rowBytes, density, dark)
        buffer.rewind()
        image.copyPixelsFromBuffer(buffer)
        canvas.drawBitmap(image, 0f, 0f, null)
    }

    override fun onTouchEvent(event: MotionEvent): Boolean {
        if (!isEnabled) return false
        if (!event.isFromSource(InputDevice.SOURCE_MOUSE)) longPress.onTouchEvent(event)
        val x = event.x / density
        val y = event.y / density
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                textActions?.finish()
                parent.requestDisallowInterceptTouchEvent(true)
                firstTouchX = x
                firstTouchY = y
                firstTouchTime = event.eventTime
                previousX = x
                previousY = y
                pointerMoved = false
                scrolling = false
            }
            MotionEvent.ACTION_MOVE -> {
                if (!pointerMoved && kotlin.math.hypot(x - firstTouchX, y - firstTouchY) >= touchSlop) {
                    pointerMoved = true
                    scrolling = !event.isFromSource(InputDevice.SOURCE_MOUSE) &&
                        kotlin.math.abs(y - firstTouchY) > kotlin.math.abs(x - firstTouchX)
                    if (!scrolling) {
                        requestFocus()
                        event("press", firstTouchX.toBits(), firstTouchY.toBits(), time = firstTouchTime)
                    }
                }
                if (scrolling) {
                    if (!event("scroll", (previousX - x).toBits(), (previousY - y).toBits())) {
                        parent.requestDisallowInterceptTouchEvent(false)
                    }
                    previousX = x
                    previousY = y
                } else if (pointerMoved) {
                    event("drag", x.toBits(), y.toBits())
                }
            }
            MotionEvent.ACTION_UP -> {
                parent.requestDisallowInterceptTouchEvent(false)
                if (!pointerMoved) {
                    requestFocus()
                    val extend = (event.metaState and KeyEvent.META_SHIFT_ON) != 0
                    event("press", firstTouchX.toBits(), firstTouchY.toBits(), flags = if (extend) 1 else 0, time = firstTouchTime)
                    performClick()
                    keyboard.showSoftInput(this, 0)
                }
            }
            MotionEvent.ACTION_CANCEL -> parent.requestDisallowInterceptTouchEvent(false)
        }
        return true
    }

    override fun performClick(): Boolean { super.performClick(); return true }

    override fun onResolvePointerIcon(event: MotionEvent, pointerIndex: Int): PointerIcon? =
        if (isEnabled) PointerIcon.getSystemIcon(context, PointerIcon.TYPE_TEXT)
        else super.onResolvePointerIcon(event, pointerIndex)

    override fun onGenericMotionEvent(event: MotionEvent): Boolean {
        if (event.actionMasked != MotionEvent.ACTION_SCROLL) return super.onGenericMotionEvent(event)
        return event("scroll",
            (-event.getAxisValue(MotionEvent.AXIS_HSCROLL) * 24f).toBits(),
            (-event.getAxisValue(MotionEvent.AXIS_VSCROLL) * 24f).toBits())
    }

    override fun onKeyDown(keyCode: Int, key: KeyEvent): Boolean {
        if (!isEnabled) return false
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
        NativeCodeEditor.copyToClipboard(id, clipboard, cut)
        return event("query")
    }

    private fun paste(): Boolean {
        val value = clipboard.primaryClip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(context)
        if (value != null) event("paste", value = value.toString())
        return true
    }

    override fun onCheckIsTextEditor() = isEnabled

    override fun onCreateInputConnection(info: EditorInfo): BaseInputConnection? {
        if (!isEnabled) return null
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
