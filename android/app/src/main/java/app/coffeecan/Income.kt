// What the holdings are expected to pay over the next twelve months, month
// by month, in total and cut any way.

package app.coffeecan

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.time.YearMonth
import java.time.format.TextStyle
import java.util.Locale
import uniffi.coffeecan.Income
import uniffi.coffeecan.IncomeQuery
import uniffi.coffeecan.IncomeRow
import uniffi.coffeecan.PortfolioView
import uniffi.coffeecan.income

/** "2027-01" as "Jan 2027". */
fun monthName(month: String, year: Boolean = true): String =
    runCatching { YearMonth.parse(month) }.getOrNull()?.let {
        it.month.getDisplayName(TextStyle.SHORT, Locale.getDefault()) + if (year) " ${it.year}" else ""
    } ?: month

@Composable
fun IncomePage(model: AppModel, view: PortfolioView) {
    var by by remember { mutableStateOf(model.remembered("income_by", "Holding")) }
    var open by remember { mutableStateOf(setOf<String>()) }
    // A month picked on the chart: its column of the table is marked and brought into sight.
    var picked by remember { mutableStateOf<Int?>(null) }
    // The twelve months shown start this many months from now; before now they show what was received.
    var shift by remember { mutableStateOf(0) }
    var notesOpen by remember { mutableStateOf(false) }
    var reinvest by remember { mutableStateOf(model.remembered("income_reinvest", "yes") == "yes") }
    val first = YearMonth.now().plusMonths(shift.toLong())
    val result = remember(view, by, shift, reinvest) {
        income(view, IncomeQuery(first.toString(), 12u, Cuts.first { it.first == by }.second, emptyList(), reinvest))
    }

    Screen(model, "Income") {
        Eyebrow("Income")
        Row(verticalAlignment = Alignment.Bottom) {
            Text(Format.money(result.total), color = Ink.text, fontSize = 46.sp, fontFamily = Display, fontWeight = FontWeight.SemiBold, letterSpacing = (-1.6).sp)
            Column(Modifier.padding(start = 12.dp, bottom = 8.dp)) {
                Text(if (shift <= -12) "received" else if (shift < 0) "received and expected" else "expected", color = Ink.muted, fontSize = 16.sp, fontWeight = FontWeight.Medium)
                Text(if (shift == 0) "in the next 12 months" else "${monthName(result.months.first())} to ${monthName(result.months.last())}", color = Ink.faint, fontSize = 13.sp)
            }
        }
        Spacer(Modifier.height(14.dp))
        Halves({ Stat("A month, on average", Format.money(result.total / 12), modifier = it) },
               { Stat("Of your assets", if (view.assets > 0) String.format("%.1f%%", result.total / view.assets * 100) else "–", modifier = it) })
        Spacer(Modifier.height(10.dp))
        // One line by the figure; how it is worked out is a tap away.
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text("A forecast, before tax.", color = Ink.muted, fontSize = 13.sp)
            QuietButton(if (notesOpen) "Hide how this is calculated" else "How this is calculated") { notesOpen = !notesOpen }
        }
        if (notesOpen) MethodNotes(listOfNotNull(
            "A forecast from today's balances, rates, dividends and exchange rates, before tax. Months behind us, and this month once something is in, show the payments you recorded on each holding's page.",
            "Where a holding has payments recorded, they are its forecast: each month is expected to pay what it last paid in the 12 months to now, or failing that the 12 before, for every share held now. A month it pays in with nothing recorded has a share of what is left of the dividend entered, or else of the yield.",
            if (reinvest) "When something matures, what you paid for it is assumed to be put to work again at the rate it had. The gain, and all other income, is not assumed reinvested."
            else "Nothing is assumed reinvested: what matures stops paying from then on.",
            if (result.estimated) "Some of it is an estimate: income worked out from a yield, where the months are a guess." else null,
        ))

        Spacer(Modifier.height(22.dp))
        // The month picked on the chart. With none picked the line is empty: the year's total is the headline.
        Row(Modifier.height(20.dp), verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            picked?.let {
                Text(monthName(result.months[it]), color = Ink.muted, fontSize = 13.sp)
                Text(Format.money(result.amounts.getOrNull(it)), color = Ink.text, fontSize = 15.sp, fontWeight = FontWeight.Medium)
            }
        }
        Spacer(Modifier.height(10.dp))
        Bars(result.amounts, picked, received = result.received) { picked = if (picked == it) null else it }
        Row(Modifier.fillMaxWidth().padding(start = BarsMargin)) {
            for (month in result.months) {
                Text(monthName(month, year = false).take(1), color = Ink.faint, fontSize = 11.sp, textAlign = TextAlign.Center, modifier = Modifier.weight(1f))
            }
        }

        // What the two tones of the bars say.
        Row(Modifier.padding(start = BarsMargin, top = 8.dp), horizontalArrangement = Arrangement.spacedBy(14.dp), verticalAlignment = Alignment.CenterVertically) {
            for ((color, name) in listOfNotNull((Ink.text to "Received").takeIf { result.received.any { it != 0.0 } }, Ink.muted.copy(alpha = 0.55f) to "Expected")) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                    Box(Modifier.width(9.dp).height(9.dp).background(color, androidx.compose.foundation.shape.RoundedCornerShape(2.dp)))
                    Text(name, color = Ink.muted, fontSize = 11.sp)
                }
            }
        }
        Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(top = 10.dp)) {
            QuietButton("‹", strong = true) { shift -= 12; picked = null }
            Text("${monthName(result.months.first())} to ${monthName(result.months.last())}", color = Ink.muted, fontSize = 14.sp)
            QuietButton("›", strong = true) { shift += 12; picked = null }
            if (shift != 0) QuietButton("Now") { shift = 0; picked = null }
        }
        Spacer(Modifier.height(14.dp))
        GroupBy(Cuts.map { it.first }, by) { name -> by = name; open = setOf(); model.remember("income_by", name) }
        Spacer(Modifier.height(10.dp))
        // What was received lies before this place among the twelve months; from it on the amounts are expected.
        val real = result.thisMonth?.toInt() ?: if (shift < 0) 12 else 0
        IncomeTable(model, result, by, open, picked, real,
                    toggle = { label -> open = if (label in open) open - label else open + label })
        // A quiet choice at the foot: it changes the forecast, but is rarely touched.
        Row(verticalAlignment = Alignment.CenterVertically, modifier = Modifier.padding(top = 6.dp)) {
            Text(if (reinvest) "Assumes principal is reinvested at maturity." else "Assumes nothing is reinvested at maturity.", color = Ink.muted, fontSize = 13.sp)
            QuietButton(if (reinvest) "Assume it is not" else "Assume it is") {
                reinvest = !reinvest
                model.remember("income_reinvest", if (reinvest) "yes" else "no")
            }
        }
        if (result.missing.isNotEmpty()) {
            Section("Nothing known about what these pay")
            for (missing in result.missing) {
                Entry(missing.name, if (missing.wanting == "rate") "No interest rate entered" else "No dividend, yield or rent entered", Format.money(missing.value)) { model.holding = missing.holdingId }
                Hairline()
            }
        }
    }
}

