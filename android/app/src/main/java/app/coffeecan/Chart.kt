// A line over time, as the other apps draw it: one stroke, no axes, and a
// finger along it reads off a day.

package app.coffeecan

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.time.LocalDate
import java.time.format.DateTimeFormatter
import java.util.Locale

/** One day of a chart. */
data class Point(val date: String, val value: Double)

val Ranges = listOf("1M", "3M", "1Y", "All")

/** The points of the range's last month, three months or year; all of them otherwise. */
fun List<Point>.inRange(range: String): List<Point> {
    val last = lastOrNull()?.let { runCatching { LocalDate.parse(it.date) }.getOrNull() } ?: return this
    val from = when (range) {
        "1M" -> last.minusMonths(1)
        "3M" -> last.minusMonths(3)
        "1Y" -> last.minusYears(1)
        else -> return this
    }.toString()
    return filter { it.date >= from }
}

private val Day = DateTimeFormatter.ofPattern("d MMM yyyy", Locale.getDefault())

/** "2026-12-01" as "1 Dec 2026". */
fun day(date: String?): String =
    if (date.isNullOrEmpty()) "" else runCatching { LocalDate.parse(date.take(10)).format(Day) }.getOrDefault(date)

/**
 * The line, with the figure it stands at above it and the ranges under it.
 * `figure` writes a value the way the page wants it read.
 */
@Composable
fun LineChart(points: List<Point>, range: String, pick: (String) -> Unit, loading: Boolean = false, scale: Boolean = false,
              mark: (Double) -> String = { Format.scale(it) }, figure: (Double) -> String = { Format.money(it) }) {
    val shown = points.inRange(range)
    var touched by remember(shown.size, range) { mutableStateOf<Int?>(null) }
    val at = shown.getOrNull(touched ?: (shown.size - 1))
    val ink = Ink.text
    val faint = Ink.faint
    Column {
        Row(verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Text(at?.takeIf { !loading }?.let { figure(it.value) } ?: " ", color = Ink.text, fontSize = 15.sp, fontWeight = FontWeight.Medium)
            Text(if (loading) "Reading the history" else day(at?.date), color = Ink.muted, fontSize = 13.sp)
        }
        Spacer(Modifier.height(14.dp))
        if (loading) {
            // The chart's place is kept while the history is read, so that the page does not jump when it arrives.
            Spacer(Modifier.fillMaxWidth().height(170.dp))
        } else if (shown.size < 2) {
            Text("The chart fills in as days go by.", color = Ink.muted, fontSize = 13.sp, modifier = Modifier.padding(vertical = 40.dp))
        } else {
            val low = shown.minOf { it.value }
            val high = shown.maxOf { it.value }
            val marks = if (scale) scaleMarks(low, high) else emptyList()
            val line = Ink.line
            Box(Modifier.fillMaxWidth().height(170.dp)) {
            // A quiet scale: a hairline and a short figure at each round amount in view.
            for (level in marks) {
                val down = 170.0 * (1 - (level - low) / ((high - low).takeIf { it > 0 } ?: 1.0))
                Text(mark(level), color = Ink.faint, fontSize = 10.sp, maxLines = 1,
                     modifier = Modifier.offset(y = (down - 14).dp))
            }
            Canvas(
                Modifier.fillMaxWidth().height(170.dp)
                    .pointerInput(shown.size) {
                        detectTapGestures(onPress = { place ->
                            touched = nearest(place.x, size.width.toFloat(), shown.size)
                            tryAwaitRelease()
                            touched = null
                        })
                    }
                    .pointerInput(shown.size) {
                        detectHorizontalDragGestures(
                            onDragEnd = { touched = null }, onDragCancel = { touched = null },
                        ) { change, _ -> touched = nearest(change.position.x, size.width.toFloat(), shown.size) }
                    },
            ) {
                val span = (high - low).takeIf { it > 0 } ?: 1.0
                val step = size.width / (shown.size - 1)
                for (level in marks) {
                    val y = (size.height * (1 - (level - low) / span)).toFloat()
                    drawLine(line, Offset(0f, y), Offset(size.width, y), strokeWidth = 1.dp.toPx())
                }
                fun place(index: Int) = Offset(index * step, (size.height * (1 - (shown[index].value - low) / span)).toFloat())
                val path = Path()
                shown.indices.forEach { i -> place(i).let { if (i == 0) path.moveTo(it.x, it.y) else path.lineTo(it.x, it.y) } }
                drawPath(path, ink, style = Stroke(width = 1.8.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round))
                touched?.let { i ->
                    val spot = place(i.coerceIn(0, shown.size - 1))
                    drawLine(faint, Offset(spot.x, 0f), Offset(spot.x, size.height), strokeWidth = 1.dp.toPx())
                    drawCircle(ink, radius = 4.dp.toPx(), center = spot)
                }
            }
            }
            DateMarks(shown.map { it.date })
        }
        Spacer(Modifier.height(12.dp))
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.Center) {
            for (name in Ranges) Pill(name, name == range) { pick(name) }
        }
    }
}

/**
 * A few days along the foot of a chart whose points stand evenly from the first day to the last: the first, the
 * middle and the last (Isaac, 2026-12-05: sparse, so that they do not distract). Written by how long the chart is:
 * "3 Dec" within about two months, "Dec 2026" within about three years, the year beyond.
 */
