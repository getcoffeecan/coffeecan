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
import androidx.compose.foundation.layout.size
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
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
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

/**
 * The search and the grouping on one line (Isaac, 2026-12-06): the grouping with a magnifying glass at its end; a tap on
 * the glass puts the search box there in its place, across the whole width, until it is closed. As FindOrGroup in Theme.swift.
 */
@Composable
fun FindOrGroup(search: String, change: (String) -> Unit, prompt: String = "Search holdings", grouping: @Composable () -> Unit) {
    var searching by remember { mutableStateOf(false) }
    if (searching || search.isNotEmpty()) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            Field("", search, prompt, Modifier.weight(1f), autofocus = searching, change = change)
            Text("✕", color = Ink.muted, fontSize = 16.sp,
                 modifier = Modifier.clip(RoundedCornerShape(8.dp)).clickable { change(""); searching = false }.padding(horizontal = 12.dp, vertical = 10.dp))
        }
    } else {
        Row(verticalAlignment = Alignment.Top) {
            Box(Modifier.weight(1f)) { grouping() }
            // A magnifying glass, drawn: a ring and its handle.
            val ink = Ink.muted
            Canvas(Modifier.clip(RoundedCornerShape(8.dp)).clickable { searching = true }.padding(horizontal = 10.dp, vertical = 8.dp).size(20.dp)) {
                val w = size.width
                val line = Stroke(width = w * 0.1f, cap = StrokeCap.Round)
                drawCircle(ink, w * 0.32f, Offset(w * 0.42f, w * 0.42f), style = line)
                drawLine(ink, Offset(w * 0.66f, w * 0.66f), Offset(w * 0.92f, w * 0.92f), line.width, StrokeCap.Round)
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


/**
 * A small tile for a holding, in place of a company's logo (no logos are looked up, since any lookup would say which
 * symbols somebody holds): one or two letters of its symbol, or a glyph for what has none (a house, a bank, a
 * document), in a soft tint picked from the holding's key. As HoldingTile in Theme.swift: the same holding gets the
 * same tile on every device.
 */
@Composable
fun HoldingTile(holding: uniffi.coffeecan.HoldingView, size: Dp) {
    // Gold entered by weight goes by the price of gold, which is no name for it: it gets its glyph.
    val bullion = holding.key.equals(GoldSymbol, ignoreCase = true)
    val letters = if (!bullion && (holding.symbolLeads || holding.priceSource == "ticker")) {
        // A well-known coin goes by its own sign (the core says which).
        uniffi.coffeecan.tileCoinSign(holding.key, holding.assetType)
            ?: holding.key.substringAfterLast(':').filter { it.isLetterOrDigit() }.take(2).uppercase().ifEmpty { null }
    } else null
    // A plain sum of the characters: the same on every launch and every device.
    var sum = 0
    var at = 0
    while (at < holding.key.length) {
        val point = holding.key.codePointAt(at)
        sum = (sum + point * 31) % 9973
        at += Character.charCount(point)
    }
    // Gold is the colour of gold (the fourth of the palette, as Hues.yellow on Apple).
    val hue = if (holding.key.equals(GoldSymbol, ignoreCase = true)) Hues[3] else Hues[sum % Hues.size]
    Box(Modifier.size(size).clip(RoundedCornerShape(size * 0.28f)).background(hue.copy(alpha = 0.14f)), contentAlignment = Alignment.Center) {
        if (letters != null) {
            // One sign (a coin's) stands larger than two letters.
            Text(letters, color = hue, fontSize = (size.value * if (letters.length == 1) 0.52f else 0.38f).sp, fontWeight = FontWeight.SemiBold, maxLines = 1)
        } else {
            // Which glyph is the core's to say (tiles.rs), so that every device shows the same.
            val glyph = if (bullion) "gold" else uniffi.coffeecan.tileGlyph(holding.assetType, holding.subtype, holding.name, holding.debt)
            TileGlyph(glyph, hue, size)
        }
    }
}

/** A tile's drawing, by the core's name for it (tiles.rs), and a few more for kinds of holding (chart, lock, hammer). */
@Composable
fun TileGlyph(glyph: String, hue: androidx.compose.ui.graphics.Color, size: Dp) {
    Canvas(Modifier.size(size * 0.5f)) {
        val w = this.size.width
        val h = this.size.height
        val line = Stroke(width = w * 0.09f, cap = StrokeCap.Round, join = StrokeJoin.Round)
        fun path(vararg points: Pair<Float, Float>, closed: Boolean = false) = Path().apply {
            points.forEachIndexed { index, (x, y) -> if (index == 0) moveTo(x * w, y * h) else lineTo(x * w, y * h) }
            if (closed) close()
        }
        when (glyph) {
            "house" -> {
                drawPath(path(0.05f to 0.5f, 0.5f to 0.08f, 0.95f to 0.5f), hue, style = line)
                drawPath(path(0.2f to 0.45f, 0.2f to 0.92f, 0.8f to 0.92f, 0.8f to 0.45f), hue, style = line)
            }
            "note" -> {
                // A banknote: its edge, and the mark in its middle.
                drawPath(path(0.04f to 0.24f, 0.96f to 0.24f, 0.96f to 0.78f, 0.04f to 0.78f, closed = true), hue, style = line)
                drawCircle(hue, radius = 0.12f * w, center = Offset(0.5f * w, 0.51f * h), style = line)
            }
            "bank" -> {
                drawPath(path(0.05f to 0.36f, 0.5f to 0.08f, 0.95f to 0.36f, closed = true), hue, style = line)
                for (x in listOf(0.22f, 0.5f, 0.78f)) drawLine(hue, Offset(x * w, 0.5f * h), Offset(x * w, 0.78f * h), line.width, StrokeCap.Round)
                drawLine(hue, Offset(0.06f * w, 0.93f * h), Offset(0.94f * w, 0.93f * h), line.width, StrokeCap.Round)
            }
            "paper" -> {
                drawPath(path(0.2f to 0.06f, 0.6f to 0.06f, 0.82f to 0.28f, 0.82f to 0.94f, 0.2f to 0.94f, closed = true), hue, style = line)
                for (y in listOf(0.5f, 0.7f)) drawLine(hue, Offset(0.36f * w, y * h), Offset(0.66f * w, y * h), line.width, StrokeCap.Round)
            }
            "card" -> {
                drawRoundRect(hue, Offset(0.04f * w, 0.2f * h), Size(0.92f * w, 0.6f * h), CornerRadius(w * 0.1f), style = line)
                drawLine(hue, Offset(0.04f * w, 0.42f * h), Offset(0.96f * w, 0.42f * h), line.width)
            }
            "case" -> {
                drawRoundRect(hue, Offset(0.05f * w, 0.3f * h), Size(0.9f * w, 0.6f * h), CornerRadius(w * 0.1f), style = line)
                drawPath(path(0.35f to 0.3f, 0.35f to 0.12f, 0.65f to 0.12f, 0.65f to 0.3f), hue, style = line)
            }
            "gold" -> {
                drawPath(path(0.24f to 0.32f, 0.76f to 0.32f, 0.94f to 0.78f, 0.06f to 0.78f, closed = true), hue, style = line)
                drawLine(hue, Offset(0.34f * w, 0.55f * h), Offset(0.66f * w, 0.55f * h), line.width, StrokeCap.Round)
            }
            "coin" -> {
                drawCircle(hue, w * 0.42f, Offset(0.5f * w, 0.5f * h), style = line)
                drawCircle(hue, w * 0.2f, Offset(0.5f * w, 0.5f * h), style = line)
            }
            "car" -> {
                drawPath(path(0.06f to 0.66f, 0.06f to 0.5f, 0.22f to 0.44f, 0.32f to 0.24f, 0.68f to 0.24f, 0.78f to 0.44f, 0.94f to 0.5f, 0.94f to 0.66f, closed = true), hue, style = line)
                for (x in listOf(0.28f, 0.72f)) drawCircle(hue, w * 0.09f, Offset(x * w, 0.72f * h), style = line)
            }
            "bike" -> {
                for (x in listOf(0.22f, 0.78f)) drawCircle(hue, w * 0.17f, Offset(x * w, 0.64f * h), style = line)
                drawPath(path(0.22f to 0.64f, 0.42f to 0.34f, 0.66f to 0.34f, 0.78f to 0.64f), hue, style = line)
                drawPath(path(0.42f to 0.34f, 0.52f to 0.64f, 0.66f to 0.34f), hue, style = line)
            }
            "boat" -> {
                drawPath(path(0.06f to 0.66f, 0.94f to 0.66f, 0.76f to 0.9f, 0.24f to 0.9f, closed = true), hue, style = line)
                drawPath(path(0.48f to 0.66f, 0.48f to 0.08f, 0.84f to 0.52f, 0.48f to 0.52f), hue, style = line)
            }
            "watch" -> {
                drawCircle(hue, w * 0.27f, Offset(0.5f * w, 0.5f * h), style = line)
                drawPath(path(0.36f to 0.26f, 0.4f to 0.04f, 0.6f to 0.04f, 0.64f to 0.26f), hue, style = line)
                drawPath(path(0.36f to 0.74f, 0.4f to 0.96f, 0.6f to 0.96f, 0.64f to 0.74f), hue, style = line)
                drawPath(path(0.5f to 0.38f, 0.5f to 0.5f, 0.6f to 0.56f), hue, style = line)
            }
            "gem" -> {
                drawPath(path(0.3f to 0.12f, 0.7f to 0.12f, 0.94f to 0.4f, 0.5f to 0.92f, 0.06f to 0.4f, closed = true), hue, style = line)
                drawLine(hue, Offset(0.06f * w, 0.4f * h), Offset(0.94f * w, 0.4f * h), line.width, StrokeCap.Round)
            }
            "bag" -> {
                drawRoundRect(hue, Offset(0.12f * w, 0.38f * h), Size(0.76f * w, 0.54f * h), CornerRadius(w * 0.1f), style = line)
                drawPath(path(0.34f to 0.38f, 0.34f to 0.24f, 0.42f to 0.1f, 0.58f to 0.1f, 0.66f to 0.24f, 0.66f to 0.38f), hue, style = line)
            }
            "art" -> {
                drawRoundRect(hue, Offset(0.08f * w, 0.14f * h), Size(0.84f * w, 0.72f * h), CornerRadius(w * 0.06f), style = line)
                drawPath(path(0.2f to 0.72f, 0.4f to 0.44f, 0.54f to 0.6f, 0.64f to 0.5f, 0.8f to 0.72f), hue, style = line)
            }
            "sofa", "wine", "music", "camera", "computer", "tag" -> {
                drawPath(path(0.1f to 0.1f, 0.52f to 0.1f, 0.92f to 0.5f, 0.52f to 0.9f, 0.1f to 0.48f, closed = true), hue, style = line)
                drawCircle(hue, w * 0.05f, Offset(0.32f * w, 0.3f * h))
            }
            "chart" -> {
                drawPath(path(0.08f to 0.08f, 0.08f to 0.92f, 0.94f to 0.92f), hue, style = line)
                drawPath(path(0.26f to 0.7f, 0.46f to 0.46f, 0.6f to 0.58f, 0.88f to 0.22f), hue, style = line)
            }
            "lock" -> {
                drawRoundRect(hue, Offset(0.16f * w, 0.44f * h), Size(0.68f * w, 0.5f * h), CornerRadius(w * 0.1f), style = line)
                drawPath(path(0.32f to 0.44f, 0.32f to 0.24f, 0.4f to 0.08f, 0.6f to 0.08f, 0.68f to 0.24f, 0.68f to 0.44f), hue, style = line)
            }
            "hammer" -> {
                drawLine(hue, Offset(0.1f * w, 0.9f * h), Offset(0.6f * w, 0.4f * h), line.width, StrokeCap.Round)
                drawPath(path(0.4f to 0.22f, 0.6f to 0.06f, 0.94f to 0.4f, 0.78f to 0.56f, closed = true), hue, style = line)
            }
            else -> for (x in listOf(0.28f, 0.72f)) for (y in listOf(0.28f, 0.72f)) drawCircle(hue, w * 0.13f, Offset(x * w, y * h), style = line)
        }
    }
}

/**
 * The tile of a kind of holding, where there is no holding yet (the first question of the add form): a drawing
 * or, with `sign`, a character or two, in grey.
 */
@Composable
fun KindTile(glyph: String, sign: Boolean, size: Dp) {
    Box(Modifier.size(size).clip(RoundedCornerShape(size * 0.28f)).background(Ink.muted.copy(alpha = 0.12f)), contentAlignment = Alignment.Center) {
        if (sign) Text(glyph, color = Ink.muted, fontSize = (size.value * if (glyph.length == 1) 0.52f else 0.38f).sp, fontWeight = FontWeight.SemiBold, maxLines = 1)
        else TileGlyph(glyph, Ink.muted, size)
    }
}
