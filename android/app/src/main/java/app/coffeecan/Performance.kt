// How the assets have done: the money-weighted return, the gain, and value
// against the money put in, in total and cut any way.

package app.coffeecan

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.time.LocalDate
import uniffi.coffeecan.Measure
import uniffi.coffeecan.PerformanceChart
import uniffi.coffeecan.PerformanceQuery
import uniffi.coffeecan.PortfolioView
import uniffi.coffeecan.performance

val Periods = listOf("1M", "3M", "This year", "Last year", "1Y", "3Y", "All")

/** The day a period starts, or none for all of it. */
fun periodStart(period: String): String? {
    val today = LocalDate.now()
    return when (period) {
        "1M" -> today.minusMonths(1)
        "3M" -> today.minusMonths(3)
        "This year" -> today.withDayOfYear(1)
        "Last year" -> today.withDayOfYear(1).minusYears(1)
        "1Y" -> today.minusYears(1)
        "3Y" -> today.minusYears(3)
        else -> null
    }?.toString()
}

/** The day a period that is over ends: last year ends as this one begins. None for one that runs to today. */
fun periodEnd(period: String): String? =
    if (period == "Last year") LocalDate.now().withDayOfYear(1).toString() else null

/** A yearly rate is only shown once there is a year to speak of. */
val Measure.yearly: Double? get() = if (days >= 365u) annualPct else null

private fun since(measure: Measure, sold: Boolean = false): String {
    val from = measure.since?.let { runCatching { LocalDate.parse(it) }.getOrNull() } ?: return ""
    var text = "since ${from.month.name.take(3).lowercase().replaceFirstChar { it.uppercase() }} ${from.year}"
    if (measure.lots > 1u) text = "${measure.lots} lots, $text"
    if (kotlin.math.abs(measure.income) >= 0.5) text += ", income ${Format.money(measure.income)}"
    // Nothing of it is held any more: it is here for what it did while it was.
    if (sold) text = "sold for ${Format.money(measure.proceeds)}, $text"
    return text
}

private fun rates(measure: Measure): String =
    listOfNotNull(measure.simplePct?.let { Format.percent(it) }, measure.yearly?.let { "${Format.percent(it)} a year" }).joinToString("  ·  ")

/** What the table can be ordered by, in the order a tap moves through them. */
private val PerformanceSorts = listOf("Money in", "Value", "Gain", "Return", "Return a year")

/** "$" for USD and the like; the code itself where the currency has no sign. */
fun currencySign(code: String): String =
    runCatching { java.util.Currency.getInstance(code).getSymbol(java.util.Locale.US) }.getOrNull() ?: code

/** What the button says after "By": gain and return are told apart by what they are counted in. */
private fun sortTitle(sort: String, currency: String): String = when (sort) {
    "Gain" -> "gain " + currencySign(currency)
    "Return" -> "gain %"
    "Return a year" -> "yearly %"
    else -> sort.lowercase()
}

/** The figure a group is ordered by; one with no rate at all goes last. */
private fun sortFigure(sort: String, measure: Measure): Double = when (sort) {
    "Money in" -> measure.moneyIn
    "Gain" -> measure.gain
    "Return" -> measure.simplePct ?: Double.NEGATIVE_INFINITY
    // What was held under a year is placed by its return so far.
    "Return a year" -> measure.yearly ?: measure.simplePct ?: Double.NEGATIVE_INFINITY
    else -> measure.value
}

