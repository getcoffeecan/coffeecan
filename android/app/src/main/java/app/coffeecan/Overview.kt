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
private data class Part(val holding: HoldingView, val value: Double?, val gain: Double?, val gainPct: Double?,
                         val today: Double?, val todayPct: Double?)

private fun entry(holding: HoldingView) =
    Part(holding, holding.value, holding.gain, holding.gainPct, holding.dayChange, holding.dayChangePct)

private val Groupings = listOf("Asset type", "Subtype", "Theme", "Account", "Owner", "Tax", "Holding")
private val Sorts = listOf("Value", "Gain", "Gain %", "Today", "Today %", "Name")

private fun lines(view: PortfolioView, grouping: String): List<Line> = when (grouping) {
    "Subtype" -> view.bySubtype
    "Theme" -> view.byTheme
    "Account" -> view.byAccount
    "Owner" -> view.byOwner
    "Tax" -> view.byTax
    else -> view.byType
}

/** What a group's line is made of. */
private fun entries(view: PortfolioView, grouping: String, label: String): List<Part> = when (grouping) {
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
            byId[part.holdingId]?.let { Part(it, part.value, part.gain, part.gainPct, part.dayChange, part.dayChangePct) }
        }
    }
}

/** Largest first by the chosen figure; what has no such figure comes last. */
private fun <T> List<T>.ordered(sort: String, value: (T) -> Double?, gain: (T) -> Double?, gainPct: (T) -> Double?, today: (T) -> Double?, todayPct: (T) -> Double?, name: (T) -> String): List<T> {
    // By what heads each row, A to Z.
    if (sort == "Name") return sortedWith(compareBy(String.CASE_INSENSITIVE_ORDER) { name(it) })
    val figure = when (sort) {
        "Gain" -> gain
        "Gain %" -> gainPct
        "Today" -> today
        "Today %" -> todayPct
        else -> value
    }
    return sortedWith(compareBy<T> { figure(it) == null }.thenByDescending { figure(it) ?: 0.0 })
}

/** What to call the group of things that have no label of the kind grouped by: the same words on every page. */
fun unnamed(grouping: String) = Dimension.entries.firstOrNull { it.title == grouping }?.unlabelled ?: "No ${grouping.lowercase()}"

