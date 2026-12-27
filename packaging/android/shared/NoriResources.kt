package dev.shrimply.app

import android.content.Context
import android.os.Build
import android.graphics.Paint
import android.graphics.Typeface
import android.graphics.fonts.SystemFonts
import android.graphics.text.TextRunShaper
import android.view.ViewConfiguration
import android.view.Window
import android.view.WindowInsetsController
import org.json.JSONArray
import org.json.JSONObject

internal fun Context.touchSettings(): String {
    val slop = ViewConfiguration.get(this).scaledTouchSlop / resources.displayMetrics.density
    return JSONArray(listOf(slop, ViewConfiguration.getTapTimeout(), ViewConfiguration.getLongPressTimeout())).toString()
}

internal val fontResources: String by lazy {
    val paint = Paint().apply { typeface = Typeface.SANS_SERIF }
    val sans = TextRunShaper.shapeTextRun("A", 0, 1, 0, 1, 0f, 0f, false, paint).getFont(0)
    val file = requireNotNull(sans.file)
    val directories = (SystemFonts.getAvailableFonts()
        .mapNotNull { it.file?.parent } + requireNotNull(file.parent)).distinct().sorted()
    JSONObject()
        .put("directories", JSONArray(directories))
        .put("sans_serif", JSONArray(listOf(file.absolutePath, sans.ttcIndex)))
        .toString()
}

internal fun Context.hexColor(id: Int) =
    String.format(java.util.Locale.ROOT, "#%06x", getColor(id) and 0xFFFFFF)

internal fun Context.materialPalette(): String? {
    if (Build.VERSION.SDK_INT < 34) return null
    fun scheme(ids: IntArray) = JSONArray(ids.map { hexColor(it) })
    val light = intArrayOf(
        android.R.color.system_surface_light,
        android.R.color.system_surface_bright_light,
        android.R.color.system_surface_container_highest_light,
        android.R.color.system_outline_light,
        android.R.color.system_surface_container_light,
        android.R.color.system_surface_container_low_light,
        android.R.color.system_on_surface_light,
        android.R.color.system_on_surface_variant_light,
        android.R.color.system_outline_variant_light,
        android.R.color.system_primary_light,
        android.R.color.system_on_primary_light,
        android.R.color.system_secondary_container_light,
        android.R.color.system_on_secondary_container_light,
        android.R.color.system_primary_container_light,
        android.R.color.system_on_primary_container_light,
        android.R.color.system_surface_container_high_light,
    )
    val dark = intArrayOf(
        android.R.color.system_surface_dark,
        android.R.color.system_surface_bright_dark,
        android.R.color.system_surface_container_highest_dark,
        android.R.color.system_outline_dark,
        android.R.color.system_surface_container_dark,
        android.R.color.system_surface_container_low_dark,
        android.R.color.system_on_surface_dark,
        android.R.color.system_on_surface_variant_dark,
        android.R.color.system_outline_variant_dark,
        android.R.color.system_primary_dark,
        android.R.color.system_on_primary_dark,
        android.R.color.system_secondary_container_dark,
        android.R.color.system_on_secondary_container_dark,
        android.R.color.system_primary_container_dark,
        android.R.color.system_on_primary_container_dark,
        android.R.color.system_surface_container_high_dark,
    )
    return JSONArray(listOf(scheme(light), scheme(dark))).toString()
}

internal fun Window.applySystemBarsAppearance(dark: Boolean) {
    var lightMask = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or
        WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
    var always = 0
    if (Build.VERSION.SDK_INT >= 35) {
        lightMask = lightMask or WindowInsetsController.APPEARANCE_LIGHT_CAPTION_BARS
        always = WindowInsetsController.APPEARANCE_TRANSPARENT_CAPTION_BAR_BACKGROUND
    }
    insetsController?.setSystemBarsAppearance(
        (if (dark) 0 else lightMask) or always,
        lightMask or always,
    )
}