@Composable
fun PerformancePage(model: AppModel, view: PortfolioView) {
    var period by remember { mutableStateOf(model.remembered("performance_period", "All")) }
    var by by remember { mutableStateOf(model.remembered("performance_by", "Holding")) }
    var open by remember { mutableStateOf(setOf<String>()) }
    var sort by remember { mutableStateOf(model.remembered("performance_sort", "Value").takeIf { it in PerformanceSorts } ?: "Value") }
    val history = model.shownHistory
    var facets by remember { mutableStateOf(Facets()) }
    var caveatsOpen by remember { mutableStateOf(false) }
    // Whether what was sold is counted too, from the day it was bought to the day it was sold. Off each time the page opens.
    var withSold by remember { mutableStateOf(model.development && model.preset["performance_sold"] == "1") }
    // With what was sold counted, its labels are there to pick and to leave out too.
    val atoms = remember(view, withSold) { Atom.assets(view) + if (withSold) view.closed.map { Atom(it) } else emptyList() }
    val labels = remember(atoms) { Atom.labels(atoms) }
    val subtypes = remember(atoms) { Atom.subtypes(atoms) }
    // What is typed to find holdings by: the page is then of the holdings that match, figures and chart too.
    var search by remember { mutableStateOf("") }
    val result = remember(view, history, period, by, facets, search, withSold) {
        val words = search.lowercase().split(" ").filter { it.isNotBlank() }
        val view = if (search.isBlank()) view else view.copy(
            holdings = view.holdings.filter { it.matches(search) },
            // What was sold is found by the same words.
            closed = view.closed.filter { lot ->
                val text = listOf(lot.holding, lot.name, lot.assetType, lot.subtype, lot.theme, lot.account, lot.owner).joinToString(" ").lowercase()
                words.all { it in text }
            })
        performance(view, history, PerformanceQuery(periodStart(period), periodEnd(period), Cuts.first { it.first == by }.second, facets.together(subtypes).hidden(labels),
                                                    withSold && view.closed.isNotEmpty()))
    }
    val total = result.total

    Screen(model, "Performance") {
        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState())) {
            for (name in Periods) Pill(name, name == period) { period = name; model.remember("performance_period", name) }
        }
        Spacer(Modifier.height(14.dp))
        // Over less than a year, the return so far; from a year on, per year.
        val rate = total.yearly ?: total.periodPct ?: total.simplePct
        Row(verticalAlignment = Alignment.Bottom) {
            Text(rate?.let { Format.percent(it) } ?: "–", color = Ink.text, fontSize = 46.sp, fontFamily = Display, fontWeight = FontWeight.SemiBold, letterSpacing = (-1.6).sp)
            Column(Modifier.padding(start = 12.dp, bottom = 8.dp)) {
                if (period == "Last year") {
                    // A year that is over is named, and only says where it began when that was not its first day.
                    Text("in ${LocalDate.now().year - 1}", color = Ink.muted, fontSize = 16.sp, fontWeight = FontWeight.Medium)
                    total.since?.takeIf { it != periodStart(period) }?.let { Text("from ${day(it)}", color = Ink.faint, fontSize = 13.sp) }
                } else {
                    Text(if (total.yearly != null) "a year" else "so far", color = Ink.muted, fontSize = 16.sp, fontWeight = FontWeight.Medium)
                    total.since?.let { Text("since ${day(it)}", color = Ink.faint, fontSize = 13.sp) }
                }
            }
        }
        Spacer(Modifier.height(14.dp))
        Halves({ Stat(if (Math.abs(total.income) >= 0.5) "Gain, with income" else "Gain", Format.signedMoney(total.gain), color = tone(total.gain), modifier = it) },
               { Stat("Of it, income", Format.money(total.income), modifier = it) })
        Spacer(Modifier.height(16.dp))
        Halves({ Stat("Return in all", total.simplePct?.let { p -> Format.percent(p) } ?: "–", modifier = it) },
               { Stat("Money in", Format.money(total.moneyIn), modifier = it) })
        Spacer(Modifier.height(16.dp))
        if (total.proceeds >= 0.5) Halves({ Stat(if (period == "Last year") "Value at year end" else "Value now", Format.money(total.value), modifier = it) }, { Stat("Sold for", Format.money(total.proceeds), modifier = it) })
        else Stat(if (period == "Last year") "Value at year end" else "Value now", Format.money(total.value))
        Spacer(Modifier.height(10.dp))
        val caveats = buildList {
            add("The large figure is your yearly return: the rate your money earned, counting how long each amount was invested. It is the money-weighted return, or IRR. Over less than a year it shows the return so far, not a yearly rate.")
            add("Return in all is the gain divided by all the money put in. It takes no account of when the money went in.")
            add("The two can be far apart. Money added lately has had little time to grow, so it pulls down the return in all but not the yearly rate.")
            if (period == "Last year") add("Last year ends as this year begins: each holding is counted at the last price logged by then. What was bought since is no part of it" + (if (withSold && view.closed.isNotEmpty()) ", and what was sold since counts as still held." else "."))
            result.coveredPct?.takeIf { it < 99.5 }?.let { add("Covers ${String.format("%.0f", it)}% of your assets by value; the rest is listed at the end.") }
            result.incomeSince?.let { from ->
                add(when {
                    result.incomeRecorded && result.incomeEstimated -> "Includes income since ${day(from)}: the payments you recorded, and for the rest an estimate from the yield, dividend, rent or coupon entered."
                    result.incomeRecorded -> "Includes the payments you recorded as received, from ${day(from)}."
                    else -> "Includes estimated income since ${day(from)}, from the yield, dividend, rent or coupon entered on each holding."
                })
            }
            if (withSold && view.closed.isNotEmpty()) {
                var sold = "What you sold is counted from the day it was bought to the day it was sold, at what it fetched, with the income recorded for it."
                if (result.soldLeftOut > 0u) sold += " ${result.soldLeftOut} sold lot${if (result.soldLeftOut == 1u) " is" else "s are"} left out for want of a purchase date or a cost."
                if (period != "All") sold += " What was sold before the period began is no part of it."
                add(sold)
            } else add(if (view.closed.isEmpty()) "Holdings you have sold are not included." else "What you sold is not included: \u201CInclude sold\u201D counts it.")
            add("Costs in other currencies are converted at today's rate.")
        }
        // What explains a figure that looks wrong stays by it, short; the method is a tap away.
        val short = result.coveredPct?.takeIf { it < 99.5 }?.let { "Covers ${String.format("%.0f", it)}% of assets" }
        Row(Modifier.offset(x = (-10).dp)) {
            if (short != null && !caveatsOpen) QuietButton(short) { caveatsOpen = true }
            QuietButton(if (caveatsOpen) "Hide how this is calculated" else "How this is calculated") { caveatsOpen = !caveatsOpen }
        }
        if (caveatsOpen) MethodNotes(caveats)

        if (result.chart.dates.size >= 2) {
            Spacer(Modifier.height(22.dp))
            ValueChart(result.chart, withSold = total.proceeds >= 0.5)
        }

        Spacer(Modifier.height(20.dp))
        FindOrGroup(search, { search = it }) {
            GroupBy(Cuts.map { it.first }, by) { name -> by = name; open = setOf(); model.remember("performance_by", name) }
        }
        FacetFilter(labels, facets, subtypes = subtypes) { facets = it }
        if (view.closed.isNotEmpty()) Row(Modifier.padding(top = 6.dp)) {
            Chip("Include sold", withSold) { withSold = !withSold }
        }
        Spacer(Modifier.height(10.dp))
        Row(Modifier.fillMaxWidth().padding(vertical = 4.dp), horizontalArrangement = Arrangement.SpaceBetween) {
            Eyebrow(by)
            // A tap moves to the next thing to order by, as on the Overview. Always largest first.
            Eyebrow("By ${sortTitle(sort, view.viewCurrency)}", Modifier.clickable {
                sort = PerformanceSorts[(PerformanceSorts.indexOf(sort) + 1) % PerformanceSorts.size]
                model.remember("performance_sort", sort)
            })
        }
        Hairline()
        for (group in result.groups.sortedWith(compareByDescending<uniffi.coffeecan.PerformanceGroup> { sortFigure(sort, it.measure) }.thenBy { it.label })) {
            if (by == "Holding") {
                for (row in group.holdings) {
                    Entry(model.view.heading(row.holdingId, row.name).first, since(row.measure, row.sold), Format.signedMoney(row.measure.gain), rates(row.measure), tone(row.measure.gain), lead = model.view.heading(row.holdingId, row.name).second) {
                        // What was sold altogether has no page of its own.
                        if (!row.sold && row.holdingId.isNotEmpty()) model.holding = row.holdingId
                    }
                }
            } else {
                // While searching, the groups stand open on what was found.
                val shown = group.label in open || search.isNotBlank()
                Entry((if (shown) "⌄  " else "›  ") + group.label.ifEmpty { unnamed(by) }, since(group.measure),
                      Format.signedMoney(group.measure.gain), rates(group.measure), tone(group.measure.gain), strong = true) {
                    open = if (shown) open - group.label else open + group.label
                }
                if (shown) for (row in group.holdings) {
                    Entry(model.view.heading(row.holdingId, row.name).first, since(row.measure, row.sold), Format.signedMoney(row.measure.gain), rates(row.measure), tone(row.measure.gain), inset = true, lead = model.view.heading(row.holdingId, row.name).second) {
                        if (!row.sold && row.holdingId.isNotEmpty()) model.holding = row.holdingId
                    }
                }
            }
            Hairline()
        }
        if (result.leftOut.isNotEmpty()) {
            Section("Left out")
            for (left in result.leftOut) {
                Entry(left.name, when (left.reason) {
                    "cash" -> "A cash balance with no date for when the money went in"
                    "no_date" -> "No purchase date on a lot"
                    "no_cost" -> "No cost on a lot"
                    "no_history" -> "No price was logged for it by the end of the period"
                    else -> "No value today"
                }, Format.money(left.value)) { model.holding = left.holdingId }
                Hairline()
            }
        }
    }
}