/** An amount short enough for a month's column: whole units, 12.5k from ten thousand on, and nothing at all for nothing. */
private fun compact(value: Double): String {
    val size = Math.abs(value)
    if (size < 0.5) return ""
    if (Format.hidden) return Format.dots
    val number = java.text.NumberFormat.getNumberInstance()
    return when {
        size >= 100_000 -> number.apply { maximumFractionDigits = 0 }.format(value / 1000) + "k"
        size >= 10_000 -> number.apply { maximumFractionDigits = 1 }.format(value / 1000) + "k"
        else -> number.apply { maximumFractionDigits = 0 }.format(value)
    }
}

/** One line of the income table: a group, a holding or the total. */
private class IncomeLine(
    val title: String, val lead: String, val detail: String, val amounts: List<Double>, val total: Double,
    /** Worked out from a yield: its months to come are a guess. */
    val grey: Boolean = false,
    /** This month's amount was received: it is no guess. */
    val realNow: Boolean = false,
    /** The first month that is a guess at what a maturity earns reinvested. */
    val greyFrom: Int? = null,
    /** The month it matures in, which is underlined. */
    val matures: Int? = null,
    val strong: Boolean = false, val inset: Boolean = false,
    /** Open or closed, for a group; none for the rest. */
    val chevron: Boolean? = null,
    val action: (() -> Unit)? = null,
)

/**
 * A row to a holding and a column to a month, as on the iPhone: twelve months are wider than a phone, so the names
 * stay put and the months slide beside them, the total at their end. On a tablet all of it fits and nothing slides.
 */
