package dev.shrimply.app

import android.text.Editable
import android.text.InputType
import android.text.Selection
import android.text.SpannableStringBuilder
import android.view.View
import android.view.ViewGroup
import android.view.ViewStructure
import android.view.autofill.AutofillManager
import android.view.autofill.AutofillValue
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputMethodManager
import android.widget.FrameLayout
import org.json.JSONArray
import org.json.JSONObject

// Non-drawing input endpoints on the NativeActivity. The NDK queue still
// delivers all pointer events to Nori, which also paints every pixel.
internal class NoriLogin(private val activity: NoriActivity, val session: Long) {
    private val ime = requireNotNull(activity.getSystemService(InputMethodManager::class.java))
    private val autofill = activity.getSystemService(AutofillManager::class.java)
    private var serial = 0L
    private var closed = false
    private val fields = listOf(
        Field(0, InputType.TYPE_TEXT_VARIATION_URI, null),
        Field(1, InputType.TYPE_TEXT_VARIATION_NORMAL, View.AUTOFILL_HINT_USERNAME),
        Field(2, InputType.TYPE_TEXT_VARIATION_PASSWORD, View.AUTOFILL_HINT_PASSWORD),
    )
    private var focused: Field? = null

    fun update(state: JSONObject) {
        // Never replay an older Rust frame over queued IME edits.
        if (state.getLong("serial") < serial) return
        val values = state.getJSONArray("fields")
        fields.forEachIndexed { i, field -> field.sync(values.getJSONObject(i)) }
        val next = fields.getOrNull(state.optInt("focus", -1))
        if (next === focused) return
        focused?.isFocusable = false
        focused = next
        if (next == null) {
            hideKeyboard()
        } else {
            next.isFocusableInTouchMode = true
            next.requestFocus()
            next.post { if (focused === next) showKeyboard() }
        }
    }

    fun showKeyboard() {
        focused?.let { ime.showSoftInput(it, 0) }
    }

    private fun hideKeyboard() {
        activity.window.insetsController?.hide(android.view.WindowInsets.Type.ime())
    }

    fun close(commit: Boolean = false) {
        closed = true
        if (commit) autofill?.commit() else autofill?.cancel()
        if (focused != null) hideKeyboard()
        focused = null
        fields.forEach { (it.parent as ViewGroup).removeView(it) }
    }

