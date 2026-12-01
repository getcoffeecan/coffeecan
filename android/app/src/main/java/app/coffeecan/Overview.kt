// The Overview: net worth, how it has moved, and what it is made of, grouped
// six ways or holding by holding. The page the app opens on.

package app.coffeecan

import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.coffeecan.Change
import uniffi.coffeecan.HoldingView
import uniffi.coffeecan.Line
import uniffi.coffeecan.PortfolioView

@Composable
fun Problem(model: AppModel) {
    Box(Modifier.fillMaxSize().padding(32.dp), contentAlignment = Alignment.Center) {
        Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(16.dp)) {
            Text(model.problem ?: "", color = Ink.alert, fontSize = 15.sp, textAlign = TextAlign.Center)
            QuietButton("Try again", strong = true) { model.refresh() }
            if (!model.development) QuietButton("Sign out") { model.signOut() }
        }
    }
}

/** Green for a rise, orange for a fall. */
@Composable
fun tone(amount: Double?): Color = when {
    amount == null -> Ink.muted
    amount >= 0 -> Ink.up
    else -> Ink.down
}

/** A label over a figure, with a smaller one beside it. */
@Composable
fun Stat(label: String, value: String, detail: String = "", color: Color = Ink.text, modifier: Modifier = Modifier) {
    Column(modifier, verticalArrangement = Arrangement.spacedBy(3.dp)) {
        Eyebrow(label)
        Row(verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            Text(value, color = color, fontSize = 17.sp, fontWeight = FontWeight.Medium, maxLines = 1)
            if (detail.isNotEmpty()) Text(detail, color = Ink.muted, fontSize = 13.sp, maxLines = 1, modifier = Modifier.padding(bottom = 1.dp))
        }
    }
}

/** Two figures side by side, each on its half of the page. */
@Composable
fun Halves(left: @Composable (Modifier) -> Unit, right: @Composable (Modifier) -> Unit) {
    Row(Modifier.fillMaxWidth()) {
        left(Modifier.weight(1f))
        right(Modifier.weight(1f))
    }
}

/** One row under a grouping: a holding, or the part of one in an account. */
private data class Entry(val holding: HoldingView, val value: Double?, val gain: Double?, val gainPct: Double?,
                         val today: Double?, val todayPct: Double?)

private fun entry(holding: HoldingView) =
    Entry(holding, holding.value, holding.gain, holding.gainPct, holding.dayChange, holding.dayChangePct)

private val Groupings = listOf("Asset type", "Subtype", "Theme", "Account", "Owner", "Tax", "Holding")
private val Sorts = listOf("Value", "Gain", "Today")

private fun lines(view: PortfolioView, grouping: String): List<Line> = when (grouping) {
    "Subtype" -> view.bySubtype
    "Theme" -> view.byTheme
    "Account" -> view.byAccount
    "Owner" -> view.byOwner
    "Tax" -> view.byTax
    else -> view.byType
}

/** What a group's line is made of. */
private fun entries(view: PortfolioView, grouping: String, label: String): List<Entry> = when (grouping) {
    "Asset type" -> view.holdings.filter { it.assetType.trim() == label }.map(::entry)
    "Subtype" -> view.holdings.filter { it.subtype.trim() == label }.map(::entry)
    "Theme" -> view.holdings.filter { it.theme.trim() == label }.map(::entry)
    else -> {
        val byId = view.holdings.associateBy { it.id }
        view.positions.filter {
            when (grouping) {
                "Account" -> it.account
                "Owner" -> it.owner
                else -> it.taxTreatment
            }.trim() == label
        }.mapNotNull { part ->
            byId[part.holdingId]?.let { Entry(it, part.value, part.gain, part.gainPct, part.dayChange, part.dayChangePct) }
        }
    }
}