@Composable
private fun IncomeTable(model: AppModel, result: Income, by: String, open: Set<String>, picked: Int?, real: Int, toggle: (String) -> Unit) {
    fun line(row: IncomeRow, inset: Boolean): IncomeLine {
        val heading = model.view.heading(row.holdingId, row.name)
        return IncomeLine(heading.first, heading.second, if (row.fromRecorded && row.source in setOf("dividend", "yield")) "from payments recorded" else row.source, row.amounts, row.total, grey = row.estimated, realNow = row.receivedNow && result.thisMonth != null,
                          greyFrom = row.reinvestedFrom?.toInt(), matures = row.matures?.toInt(), inset = inset) { model.holding = row.holdingId }
    }
    val lines = buildList {
        for (group in result.groups) {
            if (by == "Holding") {
                for (row in group.holdings) add(line(row, false))
            } else {
                val shown = group.label in open
                val count = group.holdings.size
                add(IncomeLine(group.label.ifEmpty { unnamed(by) }, "", "$count holding${if (count == 1) "" else "s"}", group.amounts, group.total,
                               strong = true, chevron = shown) { toggle(group.label) })
                if (shown) for (row in group.holdings) add(line(row, true))
            }
        }
        add(IncomeLine("Total", "", "", result.amounts, result.total, strong = true))
    }
    val totalWidth = 64.dp
    val head = 36.dp
    fun tall(line: IncomeLine) = if (line.strong) 52.dp else 48.dp

    BoxWithConstraints(Modifier.fillMaxWidth()) {
        val slides = !Device.wide
        val nameWidth = if (slides) minOf(150.dp, maxWidth * 0.4f) else (maxWidth * 0.28f).coerceIn(150.dp, 240.dp)
        val cell = if (slides) 50.dp else maxOf(34.dp, (maxWidth - nameWidth - totalWidth) / 12)
        val across = rememberScrollState()
        val ground = Ink.surface
        // A month picked on the bars is brought to the middle of what shows.
        val step = with(LocalDensity.current) { cell.roundToPx() }
        val room = with(LocalDensity.current) { (maxWidth - nameWidth).roundToPx() }
        LaunchedEffect(picked) { if (slides && picked != null) across.animateScrollTo((picked * step - (room - step) / 2).coerceAtLeast(0)) }

        Row(Modifier.fillMaxWidth()) {
            // The names, which stay where they are.
            Column(Modifier.width(nameWidth)) {
                // On the months' own line, not half-way down to the year under them.
                Box(Modifier.height(head), contentAlignment = Alignment.BottomStart) {
                    Column(Modifier.padding(bottom = 4.dp)) { Eyebrow(by); Text(" ", fontSize = 9.sp, maxLines = 1) }
                }
                Hairline()
                for (line in lines) {
                    Row(Modifier.fillMaxWidth().height(tall(line)).then(line.action?.let { Modifier.clickable(onClick = it) } ?: Modifier)
                            .padding(start = if (line.inset) 12.dp else 0.dp, end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                        line.chevron?.let { Text(if (it) "⌄" else "›", color = Ink.faint, fontSize = 14.sp, modifier = Modifier.width(18.dp)) }
                        Column {
                            Text(line.title, color = Ink.text, fontSize = if (line.strong) 15.sp else 14.sp,
                                 fontWeight = if (line.strong) FontWeight.Medium else FontWeight.Normal, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            // The holding's name where its symbol heads the row, else how it pays.
                            val under = line.lead.ifEmpty { line.detail }
                            if (under.isNotEmpty()) Text(under, color = Ink.muted, fontSize = 11.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        }
                    }
                    Hairline()
                }
            }
            // The months and the total, which slide beside them on a phone.
            Column(Modifier.weight(1f).then(if (slides) Modifier.horizontalScroll(across) else Modifier)) {
                Row(Modifier.height(head), verticalAlignment = Alignment.Bottom) {
                    for ((index, month) in result.months.withIndex()) {
                        val parsed = runCatching { YearMonth.parse(month) }.getOrNull()
                        Column(Modifier.width(cell).marked(index == picked, ground).padding(bottom = 4.dp), horizontalAlignment = Alignment.End) {
                            Text(monthName(month, year = false).uppercase(), color = if (index == real && real < 12) Ink.text else Ink.muted,
                                 fontSize = 10.sp, fontWeight = FontWeight.SemiBold, letterSpacing = 0.6.sp, maxLines = 1)
                            // The year, where it starts.
                            Text(if (parsed != null && (index == 0 || parsed.monthValue == 1)) parsed.year.toString() else " ", color = Ink.faint, fontSize = 9.sp, maxLines = 1)
                        }
                    }
                    Column(Modifier.width(totalWidth).padding(bottom = 4.dp), horizontalAlignment = Alignment.End) { Eyebrow("Total"); Text(" ", fontSize = 9.sp, maxLines = 1) }
                }
                Box(Modifier.width(cell * 12 + totalWidth).height(1.dp).background(Ink.line))
                for (line in lines) {
                    Row(Modifier.height(tall(line)).then(line.action?.let { Modifier.clickable(onClick = it) } ?: Modifier), verticalAlignment = Alignment.CenterVertically) {
                        for ((index, amount) in line.amounts.withIndex()) {
                            // What is still to come from a yield, or from principal put to work again, is a guess: grey.
                            val guessed = index >= real && !(line.realNow && index == real) && (line.grey || (line.greyFrom?.let { index >= it } ?: false))
                            Box(Modifier.width(cell).height(tall(line)).marked(index == picked, ground), contentAlignment = Alignment.CenterEnd) {
                                Column(horizontalAlignment = Alignment.End) {
                                    Text(compact(amount), color = if (guessed) Ink.muted else Ink.text, fontSize = 12.sp,
                                         fontWeight = if (line.strong) FontWeight.Medium else FontWeight.Normal, maxLines = 1)
                                    // The month it matures is underlined.
                                    if (line.matures == index) Box(Modifier.width(cell - 14.dp).height(1.dp).background(Ink.muted))
                                }
                            }
                        }
                        Text(if (Format.hidden) Format.dots else java.text.NumberFormat.getIntegerInstance().format(Math.round(line.total)),
                             color = if (line.grey) Ink.muted else Ink.text, fontSize = 12.sp, fontWeight = FontWeight.Medium, maxLines = 1,
                             textAlign = TextAlign.End, modifier = Modifier.width(totalWidth))
                    }
                    Box(Modifier.width(cell * 12 + totalWidth).height(1.dp).background(Ink.line))
                }
            }
        }
    }
}

/** The column of the month picked on the bars stands on a faint ground. */
private fun Modifier.marked(picked: Boolean, ground: androidx.compose.ui.graphics.Color): Modifier = if (picked) background(ground) else this

/**
 * A bar a month; a tap picks one. What was received is in full ink and what is expected is lighter: `received` says
 * how much of each amount came in, or, without it, the months before `ahead` did.
 */
/** The margin at the start of [Bars] where its scale stands; what is written under the bars starts after it. */
val BarsMargin = 30.dp

@Composable
fun Bars(amounts: List<Double>, picked: Int?, ahead: Int = 0, received: List<Double>? = null, pick: (Int) -> Unit) {
    val ink = Ink.text
    val muted = Ink.muted
    val faint = Ink.faint
    val line = Ink.line
    val high = amounts.maxOrNull()?.takeIf { it > 0 } ?: 1.0
    // A quiet scale, as on the line charts: a hairline and a short figure at each round amount.
    val marks = scaleMarks(0.0, high).filter { it > 0 }
    Row(Modifier.fillMaxWidth().height(140.dp)) {
    // The figures stand in a margin of their own: over the bars they could not be read.
    androidx.compose.foundation.layout.Box(Modifier.width(BarsMargin).height(140.dp)) {
        for (level in marks) {
            Text(Format.scale(level), color = faint, fontSize = 10.sp, maxLines = 1,
                 modifier = Modifier.offset(y = (140.0 * (1 - level / high) - 7).dp))
        }
    }
    Canvas(Modifier.weight(1f).height(140.dp).pointerInput(amounts.size) {
        detectTapGestures { place -> pick((place.x / size.width * amounts.size).toInt().coerceIn(0, amounts.size - 1)) }
    }) {
        val slot = size.width / amounts.size
        val width = slot * 0.56f
        drawLine(line, Offset(0f, size.height), Offset(size.width, size.height), strokeWidth = 1.dp.toPx())
        for (level in marks) {
            val y = (size.height * (1 - level / high)).toFloat()
            drawLine(line, Offset(0f, y), Offset(size.width, y), strokeWidth = 1.dp.toPx())
        }
        amounts.forEachIndexed { i, amount ->
            val tall = (size.height * (amount.coerceAtLeast(0.0) / high)).toFloat().coerceAtLeast(if (amount > 0) 2.dp.toPx() else 0f)
            val came = (received?.getOrNull(i) ?: if (i < ahead) amount else 0.0).coerceIn(0.0, amount.coerceAtLeast(0.0))
            val dim = if (picked != null && picked != i) 0.45f else 1f
            val left = i * slot + (slot - width) / 2
            // The whole month in the lighter tone, and over its foot what came in.
            if (amount - came > 0) drawRoundRect(muted.copy(alpha = 0.55f * dim), Offset(left, size.height - tall), Size(width, tall), CornerRadius(3.dp.toPx()))
            if (came > 0) {
                val part = (tall * (came / amount)).toFloat()
                if (amount - came > 0) drawRect(ink.copy(alpha = dim), Offset(left, size.height - part), Size(width, part))
                else drawRoundRect(ink.copy(alpha = dim), Offset(left, size.height - part), Size(width, part), CornerRadius(3.dp.toPx()))
            }
        }
    }
    }
}
