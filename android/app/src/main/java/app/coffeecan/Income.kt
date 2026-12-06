// What the holdings are expected to pay over the next twelve months, month
// by month, in total and cut any way.

package app.coffeecan

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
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
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.time.YearMonth
import java.time.format.TextStyle
import java.util.Locale
import uniffi.coffeecan.IncomeQuery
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
    // A month picked on the chart: the lists then show that month alone.
    var picked by remember { mutableStateOf<Int?>(null) }
    // The twelve months shown start this many months from now; before now they show what was received.
    var shift by remember { mutableStateOf(0) }
    var notesOpen by remember { mutableStateOf(false) }
    var reinvest by remember { mutableStateOf(model.remembered("income_reinvest", "yes") == "yes") }
    val first = YearMonth.now().plusMonths(shift.toLong())
    val result = remember(view, by, shift, reinvest) {
        income(view, IncomeQuery(first.toString(), 12u, Cuts.first { it.first == by }.second, emptyList(), reinvest))
    }
    fun amount(amounts: List<Double>, total: Double) = picked?.let { amounts.getOrNull(it) } ?: total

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
        if (notesOpen) {
            Note("A forecast from today's balances, rates, dividends and exchange rates, before tax. Months behind us show the payments you recorded on each holding's page.")
            Note(if (reinvest) "When something matures, what you paid for it is assumed to be put to work again at the rate it had. The gain, and all other income, is not assumed reinvested."
                 else "Nothing is assumed reinvested: what matures stops paying from then on.")
            if (result.estimated) Note("Some of it is an estimate: income worked out from a yield, where the months are a guess.")
        }

        Spacer(Modifier.height(22.dp))
        // The month picked on the chart. With none picked the line is empty: the year's total is the headline.
        Row(Modifier.height(20.dp), verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            picked?.let {
                Text(monthName(result.months[it]), color = Ink.muted, fontSize = 13.sp)
                Text(Format.money(result.amounts.getOrNull(it)), color = Ink.text, fontSize = 15.sp, fontWeight = FontWeight.Medium)
                Text("Tap it again for the year", color = Ink.faint, fontSize = 12.sp)
            }
        }
        Spacer(Modifier.height(10.dp))
        Bars(result.amounts, picked, if (shift < 0) minOf(12, -shift) else 0) { picked = if (picked == it) null else it }
        Row(Modifier.fillMaxWidth().padding(start = BarsMargin)) {
            for (month in result.months) {
                Text(monthName(month, year = false).take(1), color = Ink.faint, fontSize = 11.sp, textAlign = TextAlign.Center, modifier = Modifier.weight(1f))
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
        Row(Modifier.fillMaxWidth().padding(vertical = 4.dp), horizontalArrangement = Arrangement.SpaceBetween) {
            Eyebrow(by)
            Eyebrow(picked?.let { monthName(result.months[it]) } ?: "12 months")
        }
        Hairline()
        for (group in result.groups) {
            if (by == "Holding") {
                for (row in group.holdings) {
                    Entry(model.view.heading(row.holdingId, row.name).first, row.source + if (row.estimated) ", estimated" else "", Format.money(amount(row.amounts, row.total)), lead = model.view.heading(row.holdingId, row.name).second) {
                        model.holding = row.holdingId
                    }
                }
            } else {
                val shown = group.label in open
                Entry((if (shown) "⌄  " else "›  ") + group.label.ifEmpty { "None" }, figure = Format.money(amount(group.amounts, group.total)), strong = true) {
                    open = if (shown) open - group.label else open + group.label
                }
                if (shown) for (row in group.holdings) {
                    Entry(model.view.heading(row.holdingId, row.name).first, row.source + if (row.estimated) ", estimated" else "", Format.money(amount(row.amounts, row.total)), inset = true, lead = model.view.heading(row.holdingId, row.name).second) {
                        model.holding = row.holdingId
                    }
                }
            }
            Hairline()
        }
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

/** A bar a month; a tap picks one. Months from `ahead` on are still to come and are drawn fainter than what was received. */
/** The margin at the start of [Bars] where its scale stands; what is written under the bars starts after it. */
val BarsMargin = 30.dp

@Composable
fun Bars(amounts: List<Double>, picked: Int?, ahead: Int = 0, pick: (Int) -> Unit) {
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
            val color = when {
                picked != null -> if (picked == i) ink else faint
                ahead > 0 && i >= ahead -> faint
                ahead > 0 -> ink
                else -> ink
            }
            drawRoundRect(color, Offset(i * slot + (slot - width) / 2, size.height - tall), Size(width, tall), CornerRadius(3.dp.toPx()))
        }
    }
    }
}