/** Value against the money put in, and with the income counted so far where there is any. */
@Composable
fun ValueChart(chart: PerformanceChart, withSold: Boolean = false) {
    val count = chart.dates.size
    var touched by remember(count) { mutableStateOf<Int?>(null) }
    val at = (touched ?: (count - 1)).coerceIn(0, count - 1)
    val withIncome = chart.income.any { it >= 0.5 }
    val ink = Ink.text
    val muted = Ink.muted
    val faint = Ink.faint
    val up = Ink.up
    Column {
        Row(horizontalArrangement = Arrangement.spacedBy(16.dp)) {
            Key(if (withSold) "Value and sales" else "Value", Format.money(chart.value[at]), ink)
            Key("Money in", Format.money(chart.moneyIn[at]), muted)
        }
        Row(horizontalArrangement = Arrangement.spacedBy(16.dp), modifier = Modifier.padding(top = 2.dp)) {
            if (withIncome) Key("With income", Format.money(chart.value[at] + chart.income[at]), up)
            Text(day(chart.dates[at]), color = Ink.muted, fontSize = 13.sp)
        }
        Spacer(Modifier.height(14.dp))
        val top = chart.value.indices.map { chart.value[it] + if (withIncome) chart.income[it] else 0.0 }
        val all = chart.value + chart.moneyIn + top
        val low = all.min()
        val high = all.max()
        val span = (high - low).takeIf { it > 0 } ?: 1.0
        // A quiet scale, as on the Overview's chart: a hairline and a short figure at each round amount in view.
        val marks = scaleMarks(low, high)
        val rule = Ink.line
        androidx.compose.foundation.layout.Box(Modifier.fillMaxWidth().height(180.dp)) {
        for (mark in marks) {
            Text(Format.scale(mark), color = Ink.faint, fontSize = 10.sp, maxLines = 1,
                 modifier = Modifier.offset(y = (180.0 * (1 - (mark - low) / span) - 14).dp))
        }
        Canvas(
            Modifier.fillMaxWidth().height(180.dp)
                .pointerInput(count) {
                    detectTapGestures(onPress = { place ->
                        touched = Math.round(place.x / size.width * (count - 1))
                        tryAwaitRelease()
                        touched = null
                    })
                }
                .pointerInput(count) {
                    detectHorizontalDragGestures(onDragEnd = { touched = null }, onDragCancel = { touched = null }) { change, _ ->
                        touched = Math.round(change.position.x / size.width * (count - 1))
                    }
                },
        ) {
            val step = size.width / (count - 1)
            for (mark in marks) {
                val y = (size.height * (1 - (mark - low) / span)).toFloat()
                drawLine(rule, Offset(0f, y), Offset(size.width, y), strokeWidth = 1.dp.toPx())
            }
            fun place(index: Int, value: Double) = Offset(index * step, (size.height * (1 - (value - low) / span)).toFloat())
            fun line(values: List<Double>, color: Color, width: Float, dashed: Boolean = false) {
                val path = Path()
                values.forEachIndexed { i, v -> place(i, v).let { if (i == 0) path.moveTo(it.x, it.y) else path.lineTo(it.x, it.y) } }
                drawPath(path, color, style = Stroke(width = width.dp.toPx(), cap = StrokeCap.Round, join = StrokeJoin.Round,
                    pathEffect = if (dashed) PathEffect.dashPathEffect(floatArrayOf(5.dp.toPx(), 4.dp.toPx())) else null))
            }
            line(chart.moneyIn, muted, 1.2f, dashed = true)
            if (withIncome) line(top, up, 1.4f)
            line(chart.value, ink, 1.8f)
            touched?.let {
                val spot = place(at, chart.value[at])
                drawLine(faint, Offset(spot.x, 0f), Offset(spot.x, size.height), strokeWidth = 1.dp.toPx())
                drawCircle(ink, radius = 4.dp.toPx(), center = spot)
            }
        }
        }
        DateMarks(chart.dates)
    }
}

@Composable
private fun Key(label: String, figure: String, color: Color) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        Canvas(Modifier.padding(end = 2.dp).height(2.dp).fillMaxWidth(0.04f)) { drawRect(color) }
        Text(label, color = Ink.muted, fontSize = 13.sp)
        Text(figure, color = Ink.text, fontSize = 14.sp, fontWeight = FontWeight.Medium)
    }
}