/** Largest first by the chosen figure; what has no such figure comes last. */
private fun <T> List<T>.ordered(sort: String, value: (T) -> Double?, gain: (T) -> Double?, today: (T) -> Double?): List<T> {
    val figure = when (sort) {
        "Gain" -> gain
        "Today" -> today
        else -> value
    }
    return sortedWith(compareBy<T> { figure(it) == null }.thenByDescending { figure(it) ?: 0.0 })
}

private fun unnamed(grouping: String) = when (grouping) {
    "Account" -> "Not in an account"
    "Owner" -> "No owner"
    "Tax" -> "No tax treatment"
    else -> "No ${grouping.lowercase()}"
}

@Composable
fun Overview(model: AppModel, view: PortfolioView) {
    var range by remember { mutableStateOf(model.remembered("range", "1Y")) }
    var grouping by remember { mutableStateOf(model.remembered("grouping", "Asset type")) }
    var sort by remember { mutableStateOf(model.remembered("sort", "Value")) }
    var open by remember { mutableStateOf(setOf<String>()) }

    Column(Modifier.fillMaxSize()) {
        Row(Modifier.fillMaxWidth().padding(start = 20.dp, end = 10.dp, top = 8.dp, bottom = 8.dp),
            horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
            Text("Overview", color = Ink.text, fontSize = 20.sp, fontWeight = FontWeight.SemiBold)
            Row {
                QuietButton(if (model.working) "Updating" else "Refresh") { model.refresh(force = true) }
                if (!model.development) QuietButton("Sign out") { model.signOut() }
            }
        }
        Hairline()
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp, vertical = 18.dp)) {
            model.problem?.let {
                Text(it, color = Ink.alert, fontSize = 13.sp)
                Spacer(Modifier.height(14.dp))
            }
            Eyebrow("Net worth")
            Row(verticalAlignment = Alignment.Bottom) {
                Text(Format.money(view.total.value), color = Ink.text, fontSize = 46.sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-1.6).sp)
                Text(view.viewCurrency, color = Ink.faint, fontSize = 18.sp, fontWeight = FontWeight.Medium,
                     modifier = Modifier.padding(start = 10.dp, bottom = 9.dp))
            }
            Spacer(Modifier.height(14.dp))
            Halves(
                { Stat(if (view.total.dayChangePartial) "Today, in part" else "Today", Format.signedMoney(view.total.dayChange),
                       Format.percent(view.total.dayChangePct), tone(view.total.dayChange), it) },
                { Stat("Total gain", Format.signedMoney(view.total.gain), Format.percent(view.total.gainPct), tone(view.total.gain), it) },
            )
            if (view.debts != 0.0) {
                Spacer(Modifier.height(16.dp))
                Halves({ Stat("Assets", Format.money(view.assets), modifier = it) }, { Stat("Debts", Format.money(view.debts), modifier = it) })
            }

            Spacer(Modifier.height(26.dp))
            val history = model.history
            if (history == null) {
                Text(if (model.historyMissing) "The history could not be read just now." else "Reading the history", color = Ink.muted, fontSize = 13.sp, modifier = Modifier.padding(vertical = 40.dp))
            } else {
                LineChart(history.dates.zip(history.netWorth, ::Point), range, { range = it; model.remember("range", it) })
                val recap = history.recap
                if (listOfNotNull(recap.week, recap.month, recap.yearToDate, recap.year).isNotEmpty()) {
                    Spacer(Modifier.height(16.dp))
                    Hairline()
                    Spacer(Modifier.height(16.dp))
                    Halves({ Moved("1 week", recap.week, it) }, { Moved("1 month", recap.month, it) })
                    Spacer(Modifier.height(16.dp))
                    Halves({ Moved("This year", recap.yearToDate, it) }, { Moved("1 year", recap.year, it) })
                    Spacer(Modifier.height(16.dp))
                    Hairline()
                }
            }

            Spacer(Modifier.height(18.dp))
            Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState())) {
                for (name in Groupings) Pill(name, name == grouping) { grouping = name; open = setOf(); model.remember("grouping", name) }
            }
            Spacer(Modifier.height(10.dp))
            Row(Modifier.fillMaxWidth().padding(vertical = 4.dp), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
                Eyebrow(grouping)
                // A tap moves to the next figure to sort by.
                Eyebrow("By ${sort.lowercase()}", Modifier.clickable {
                    sort = Sorts[(Sorts.indexOf(sort) + 1) % Sorts.size]
                    model.remember("sort", sort)
                }.padding(vertical = 6.dp, horizontal = 4.dp))
            }
            Hairline()

            if (grouping == "Holding") {
                for (row in view.holdings.map(::entry).ordered(sort, { it.value }, { it.gain }, { it.today })) {
                    HoldingRow(row, sort) { model.holding = row.holding.id }
                    Hairline()
                }
            } else {
                for (line in lines(view, grouping).ordered(sort, { it.value }, { it.gain }, { it.dayChange })) {
                    val shown = line.label in open
                    Row(Modifier.fillMaxWidth().clickable { open = if (shown) open - line.label else open + line.label }.padding(vertical = 13.dp),
                        verticalAlignment = Alignment.CenterVertically) {
                        Text(if (shown) "⌄" else "›", color = Ink.faint, fontSize = 16.sp, modifier = Modifier.width(22.dp))
                        Row(Modifier.weight(1f).padding(end = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                            Text(line.label.ifEmpty { unnamed(grouping) }, color = Ink.text, fontSize = 17.sp, fontWeight = FontWeight.Medium,
                                 maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
                            Text("${line.holdings}", color = Ink.faint, fontSize = 14.sp, modifier = Modifier.padding(start = 8.dp))
                        }
                        Figures(line.value, if (sort == "Today") line.dayChange else line.gain, if (sort == "Today") line.dayChangePct else line.gainPct, 16)
                    }
                    if (shown) {
                        for (row in entries(view, grouping, line.label).ordered(sort, { it.value }, { it.gain }, { it.today })) {
                            Box(Modifier.padding(start = 22.dp)) { HoldingRow(row, sort) { model.holding = row.holding.id } }
                        }
                    }
                    Hairline()
                }
            }
            if (view.unvalued > 0u) {
                Spacer(Modifier.height(14.dp))
                Text("${view.unvalued} holding${if (view.unvalued == 1u) "" else "s"} without a value ${if (view.unvalued == 1u) "is" else "are"} left out of the totals.",
                     color = Ink.muted, fontSize = 13.sp)
            }
            Spacer(Modifier.height(30.dp))
        }
    }
}