    private inner class Field(val index: Int, variation: Int, hint: String?) : View(activity) {
        private val type = InputType.TYPE_CLASS_TEXT or variation or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
        private var label = ""
        private val buffer = SpannableStringBuilder()
        private var connection: Connection? = null
        private var published: Triple<String, Int, Int>? = null

        init {
            importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO
            importantForAutofill = if (hint == null) IMPORTANT_FOR_AUTOFILL_NO else IMPORTANT_FOR_AUTOFILL_YES
            if (hint != null) setAutofillHints(hint)
            activity.addContentView(this, FrameLayout.LayoutParams(0, 0))
        }

        fun sync(state: JSONObject) {
            label = state.getString("hint")
            val bounds = state.getJSONArray("bounds")
            val params = layoutParams as FrameLayout.LayoutParams
            if (params.leftMargin != bounds.getInt(0) || params.topMargin != bounds.getInt(1) ||
                params.width != bounds.getInt(2) || params.height != bounds.getInt(3)) {
                params.leftMargin = bounds.getInt(0)
                params.topMargin = bounds.getInt(1)
                params.width = bounds.getInt(2)
                params.height = bounds.getInt(3)
                layoutParams = params
            }
            val text = state.getString("text")
            val selection = state.getJSONArray("selection")
            val start = text.offsetByCodePoints(0, selection.getInt(0))
            val end = text.offsetByCodePoints(0, selection.getInt(1))
            published = Triple(text, start, end)
            val changed = text != buffer.toString()
            if (!changed && start == Selection.getSelectionStart(buffer) && end == Selection.getSelectionEnd(buffer)) return
            BaseInputConnection.removeComposingSpans(buffer)
            if (changed) {
                buffer.replace(0, buffer.length, text)
                autofill?.notifyValueChanged(this)
            }
            Selection.setSelection(buffer, start, end)
            if (isFocused) {
                if (changed) ime.restartInput(this) else ime.updateSelection(this, start, end, -1, -1)
            }
        }

        override fun getAutofillType() = if (index == 0) AUTOFILL_TYPE_NONE else AUTOFILL_TYPE_TEXT
        override fun getAutofillValue(): AutofillValue = AutofillValue.forText(buffer.toString())

        override fun onProvideAutofillStructure(structure: ViewStructure, flags: Int) {
            super.onProvideAutofillStructure(structure, flags)
            structure.setClassName("android.widget.EditText")
            structure.setHint(label)
            structure.setInputType(type)
            structure.setDataIsSensitive(true)
        }

        override fun autofill(value: AutofillValue) {
            if (closed || index == 0 || !value.isText) return
            buffer.clearSpans()
            buffer.replace(0, buffer.length, value.textValue.toString())
            Selection.setSelection(buffer, buffer.length)
            publish()
            if (isFocused) ime.restartInput(this)
        }

        private fun publish(advance: Boolean = false, action: String? = null) {
            if (closed) return
            val text = buffer.toString()
            val start = Selection.getSelectionStart(buffer).coerceAtLeast(0)
            val end = Selection.getSelectionEnd(buffer).coerceAtLeast(0)
            if (isFocused) ime.updateSelection(this, start, end,
                BaseInputConnection.getComposingSpanStart(buffer), BaseInputConnection.getComposingSpanEnd(buffer))
            // A batch can end after an explicit command, before its Nori frame arrives.
            val state = Triple(text, start, end)
            if (!advance && action == null && state == published) return
            published = state
            val selection = JSONArray(listOf(text.codePointCount(0, start), text.codePointCount(0, end)))
            activity.loginEdit(JSONObject().put("session", session).put("serial", ++serial)
                .put("index", index).put("text", text).put("selection", selection)
                .put("advance", advance).put("action", action).toString())
            if (index != 0) autofill?.notifyValueChanged(this)
        }

        override fun onCheckIsTextEditor() = true

        override fun onCreateInputConnection(info: EditorInfo): InputConnection {
            info.inputType = type
            info.hintText = label
            info.imeOptions = EditorInfo.IME_FLAG_NO_EXTRACT_UI or EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING or
                if (index == fields.lastIndex) EditorInfo.IME_ACTION_DONE else EditorInfo.IME_ACTION_NEXT
            info.initialSelStart = Selection.getSelectionStart(buffer)
            info.initialSelEnd = Selection.getSelectionEnd(buffer)
            info.setInitialSurroundingText(buffer)
            return Connection().also { connection = it }
        }

        private inner class Connection : BaseInputConnection(this@Field, true) {
            private var depth = 0
            override fun getEditable(): Editable = buffer

            override fun closeConnection() {
                if (connection === this) connection = null
                super.closeConnection()
            }

            override fun beginBatchEdit(): Boolean {
                depth++
                return true
            }

            override fun endBatchEdit(): Boolean {
                if (depth > 0) depth--
                if (depth == 0 && connection === this && isFocused) publish()
                return depth > 0
            }

            override fun setSelection(start: Int, end: Int): Boolean {
                val result = super.setSelection(start, end)
                if (depth == 0 && connection === this && isFocused) publish()
                return result
            }

            override fun performContextMenuAction(id: Int): Boolean {
                if (connection !== this || !isFocused) return false
                val action = when (id) {
                    android.R.id.paste, android.R.id.pasteAsPlainText -> "Paste"
                    android.R.id.selectAll -> "SelectAll"
                    android.R.id.cut -> if (index != fields.lastIndex) "Cut" else return false
                    android.R.id.copy -> if (index != fields.lastIndex) "Copy" else return false
                    else -> return false
                }
                publish(action = action)
                return true
            }

            override fun performEditorAction(actionCode: Int): Boolean {
                if (connection !== this || !isFocused) return false
                publish(advance = true)
                return true
            }
        }
    }
}