@Composable
fun Overview(model: AppModel, view: PortfolioView) {
    var range by remember { mutableStateOf(model.remembered("range", "1Y")) }
    var grouping by remember { mutableStateOf(model.remembered("grouping", "Asset type")) }
    var sort by remember { mutableStateOf(model.remembered("sort", "Value")) }
    var open by remember { mutableStateOf(setOf<String>()) }
    var search by remember { mutableStateOf("") }

    Screen(model, "Overview") {
            // Nothing held yet: a file is the quicker and the more exact way in.
            if (view.holdings.isEmpty() && model.view?.holdings?.isEmpty() == true && !model.viewOnly && !model.sample) {
                Text("Start with a file from your broker or bank: it brings in an account's holdings with their dates and costs.",
                     color = Ink.muted, fontSize = 13.sp, lineHeight = 18.sp)
                Spacer(Modifier.height(12.dp))
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    PrimaryButton("Import from a file") { model.openImport() }
                    QuietButton("Add a holding by hand", strong = true) { if (License.readOnly) License.offering = true else model.editor = "new" }
                }
                Spacer(Modifier.height(26.dp))
            }
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Eyebrow("Net worth")
                // How old the figures are: the last time the spreadsheet was read.
                val updated = remember(view, model.working) { model.updatedText() }
                if (updated != null) Text(updated, color = Ink.faint, fontSize = 12.sp)
            }
            Row(verticalAlignment = Alignment.Bottom) {
                Text(Format.money(view.total.value), color = Ink.text, fontSize = 46.sp, fontFamily = Display, fontWeight = FontWeight.SemiBold, letterSpacing = (-1.6).sp)
                Text(view.viewCurrency, color = Ink.faint, fontSize = 18.sp, fontWeight = FontWeight.Medium,
                     modifier = Modifier.padding(start = 10.dp, bottom = 9.dp))
            }
            Spacer(Modifier.height(14.dp))
            Halves(
                { Stat(if (view.total.dayChangePartial) "Today, priced holdings" else "Today", Format.signedMoney(view.total.dayChange),
                       Format.percent(view.total.dayChangePct), tone(view.total.dayChange), it) },
                { Stat("Total gain", Format.signedMoney(view.total.gain), Format.percent(view.total.gainPct), tone(view.total.gain), it) },
            )
            if (view.debts != 0.0) {
                Spacer(Modifier.height(16.dp))
                Halves({ Stat("Assets", Format.money(view.assets), modifier = it) }, { Stat("Debts", Format.money(view.debts), modifier = it) })
            }

            Spacer(Modifier.height(26.dp))
            val history = model.shownHistory
            if (history == null && model.historyMissing) {
                Text(if (model.historyProblem.isEmpty()) "The history could not be read just now."
                     else "The history could not be read just now: ${model.historyProblem}", color = Ink.muted, fontSize = 13.sp, modifier = Modifier.padding(vertical = 40.dp))
            } else {
                // The line ends at the figure in the headline: today's logged value is from the first look of the day.
                val today = java.time.LocalDate.now().toString()
                val logged = history?.dates?.zip(history.netWorth, ::Point) ?: emptyList()
                val points = logged.filter { it.date < today } + Point(today, view.total.value)
                // While the history is read the chart and the gains keep their place, empty: the page does not jump.
                LineChart(points, range, { range = it; model.remember("range", it) }, loading = history == null, scale = true)
                // What the assets gained, not how far net worth moved: money put in is no gain. Past prices
                // are the same whoever owns the holding, so they come from the whole history.
                val whole = model.history
                val recap = remember(view, whole) { if (history == null) null else uniffi.coffeecan.gains(view, whole) }
                if (recap == null || listOfNotNull(recap.week, recap.month, recap.yearToDate, recap.year).isNotEmpty()) {
                    Spacer(Modifier.height(16.dp))
                    Hairline()
                    Spacer(Modifier.height(16.dp))
                    Halves({ Moved("Gain, 1 week", recap?.week, it) }, { Moved("Gain, 1 month", recap?.month, it) })
                    Spacer(Modifier.height(16.dp))
                    Halves({ Moved("Gain, this year", recap?.yearToDate, it) }, { Moved("Gain, 1 year", recap?.year, it) })
                    Spacer(Modifier.height(16.dp))
                    Hairline()
                }
            }

            Spacer(Modifier.height(18.dp))
            // What is typed to find holdings by. While there is something, the holdings that match are listed, ungrouped.
            FindOrGroup(search, { search = it }) {
                GroupBy(Groupings, grouping) { name -> grouping = name; open = setOf(); model.remember("grouping", name) }
            }
            Spacer(Modifier.height(10.dp))
            Row(Modifier.fillMaxWidth().padding(vertical = 4.dp), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
                // A tap on the first heading orders by name, as a tap on the other moves through the figures.
                Eyebrow(grouping + if (sort == "Name") "  ↑" else "", Modifier.clickable {
                    sort = if (sort == "Name") "Value" else "Name"
                    model.remember("sort", sort)
                }.padding(vertical = 6.dp))
                // A tap moves to the next thing to sort by.
                // Today in money says so, beside today %.
                Eyebrow("By ${sort.lowercase()}${if (sort == "Today") " " + currencySign(view.viewCurrency) else ""}", Modifier.clickable {
                    sort = Sorts[(Sorts.indexOf(sort) + 1) % Sorts.size]
                    model.remember("sort", sort)
                }.padding(vertical = 6.dp, horizontal = 4.dp))
            }
            Hairline()

            if (grouping == "Holding" || search.isNotBlank()) {
                val found = view.holdings.filter { it.matches(search) }
                for (row in found.map(::entry).ordered(sort, { it.value }, { it.gain }, { it.gainPct }, { it.today }, { it.todayPct }, { it.holding.rowTitle })) {
                    HoldingRow(row, sort) { model.holding = row.holding.id }
                    Hairline()
                }
                if (found.isEmpty()) Text("Nothing matches ${search.trim()}.", color = Ink.muted, fontSize = 13.sp, modifier = Modifier.padding(vertical = 14.dp))
            } else {
                for (line in lines(view, grouping).ordered(sort, { it.value }, { it.gain }, { it.gainPct }, { it.dayChange }, { it.dayChangePct }, { it.label.ifEmpty { unnamed(grouping) } })) {
                    val shown = line.label in open
                    Row(Modifier.fillMaxWidth().clickable { open = if (shown) open - line.label else open + line.label }.padding(vertical = 13.dp),
                        verticalAlignment = Alignment.CenterVertically) {
                        Text(if (shown) "⌄" else "›", color = Ink.faint, fontSize = 16.sp, modifier = Modifier.width(22.dp))
                        Row(Modifier.weight(1f).padding(end = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                            Text(line.label.ifEmpty { unnamed(grouping) }, color = Ink.text, fontSize = 17.sp, fontWeight = FontWeight.Medium,
                                 maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
                            Text("${line.holdings}", color = Ink.faint, fontSize = 14.sp, modifier = Modifier.padding(start = 8.dp))
                        }
                        Figures(line.value, if (sort.startsWith("Today")) line.dayChange else line.gain, if (sort.startsWith("Today")) line.dayChangePct else line.gainPct, 16)
                    }
                    if (shown) {
                        for (row in entries(view, grouping, line.label).ordered(sort, { it.value }, { it.gain }, { it.gainPct }, { it.today }, { it.todayPct }, { it.holding.rowTitle })) {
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
private fun HoldingRow(row: Part, sort: String, open: () -> Unit) {
    val holding = row.holding
    Row(Modifier.fillMaxWidth().clickable(onClick = open).padding(vertical = 11.dp), verticalAlignment = Alignment.CenterVertically) {
        HoldingTile(holding, 30.dp)
        Column(Modifier.weight(1f).padding(start = 10.dp, end = 12.dp)) {
            Text(holding.rowTitle, color = Ink.text, fontSize = 15.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (holding.symbolLeads) {
                Text(holding.rowUnder, color = Ink.muted, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            } else if (holding.name.isNotEmpty() && holding.key.isNotEmpty() && holding.key != holding.name) {
                Text(holding.key, color = Ink.muted, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
        if (row.value == null) {
            Text(holding.problem ?: "No value", color = Ink.muted, fontSize = 12.sp, maxLines = 1)
        } else {
            Figures(row.value, if (sort.startsWith("Today")) row.today else row.gain, if (sort.startsWith("Today")) row.todayPct else row.gainPct, 15)
        }
    }
}