@Composable
private fun Moved(label: String, change: Change?, modifier: Modifier) {
    Stat(label, Format.signedMoney(change?.amount), Format.percent(change?.pct), tone(change?.amount), modifier)
}

/** A value with the gain, or today's change, under it. */
@Composable
private fun Figures(value: Double?, change: Double?, pct: Double?, size: Int) {
    Column(horizontalAlignment = Alignment.End) {
        Text(Format.money(value), color = Ink.text, fontSize = size.sp)
        if (change != null) Text("${Format.signedMoney(change)}  ${Format.percent(pct)}", color = tone(change), fontSize = 12.sp)
    }
}

@Composable
private fun HoldingRow(row: Entry, sort: String, open: () -> Unit) {
    val holding = row.holding
    Row(Modifier.fillMaxWidth().clickable(onClick = open).padding(vertical = 11.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f).padding(end = 12.dp)) {
            Text(holding.name.ifEmpty { holding.key }, color = Ink.text, fontSize = 15.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (holding.name.isNotEmpty() && holding.key.isNotEmpty() && holding.key != holding.name) {
                Text(holding.key, color = Ink.muted, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        if (row.value == null) {
            Text(holding.problem ?: "No value", color = Ink.muted, fontSize = 12.sp, maxLines = 1)
        } else {
            Figures(row.value, if (sort == "Today") row.today else row.gain, if (sort == "Today") row.todayPct else row.gainPct, 15)
        }
    }
}
