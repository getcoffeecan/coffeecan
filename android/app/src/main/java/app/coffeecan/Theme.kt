// The look of the app, as in the Mac and iPhone apps' Theme.swift: flat, one
// ground, one ink, no shadows.

package app.coffeecan

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.text.NumberFormat
import kotlin.math.roundToLong

/** The app's colours, light and dark. */
data class Palette(
    val background: Color, val surface: Color, val text: Color, val muted: Color, val faint: Color,
    val line: Color, val up: Color, val down: Color, val alert: Color,
)

private val Light = Palette(
    background = Color(0xFFFCFCFB), surface = Color(0xFFF2F2EF), text = Color(0xFF161616), muted = Color(0xFF85857F),
    faint = Color(0xFFB9B9B3), line = Color(0xFFE9E9E4), up = Color(0xFF15803D), down = Color(0xFFC2410C), alert = Color(0xFFB91C1C),
)
private val Dark = Palette(
    background = Color(0xFF0E0E0F), surface = Color(0xFF1C1C1E), text = Color(0xFFF5F5F4), muted = Color(0xFF8E8E93),
    faint = Color(0xFF55555A), line = Color(0xFF2A2A2D), up = Color(0xFF4ADE80), down = Color(0xFFFB923C), alert = Color(0xFFF87171),
)

/** Light, dark, or as the device is set (Settings > Display). Everything that differs between the two asks `dark`. */
object Appearance {
    val choices = listOf("light" to "Light", "dark" to "Dark", "auto" to "Auto")
    var choice by androidx.compose.runtime.mutableStateOf("auto")
        private set

    private fun settings(context: android.content.Context) = context.getSharedPreferences("display", android.content.Context.MODE_PRIVATE)

    fun start(context: android.content.Context) {
        choice = settings(context).getString("appearance", null)?.takeIf { saved -> choices.any { it.first == saved } } ?: "auto"
    }

    fun set(wanted: String, context: android.content.Context) {
        choice = wanted
        settings(context).edit().putString("appearance", wanted).apply()
    }

    /** Development only: shown this way for the run, and not saved. */
    fun show(wanted: String) {
        if (choices.any { it.first == wanted }) choice = wanted
    }

    val dark: Boolean
        @Composable @ReadOnlyComposable get() = when (choice) {
            "light" -> false
            "dark" -> true
            else -> isSystemInDarkTheme()
        }
}

val Ink: Palette
    @Composable @ReadOnlyComposable get() = if (Appearance.dark) Dark else Light

object Format {
    /** While set, amounts and quantities are written as dots; percentages stay. */
    var hidden by androidx.compose.runtime.mutableStateOf(false)
    const val dots = "•••"

    fun money(value: Double?): String =
        if (value == null) "–" else if (hidden) dots else NumberFormat.getIntegerInstance().format(value.roundToLong())

    fun signedMoney(value: Double?): String =
        if (value == null) "–" else if (hidden) dots else (if (value.roundToLong() > 0) "+" else "") + money(value)

    /** A price or a quantity: as many decimals as it has, up to `places`. */
    fun number(value: Double?, places: Int = 2): String =
        if (value == null) "–" else if (hidden) dots else NumberFormat.getNumberInstance().apply { maximumFractionDigits = places }.format(value)

    /** A price or a rate, which is nobody's secret: shown even while balances are hidden. */
    fun open(value: Double?, places: Int = 2): String =
        if (value == null) "–" else NumberFormat.getNumberInstance().apply { maximumFractionDigits = places }.format(value)

    /** An amount as it is typed: no grouping, cents only where there are any. */
    fun plain(value: Double): String =
        java.text.DecimalFormat(if (value == Math.floor(value)) "#,##0" else "#,##0.00", java.text.DecimalFormatSymbols(java.util.Locale.US)).format(value)

    /** An amount short enough for a chart's scale: 850, 1.25k, 45k, 1.3M. Empty while balances are hidden. */
    fun scale(value: Double): String = if (hidden) "" else openScale(value)

    /** The same for a price, which is nobody's secret: shown even while balances are hidden, with its decimals when small. */
    fun openScale(value: Double): String {
        fun short(divided: Double, unit: String): String =
            NumberFormat.getNumberInstance().apply { maximumFractionDigits = if (Math.abs(divided) < 10) 2 else if (Math.abs(divided) < 100) 1 else 0 }.format(divided) + unit
        val size = Math.abs(value)
        return if (size >= 1_000_000) short(value / 1_000_000, "M") else if (size >= 1_000) short(value / 1_000, "k")
        else NumberFormat.getNumberInstance().apply { maximumFractionDigits = 2 }.format(value)
    }

    fun percent(value: Double?): String =
        // Rounded first, so that what rounds to nothing has no sign: "0.0%", not "-0.0%".
        if (value == null) "" else (Math.round(value * 10) / 10.0).let { (if (it > 0) "+" else "") + String.format("%.1f%%", if (it == 0.0) 0.0 else it) }
}

/** A small uppercase label above a figure or a section. */
@Composable
fun Eyebrow(text: String, modifier: Modifier = Modifier, maxLines: Int = Int.MAX_VALUE) {
    Text(text.uppercase(), color = Ink.muted, fontSize = 11.sp, fontWeight = FontWeight.Medium, letterSpacing = 1.1.sp, modifier = modifier,
         maxLines = maxLines, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis)
}

@Composable
fun Hairline() {
    Box(Modifier.fillMaxWidth().height(1.dp).background(Ink.line))
}

/** The one filled button on a screen. */
@Composable
fun PrimaryButton(title: String, enabled: Boolean = true, action: () -> Unit) {
    Text(
        title,
        color = Ink.background,
        fontSize = 15.sp,
        fontWeight = FontWeight.SemiBold,
        modifier = Modifier
            .clip(RoundedCornerShape(50))
            .background(if (enabled) Ink.text else Ink.faint)
            .clickable(enabled = enabled, onClick = action)
            .padding(horizontal = 22.dp, vertical = 12.dp),
    )
}

/** A button that is only its words. */
@Composable
fun QuietButton(title: String, strong: Boolean = false, action: () -> Unit) {
    Text(
        title,
        color = if (strong) Ink.text else Ink.muted,
        fontSize = 14.sp,
        fontWeight = FontWeight.Medium,
        modifier = Modifier.clip(RoundedCornerShape(8.dp)).clickable(onClick = action).padding(horizontal = 10.dp, vertical = 8.dp),
    )
}