@Composable
fun DateMarks(dates: List<String>) {
    if (dates.size < 2) return
    val days = dates.map { runCatching { LocalDate.parse(it.take(10)) }.getOrNull() }
    val first = days.first() ?: return
    val last = days.last() ?: return
    val span = java.time.temporal.ChronoUnit.DAYS.between(first, last)
    val pattern = when {
        span <= 62 -> "d MMM"
        span <= 1100 -> "MMM yyyy"
        else -> "yyyy"
    }
    val write = java.time.format.DateTimeFormatter.ofPattern(pattern)
    val picked = listOf(0, dates.size / 2, dates.size - 1).distinct().mapNotNull { days[it]?.format(write) }
    Row(Modifier.fillMaxWidth().padding(top = 4.dp), horizontalArrangement = Arrangement.SpaceBetween) {
        for (label in picked) Text(label, color = Ink.faint, fontSize = 10.sp, maxLines = 1)
    }
}

/** Three or four round amounts between `low` and `high`, for the hairlines of a chart's scale. */
fun scaleMarks(low: Double, high: Double): List<Double> {
    val span = high - low
    if (span <= 0) return emptyList()
    val rough = span / 4
    val power = Math.pow(10.0, Math.floor(Math.log10(rough)))
    val step = listOf(1.0, 2.0, 2.5, 5.0, 10.0).map { it * power }.first { it >= rough }
    val first = Math.ceil(low / step) * step
    return generateSequence(first) { it + step }.takeWhile { it <= high }.toList()
}

private fun nearest(x: Float, width: Float, count: Int): Int =
    if (width <= 0f) 0 else ((x / width) * (count - 1)).let { Math.round(it) }.coerceIn(0, count - 1)

/**
 * What the rows are grouped by: the choice made, and the others one tap away (Isaac, 2026-12-04: a row of seven was
 * too long on a phone and need not be on show all the time; the same on every page).
 */
@OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
@Composable
fun GroupBy(options: List<String>, chosen: String, pick: (String) -> Unit) {
    var open by remember { mutableStateOf(false) }
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(Modifier.clickable { open = !open }, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Text("Grouped by", color = Ink.faint, fontSize = 14.sp)
            Row(Modifier.clip(RoundedCornerShape(50)).background(Ink.surface).padding(horizontal = 13.dp, vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Text(chosen, color = Ink.text, fontSize = 14.sp, fontWeight = FontWeight.Medium, maxLines = 1)
                Text(if (open) "⌃" else "⌄", color = Ink.muted, fontSize = 14.sp)
            }
        }
        if (open) {
            androidx.compose.foundation.layout.FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                for (name in options) Chip(name, name == chosen) { pick(name); open = false }
            }
        }
    }
}

/** Whether every word typed is somewhere in the holding: its name, symbol, kind, theme, accounts or owners. */
fun uniffi.coffeecan.HoldingView.matches(search: String): Boolean {
    val words = search.lowercase().split(Regex("\\s+")).filter { it.isNotEmpty() }
    if (words.isEmpty()) return true
    val own = (listOf(name, key, assetType, subtype, theme) + lots.flatMap { listOf(it.account, it.owner) }).joinToString(" ").lowercase()
    return words.all { it in own }
}

/** One of a row of choices; the chosen one sits on a pill. */
@Composable
fun Pill(title: String, chosen: Boolean, action: () -> Unit) {
    Text(
        title,
        color = if (chosen) Ink.text else Ink.muted,
        fontSize = 14.sp,
        fontWeight = FontWeight.Medium,
        maxLines = 1,
        modifier = Modifier.clip(RoundedCornerShape(50)).background(if (chosen) Ink.surface else androidx.compose.ui.graphics.Color.Transparent)
            .clickable(onClick = action).padding(horizontal = 13.dp, vertical = 8.dp),
    )
}

/** Followed by a symbol that is not its name: its rows are headed by the symbol, the name going in the small line under it. */
val uniffi.coffeecan.HoldingView.symbolLeads: Boolean
    get() {
        if (key.isEmpty() || name.isEmpty() || name == key || key.equals(GoldSymbol, ignoreCase = true)) return false
        if (priceSource == "ticker") return true
        // Kept at a typed price under what reads as a symbol (a money market fund): the same. Not a bond, whose key is a code.
        return bond == null && key.length <= 12 && key.any { it.isLetter() } &&
            key.all { (it.isLetter() && it.isUpperCase()) || it.isDigit() || it in ".:-" }
    }
val uniffi.coffeecan.HoldingView.rowTitle: String get() = if (symbolLeads) key else name.ifEmpty { key }
val uniffi.coffeecan.HoldingView.rowUnder: String get() = if (symbolLeads) uniffi.coffeecan.shortName(name) else ""

/** What heads the row of a holding known by its id, and the name to put under it. */
fun uniffi.coffeecan.PortfolioView?.heading(id: String, name: String): Pair<String, String> {
    val holding = this?.holdings?.firstOrNull { it.id == id } ?: return name to ""
    return holding.rowTitle to holding.rowUnder
}
