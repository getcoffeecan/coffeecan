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

/** The app's colours, for one look in light or in dark. */
data class Palette(
    val background: Color, val surface: Color, val text: Color, val muted: Color, val faint: Color,
    val line: Color, val up: Color, val down: Color, val alert: Color,
    /** The one filled button, and what is written on it. */
    val accent: Color, val onAccent: Color,
)

private fun palette(dark: Boolean, background: Long, surface: Long, line: Long, text: Long, muted: Long, faint: Long, accent: Long, onAccent: Long) = Palette(
    background = Color(background), surface = Color(surface), text = Color(text), muted = Color(muted), faint = Color(faint), line = Color(line),
    up = Color(if (dark) 0xFF4ADE80 else 0xFF15803D), down = Color(if (dark) 0xFFFB923C else 0xFFC2410C), alert = Color(if (dark) 0xFFF87171 else 0xFFB91C1C),
    accent = Color(accent), onAccent = Color(onAccent),
)

/**
 * The look of the app: its paper, its ink, its accent and its type, as Look in Theme.swift (the same four, the same
 * colours). A look changes colour and type only, never where things are. Tin, after the tin in the logo, is where
 * everybody starts.
 */
enum class Look(val key: String, val title: String, val serif: Boolean, val light: Palette, val dark: Palette) {
    Tin("tin", "Tin", true,
        palette(false, 0xFFFAF6EE, 0xFFF1EADD, 0xFFE5DCCB, 0xFF24160C, 0xFF85786A, 0xFFBFB3A1, 0xFFF0A818, 0xFF24160C),
        palette(true, 0xFF15110D, 0xFF221C16, 0xFF322A21, 0xFFF5EEE2, 0xFF9E9284, 0xFF5F5549, 0xFFF0A818, 0xFF24160C)),
    Paper("paper", "Paper", false,
        palette(false, 0xFFFCFCFB, 0xFFF2F2F0, 0xFFE7E7E4, 0xFF111112, 0xFF85857F, 0xFFB9B9B3, 0xFF111112, 0xFFFCFCFB),
        palette(true, 0xFF0E0E0F, 0xFF1B1B1D, 0xFF29292C, 0xFFF3F3F2, 0xFF8E8E93, 0xFF55555A, 0xFFF3F3F2, 0xFF0E0E0F)),
    Ledger("ledger", "Ledger", true,
        palette(false, 0xFFF4F7F1, 0xFFE8EEE3, 0xFFD7E0D1, 0xFF14201A, 0xFF6F7D72, 0xFFAEB9AE, 0xFF1E5B40, 0xFFF4F7F1),
        palette(true, 0xFF0F1512, 0xFF19211C, 0xFF27322B, 0xFFEAF1EA, 0xFF8B998E, 0xFF4E5A51, 0xFF7FC8A0, 0xFF0F1512)),
    Slate("slate", "Slate", false,
        palette(false, 0xFFF6F8FA, 0xFFEBEEF2, 0xFFDCE1E7, 0xFF10151C, 0xFF6B7684, 0xFFAAB3BF, 0xFF3B5B7A, 0xFFFFFFFF),
        palette(true, 0xFF0D1117, 0xFF161B22, 0xFF242B35, 0xFFE6EDF3, 0xFF8B98A8, 0xFF4B5563, 0xFF8FB4D9, 0xFF0D1117));

    companion object {
        /** The look on screen. Kept with the appearance (preferences "display"). */
        var current by androidx.compose.runtime.mutableStateOf(Tin)
            private set

        private fun settings(context: android.content.Context) = context.getSharedPreferences("display", android.content.Context.MODE_PRIVATE)

        fun start(context: android.content.Context) {
            current = entries.firstOrNull { it.key == settings(context).getString("look", null) } ?: Tin
        }

        fun set(wanted: Look, context: android.content.Context) {
            current = wanted
            settings(context).edit().putString("look", wanted.key).apply()
        }

        /** Development only: shown this way for the run, and not saved. */
        fun show(key: String) {
            entries.firstOrNull { it.key == key }?.let { current = it }
        }
    }
}

/** The type of figures and titles (20 sp and over): the system's serif in a look that has one, else as everything else. */
val Display: androidx.compose.ui.text.font.FontFamily?
    get() = if (Look.current.serif) androidx.compose.ui.text.font.FontFamily.Serif else null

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
    @Composable @ReadOnlyComposable get() = if (Appearance.dark) Look.current.dark else Look.current.light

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

    /** Money to the cent, for what is checked against a statement (the import's screens). */
    fun cents(value: Double): String =
        NumberFormat.getNumberInstance().apply { minimumFractionDigits = 2; maximumFractionDigits = 2 }.format(value)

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
        color = if (enabled) Ink.onAccent else Ink.background,
        fontSize = 15.sp,
        fontWeight = FontWeight.SemiBold,
        modifier = Modifier
            .clip(RoundedCornerShape(50))
            .background(if (enabled) Ink.accent else Ink.faint)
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
