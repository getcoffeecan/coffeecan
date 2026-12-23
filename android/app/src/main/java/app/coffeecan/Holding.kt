// A holding's page, to read: what it is worth, a chart of its value, price
// or income, the position and details, what its kind adds, payments to come,
// performance by period, its lots, and what it has paid. Opened over the
// page it was picked on; Edit opens the form.

package app.coffeecan

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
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
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.time.YearMonth
import kotlinx.coroutines.launch
import kotlin.math.abs
import uniffi.coffeecan.Cut
import uniffi.coffeecan.HoldingView
import uniffi.coffeecan.IncomeQuery
import uniffi.coffeecan.PerformanceChart
import uniffi.coffeecan.PerformanceQuery
import uniffi.coffeecan.PortfolioView
import uniffi.coffeecan.income
import uniffi.coffeecan.performance
import uniffi.coffeecan.privateFunds

/** A name and its value on one line of a holding's page. */
private class Fact(val label: String, val value: String, val tint: Color? = null, val open: (() -> Unit)? = null)

private fun percent(value: Double, digits: Int = 2) = "${Format.open(value, digits)}%"

/** The part of a chart inside a range that ends on its last day. */
private fun ranged(chart: PerformanceChart, range: String): PerformanceChart {
    val kept = chart.dates.mapIndexed { index, date -> Point(date, index.toDouble()) }.inRange(range).map { it.value.toInt() }
    return PerformanceChart(kept.map { chart.dates[it] }, kept.map { chart.value[it] }, kept.map { chart.moneyIn[it] },
                            kept.map { chart.income.getOrElse(it) { 0.0 } })
}

@OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
@Composable
fun HoldingPage(model: AppModel, view: PortfolioView, holding: HoldingView) {
    BackHandler { model.holding = null }
    var range by remember { mutableStateOf("All") }
    // The chart picked on the page; before that, the one that goes with the page it was opened from.
    var picked by remember(holding.id) { mutableStateOf<String?>(null) }
    var month by remember(holding.id) { mutableStateOf<Int?>(null) }
    var allPayments by remember(holding.id) { mutableStateOf(false) }
    // A payment being typed on the page, in the table of those received. Development only: PRESET="add_income=1" opens the row.
    var addingPayment by remember(holding.id) { mutableStateOf(model.development && model.preset["add_income"] == "1") }
    var paymentDate by remember(holding.id) { mutableStateOf(Dates.show(java.time.LocalDate.now().toString())) }
    var paymentAmount by remember(holding.id) { mutableStateOf("") }
    var paymentAccount by remember(holding.id) { mutableStateOf<String?>(null) }
    var paymentProblem by remember(holding.id) { mutableStateOf<String?>(null) }
    var savingPayment by remember(holding.id) { mutableStateOf(false) }
    // A lot being typed on the page, under those held. Development only: PRESET="add_lot=1" opens the row.
    var addingLot by remember(holding.id) { mutableStateOf(model.development && model.preset["add_lot"] == "1") }
    var lotQuantity by remember(holding.id) { mutableStateOf("") }
    var lotDate by remember(holding.id) { mutableStateOf(Dates.show(java.time.LocalDate.now().toString())) }
    var lotCost by remember(holding.id) { mutableStateOf("") }
    var lotAccount by remember(holding.id) { mutableStateOf<String?>(null) }
    var lotProblem by remember(holding.id) { mutableStateOf<String?>(null) }
    var savingLot by remember(holding.id) { mutableStateOf(false) }
    val scope = androidx.compose.runtime.rememberCoroutineScope()
    val history = model.shownHistory
    val own = { amount: Double -> "${Format.money(amount)} ${holding.currency}" }
    val sign = if (holding.debt) -1.0 else 1.0
    val gold = holding.key.equals(GoldSymbol, ignoreCase = true)
    val property = holding.priceSource == "manual" && !holding.debt && holding.offPlan == null && holding.assetType.equals("Real estate", ignoreCase = true)

    // A portfolio of this holding alone, for the sums that take a portfolio.
    val alone = remember(view, holding) { view.copy(holdings = listOf(holding), positions = view.positions.filter { it.holdingId == holding.id }) }
    val measured = { from: String?, to: String? -> performance(alone, history, PerformanceQuery(from, to, Cut.HOLDING, emptyList())) }
    val everything = remember(alone, history) { measured(null, null) }
    val row = everything.groups.firstOrNull()?.holdings?.firstOrNull()
    val total = everything.total

    // What it paid in the last twelve months and is expected to pay in the next twelve, in the view currency.
    val months = remember(alone) {
        if (holding.debt) null else income(alone, IncomeQuery(YearMonth.now().minusMonths(12).toString(), 24u, Cut.HOLDING, emptyList(), true))
    }
    val amounts = months?.amounts ?: emptyList()
    val ahead = minOf(12, amounts.size)
    val next = amounts.drop(ahead).sum()

    // The price on each logged day. A bond's is per 1 of face in the log and per 100 on screen.
    val prices = remember(history, holding.id, holding.price, holding.priceDate) {
        val series = history?.unitPrices?.firstOrNull { it.holdingId == holding.id }?.values
        val scale = if (holding.bond != null) 100 else 1
        val logged = if (history == null || series == null || series.size != history.dates.size) emptyList()
        else history.dates.zip(series).mapNotNull { (date, price) -> price?.let { Point(date, it * scale) } }
        // The log has a day's price as it was when the app was first opened that day, or none yet for today. The
        // line ends on the price the page shows, unless that one is itself an older, last known price.
        val price = holding.price
        val today = java.time.LocalDate.now().toString()
        if (price == null || holding.priceDate != null || logged.isEmpty()) logged
        else if (logged.last().date >= today) logged.dropLast(1) + Point(today, price * scale)
        else logged + Point(today, price * scale)
    }
    val charts = buildList {
        if (everything.chart.dates.size > 2) add("Value")
        // The price of a property under construction is a figure of the sums, not one anyone quotes.
        if (prices.size > 2 && holding.offPlan == null) add("Price")
        if (!holding.debt && amounts.any { abs(it) >= 0.5 }) add("Income")
    }
    val wanted = picked ?: if (model.page == "Income") "Income" else "Value"
    val chart = if (wanted in charts) wanted else charts.firstOrNull()

    Column(Modifier.fillMaxSize()) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 10.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            QuietButton("‹ ${model.page}", strong = true) { model.holding = null }
            Spacer(Modifier.weight(1f))
            if (!model.viewOnly) QuietButton("Edit", strong = true) { model.editor = holding.id }
        }
        Hairline()
        PullRefresh(model) {
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp, vertical = 18.dp)) {
            Eyebrow(listOf(holding.assetType, holding.subtype, holding.theme).filter { it.isNotBlank() }.joinToString("  ·  ").ifEmpty { if (holding.debt) "Debt" else "Holding" })
            Spacer(Modifier.height(4.dp))
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                HoldingTile(holding, 30.dp)
                Text(holding.name.ifEmpty { holding.key }, color = Ink.text, fontSize = 24.sp, fontFamily = Display, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.4).sp,
                     maxLines = 2, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis)
            }
            if (holding.name.isNotEmpty() && holding.key.isNotEmpty() && holding.key != holding.name) Text(holding.key, color = Ink.muted, fontSize = 14.sp)
            Spacer(Modifier.height(14.dp))
            Row(verticalAlignment = Alignment.Bottom) {
                Text(Format.money(holding.value), color = Ink.text, fontSize = 40.sp, fontFamily = Display, fontWeight = FontWeight.SemiBold, letterSpacing = (-1.2).sp)
                Text(view.viewCurrency, color = Ink.faint, fontSize = 16.sp, fontWeight = FontWeight.Medium, modifier = Modifier.padding(start = 8.dp, bottom = 8.dp))
            }
            holding.problem?.let { Text(it, color = Ink.alert, fontSize = 13.sp, modifier = Modifier.padding(top = 6.dp)) }
            Spacer(Modifier.height(14.dp))
            val day = holding.dayChange?.times(sign)
            if (holding.debt) {
                Halves({ Stat("Today", Format.signedMoney(day), Format.percent(holding.dayChangePct), tone(day), it) }, { Spacer(it) })
            } else {
                val rate = total.yearly ?: total.simplePct
                Halves({ Stat("Today", Format.signedMoney(day), Format.percent(holding.dayChangePct), tone(day), it) },
                       {
                           // Beside the amount, what it is of the money put in; as on the Mac and the iPhone.
                           val measured = total.lots > 0u
                           val gain = if (measured) total.gain else holding.gain
                           val pct = if (measured) total.simplePct else holding.gainPct
                           Stat(if (measured && Math.abs(total.income) >= 0.5) "Gain, with income" else "Gain", Format.signedMoney(gain),
                                pct?.let { p -> Format.percent(p) } ?: "", tone(gain), it)
                       })
                Spacer(Modifier.height(16.dp))
                Halves({ Stat(if (total.yearly != null) "Return a year" else "Return so far", rate?.let { r -> Format.percent(r) } ?: "–", modifier = it) },
                       {
                           // Beside the amount, what it is of the holding's worth in a year.
                           val worth = holding.value
                           val yearly = if (next > 0.5 && worth != null && worth > 0) next / worth * 100 else null
                           Stat("Income, next 12 months", if (next > 0.5) Format.money(next) else "–",
                                yearly?.let { y -> "${Format.open(y, 1)}%" } ?: "", modifier = it)
                       })
            }

            if (chart != null) {
                Spacer(Modifier.height(26.dp))
                if (charts.size > 1) Row(Modifier.offset(x = (-11).dp)) { for (name in charts) Pill(name, name == chart) { picked = name } } else Eyebrow(chart)
                Spacer(Modifier.height(8.dp))
                when (chart) {
                    "Value" -> {
                        ValueChart(ranged(everything.chart, range))
                        Spacer(Modifier.height(10.dp))
                        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.Center) { for (name in Ranges) Pill(name, name == range) { range = name } }
                    }
                    "Price" -> LineChart(prices, range, { range = it }, scale = true, mark = { Format.openScale(it) }) { "${Format.open(it)} ${if (holding.bond != null) "per 100" else holding.priceCurrency}" }
                    else -> if (months != null) {
                        Row(verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                            val at = month
                            Text(if (at == null) "Next 12 months" else monthName(months.months[at]), color = Ink.muted, fontSize = 13.sp)
                            Text(Format.money(if (at == null) next else amounts[at]), color = Ink.text, fontSize = 15.sp, fontWeight = FontWeight.Medium)
                            Text(if (at == null) "tap a bar" else if (at < ahead) "received" else "expected", color = Ink.faint, fontSize = 12.sp)
                        }
                        Spacer(Modifier.height(10.dp))
                        Bars(amounts, month, ahead) { month = if (month == it) null else it }
                        Row(Modifier.fillMaxWidth().padding(start = BarsMargin)) {
                            months.months.forEachIndexed { index, name ->
                                Text(if (index % 3 == 0) monthName(name, year = false) else "", color = Ink.faint, fontSize = 10.sp, textAlign = TextAlign.Center,
                                     maxLines = 1, softWrap = false, modifier = Modifier.weight(1f))
                            }
                        }
                        Note("The darker bars are what you recorded as received over the last twelve months; the fainter ones are expected.")
                    }
                }
            }

            // How much is held, at what price, and what that comes to.
            Facts("Position", buildList {
                val quantity = holding.quantity
                val plan = holding.offPlan
                when {
                    plan != null && plan.contractPrice > 0 -> add(Fact("Paid so far", "${own(plan.paid)}, ${percent(plan.paid / plan.contractPrice * 100, 1)}"))
                    holding.bond != null -> add(Fact("Face amount", Format.number(quantity, 6)))
                    gold -> add(Fact("Pure gold", if (Format.hidden) Format.dots else "${Format.open(quantity, 3)} oz"))
                    (property || (holding.debt && holding.priceSource == "manual")) && quantity != 1.0 ->
                        add(Fact(if (holding.debt) "Share owed" else "Share owned", percent(quantity * 100)))
                    holding.commitment == null && !(holding.priceSource == "manual" && quantity == 1.0) ->
                        add(Fact(if (holding.priceSource == "ticker") "Shares" else "Quantity", Format.number(quantity, 6)))
                }
                val price = holding.price
                if (plan == null && price != null) {
                    val typed = holding.priceSource == "manual"
                    add(Fact(if (typed) (if (holding.debt) "Balance" else "Value, as typed") else "Price", when {
                        holding.bond != null -> "${Format.open(price * 100)} per 100"
                        typed -> "${Format.number(price)} ${holding.priceCurrency}"
                        else -> "${Format.open(price)} ${holding.priceCurrency}"
                    }))
                }
                add(Fact(if (holding.debt) "Owed" else "Value", "${Format.money(holding.value)} ${view.viewCurrency}"))
                if (!holding.debt) {
                    val paid = holding.lots.mapNotNull { it.costBasis }.sum()
                    if (paid > 0) {
                        add(Fact("Cost", own(paid)))
                        if ((holding.priceSource == "ticker" || holding.priceSource == "formula") && quantity > 0 && !Format.hidden) {
                            add(Fact("Average cost", "${Format.open(paid / quantity)} ${holding.currency}"))
                        }
                    }
                    holding.gain?.let { add(Fact("Gain on price", "${Format.signedMoney(it)}  ${Format.percent(holding.gainPct)}", tone(it))) }
                    row?.measure?.income?.takeIf { abs(it) >= 0.5 }?.let { add(Fact("Income received or counted", Format.money(it))) }
                }
                day?.let { add(Fact("Today", "${Format.signedMoney(it)}  ${Format.percent(holding.dayChangePct)}", tone(it))) }
            })

            // What it is, where it is held and how it is priced.
            Facts("Details", buildList {
                val accounts = holding.lots.map { it.account }.filter { it.isNotEmpty() }.distinct().sorted()
                val owners = holding.lots.map { it.owner }.filter { it.isNotEmpty() }.distinct().sorted()
                if (accounts.isNotEmpty()) add(Fact(if (accounts.size == 1) "Account" else "Accounts", accounts.joinToString(", ")))
                if (owners.isNotEmpty()) add(Fact(if (owners.size == 1) "Owner" else "Owners", owners.joinToString(", ")))
                add(Fact("Priced by", when (holding.priceSource) {
                    "ticker" -> "Google Finance"
                    "formula" -> "A formula in the spreadsheet"
                    "estimated" -> "Estimated from cost to maturity"
                    "manual" -> "Typed by hand"
                    else -> "No price yet"
                }))
                if (holding.priceSource == "ticker") holding.asOf?.let { add(Fact("Last trade", it)) }
                if (holding.priceSource == "manual" && holding.bond == null) add(Fact("Last checked", holding.reviewed?.let(Dates::show) ?: "Not since it was entered"))
                if (holding.currency != view.viewCurrency) add(Fact("Currency", holding.currency))
                holding.yieldPct?.takeIf { !holding.debt && it > 0 }?.let { add(Fact("Yield entered", percent(it, 3))) }
                holding.dividend?.let { add(Fact("Dividend a share, a year", "${Format.open(it, 4)} ${holding.currency}")) }
                if (holding.payMonths.isNotEmpty() && holding.payMonths.size < 12) {
                    val names = listOf("Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec")
                    add(Fact("Pays in", holding.payMonths.joinToString(" ") { names[it.toInt() - 1] }))
                }
                if (holding.taxKind.isNotEmpty()) add(Fact("Income taxed as", holding.taxKind.replaceFirstChar { it.uppercase() }))
                if (holding.countsAs.isNotEmpty()) add(Fact("Counts as", holding.countsAs.joinToString(", ") { "${it.label} ${percent(it.pct, 1)}" }))
                if (holding.notInvestable) add(Fact("Target plans", "Left out"))
            })

            // The loans on a property, and what is left of it after them.
            val secured = {
                val loans = view.holdings.filter { it.debt && it.securedBy == holding.id }
                val owed = loans.mapNotNull { it.value }.sum()
                loans.map { loan -> Fact("Loan: ${loan.name.ifEmpty { loan.key }}", Format.money(loan.value)) { model.holding = loan.id } } + buildList {
                    val value = holding.value
                    if (owed > 0 && value != null) {
                        add(Fact("Equity", "${Format.money(value - owed)} ${view.viewCurrency}"))
                        if (value > 0) add(Fact("Loan to value", percent(owed / value * 100, 0)))
                    }
                }
            }
            // The facts only this kind of holding has.
            val bond = holding.bond
            val plan = holding.offPlan
            val special: Pair<String, List<Fact>>? = when {
                bond != null -> "Bond" to buildList {
                    bond.maturityDate?.let { add(Fact("Matures", Dates.show(it))) }
                    bond.couponPct?.let { add(Fact("Coupon", percent(it, 3))) }
                    bond.couponFrequency?.let { add(Fact("Coupons a year", plain(it))) }
                    if (bond.identifier.isNotEmpty()) add(Fact("Identifier", bond.identifier))
                    if (holding.priceSource == "estimated" && bond.couponPct == null) holding.yieldPct?.let { add(Fact("Rate", "${percent(it, 3)} a year")) }
                }
                plan != null -> "Under construction" to buildList {
                    add(Fact("Contract price", own(plan.contractPrice)))
                    add(Fact("Worth now, the whole of it", plan.fullValue?.let(own) ?: "–"))
                    add(Fact("Paid toward the price", own(plan.paid)))
                    add(Fact("Still to pay", own(plan.unpaid)))
                    val fees = holding.lots.filter { it.fee }.mapNotNull { it.costBasis }.sum()
                    val later = holding.scheduled.filter { it.fee }.mapNotNull { it.costBasis }.sum()
                    if (fees > 0) add(Fact("Fees and taxes paid, on top", own(fees)))
                    if (later > 0) add(Fact("Fees and taxes still to come", own(later)))
                    plan.fullValue?.let { add(Fact("Counted at: worth less what is to pay", own(it - plan.unpaid))) }
                    addAll(secured())
                }
                holding.commitment != null -> privateFunds(alone).funds.firstOrNull()?.measure?.let { fund ->
                    val times = { value: Double? -> value?.let { String.format("%.2fx", it) } ?: "–" }
                    "Private fund" to listOf(
                        Fact("Committed", Format.money(fund.commitment)), Fact("Paid in", Format.money(fund.called)),
                        Fact("Still to be called", if (fund.unfunded >= 0.5) Format.money(fund.unfunded) else "–"),
                        Fact("Paid back", if (fund.distributed >= 0.5) Format.money(fund.distributed) else "–"),
                        Fact("Multiple, value and paid back", times(fund.tvpi)), Fact("Multiple, paid back alone", times(fund.dpi)),
                        Fact("A year, by the dates of calls", fund.irrPct?.let { Format.percent(it) } ?: "–"))
                }
                holding.debt -> "Debt" to buildList {
                    holding.yieldPct?.let { add(Fact("Interest rate", percent(it, 3))) }
                    view.holdings.firstOrNull { it.id == holding.securedBy }?.let { security ->
                        add(Fact("Secured by", security.name.ifEmpty { security.key }) { model.holding = security.id })
                    }
                    val borrowed = holding.lots.mapNotNull { it.costBasis }.sum()
                    if (borrowed > 0) add(Fact("Original amount", own(borrowed)))
                    holding.lots.mapNotNull { it.purchaseDate }.minOrNull()?.let { add(Fact("Started", Dates.show(it))) }
                }
                property -> "Property" to buildList {
                    holding.incomeMonthly?.takeIf { it > 0 }?.let { add(Fact("Net income a month", own(it))) }
                    addAll(secured())
                }
                else -> null
            }
            special?.takeIf { it.second.isNotEmpty() }?.let { Facts(it.first, it.second) }
            if (holding.notes.isNotEmpty()) Notes(holding.notes, holding.id, !(model.development && model.preset["notes"] == "0"))

            if (holding.scheduled.isNotEmpty()) {
                Section(if (plan != null) "Payments still to come" else "Calls still to come")
                for (lot in holding.scheduled) {
                    Entry(lot.purchaseDate?.let(Dates::show) ?: "No date",
                          listOf(lot.note, if (lot.fee) "on top of the price" else "", lot.account.ifEmpty { lot.owner }).filter { it.isNotEmpty() }.joinToString("  ·  "),
                          lot.costBasis?.let(own) ?: "–")
                    Hairline()
                }
            }

            if (!holding.debt && total.lots > 0u) {
                Section("Performance")
                for (period in Periods) {
                    val measure = if (period == "All") total else remember(alone, history, period) { measured(periodStart(period), periodEnd(period)).total }
                    Entry(when (period) {
                        "1M" -> "1 month"
                        "3M" -> "3 months"
                        "1Y" -> "1 year"
                        "3Y" -> "3 years"
                        "All" -> "Since it was bought"
                        else -> period
                    }, measure.since?.let { "from ${Dates.show(it)}" } ?: "", Format.signedMoney(measure.gain),
                    listOfNotNull(measure.simplePct?.let { Format.percent(it) }, measure.yearly?.let { "${Format.percent(it)} a year" }).joinToString("  ·  "),
                    tone(measure.gain), strong = period == "All")
                    Minis("Start and added" to Format.money(measure.moneyIn))
                    Hairline()
                }
                Note("A period starts from what the holding was worth on its first day, by the logged history, and adds what was bought since. The return weighs each amount by its date, and counts income where it is recorded or entered.")
            }

            if (holding.lots.isNotEmpty()) {
                val units = holding.commitment == null && plan == null && !(holding.priceSource == "manual" && holding.quantity == 1.0) && !property && !holding.debt
                val title = when {
                    holding.commitment != null -> "Capital calls"
                    plan != null -> "Payments made"
                    gold -> "Items"
                    holding.lots.size == 1 -> "1 lot"
                    else -> "${holding.lots.size} lots"
                }
                // A tap on a heading orders the lots by it, another turns the order round (as Holding.swift on a
                // phone): the first heading is the day bought, oldest first to begin with; the other the value.
                // Until one is tapped the latest stand first. A lot without the figure comes last either way.
                var lotSort by remember(holding.id) { mutableStateOf(model.preset["lotsort"].takeIf { model.development }) }
                var lotAscending by remember(holding.id) { mutableStateOf(lotSort == "date") }
                Spacer(Modifier.height(28.dp))
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
                    for ((column, words) in listOf("date" to title, "value" to if (holding.debt) "Owed" else "Value")) {
                        Eyebrow((if (lotSort == column) (if (lotAscending) "↑ " else "↓ ") else "") + words,
                                Modifier.clickable {
                                    if (lotSort == column) lotAscending = !lotAscending else { lotSort = column; lotAscending = column == "date" }
                                }.padding(vertical = 8.dp))
                    }
                }
                Hairline()
                val figure: (uniffi.coffeecan.LotView) -> Double? = { lot ->
                    if (lotSort == "date") lot.purchaseDate?.let { runCatching { java.time.LocalDate.parse(it).toEpochDay().toDouble() }.getOrNull() }
                    else if (lot.fee) null
                    else row?.lots?.firstOrNull { it.lotId == lot.id }?.value
                        ?: holding.value?.takeIf { holding.quantity != 0.0 }?.let { it * (lot.quantity ?: 0.0) / holding.quantity }
                }
                val ordered = if (lotSort == null) holding.lots.sortedByDescending { it.purchaseDate ?: "" } else {
                    val (with, without) = holding.lots.partition { figure(it) != null }
                    (if (lotAscending) with.sortedBy { figure(it) } else with.sortedByDescending { figure(it) }) + without
                }
                for (lot in ordered) {
                    val found = row?.lots?.firstOrNull { it.lotId == lot.id }
                    val measure = found?.measure
                    val parts = buildList {
                        if (lot.fee) add("fee or tax")
                        lot.pieces?.let { add("${plain(it.count)} × ${plain(it.weight)} ${it.unit}, ${plain(it.karat)}k") }
                        if (units && lot.pieces == null) lot.quantity?.let { add("${Format.number(it, 6)} ${if (bond != null) "face" else "units"}") }
                        if (lot.account.isNotEmpty()) add(lot.account) else if (lot.owner.isNotEmpty()) add(lot.owner)
                        if (lot.note.isNotEmpty()) add(lot.note)
                        when (found?.reason) {
                            "no_date" -> add("no purchase date, so no return")
                            "no_cost" -> add("no cost, so no return")
                            else -> {}
                        }
                    }
                    Entry(lot.purchaseDate?.let(Dates::show) ?: "No date", parts.joinToString("  ·  "),
                          if (found != null) Format.money(found.value) else lot.costBasis?.let(own) ?: "",
                          if (measure != null && !holding.debt) "${Format.signedMoney(measure.gain)}  ${measure.simplePct?.let { Format.percent(it) } ?: ""}" else "",
                          tone(measure?.gain))
                    Minis(*listOfNotNull((if (holding.debt) "Amount" else "Cost") to (lot.costBasis?.let(own) ?: "–"),
                                         measure?.yearly?.let { "A year" to Format.percent(it) }).toTypedArray())
                    Hairline()
                }
                // Whether a lot can be typed here, and what it asks for, is the core's to say (form.rs lot_ask).
                val lotAsk = if (model.viewOnly) uniffi.coffeecan.LotAsk.NONE
                             else remember(holding, view.holdings) { uniffi.coffeecan.formLotAsk(holding, view.holdings, Dates.forCore) }
                if (lotAsk != uniffi.coffeecan.LotAsk.NONE && !addingLot) Row(Modifier.offset(x = (-10).dp)) {
                    QuietButton("Add a lot", strong = true) { addingLot = true; lotProblem = null }
                }
                if (lotAsk != uniffi.coffeecan.LotAsk.NONE && addingLot) {
                    val heldIn = holding.lots.map { it.account }.filter { it.isNotEmpty() }.distinct()
                    // The account the new lot goes in: the one picked, or where the last lot is.
                    val into = lotAccount ?: holding.lots.lastOrNull()?.account ?: ""
                    val face = lotAsk == uniffi.coffeecan.LotAsk.FACE
                    Row(Modifier.padding(top = 10.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Field(if (face) "Face amount" else "Quantity", lotQuantity, if (face) "10,000" else "1", Modifier.weight(1f), Typing.Number, autofocus = true) { lotQuantity = it }
                        Field("Bought", lotDate, Dates.show("2024-03-15"), Modifier.weight(1f), Typing.Date) { lotDate = it }
                    }
                    Row(Modifier.padding(vertical = 8.dp)) {
                        Field(if (holding.currency.isEmpty()) "Total cost" else "Total cost, ${holding.currency}", lotCost, "Optional",
                              Modifier.weight(1f), Typing.Number) { lotCost = it }
                    }
                    if (heldIn.size > 1 || (heldIn.size == 1 && holding.lots.any { it.account.isEmpty() }))
                        androidx.compose.foundation.layout.FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                            for (name in heldIn) Chip(name, into == name) { lotAccount = name }
                            Chip("No account", into.isEmpty()) { lotAccount = "" }
                        }
                    lotProblem?.let { Text(it, color = Ink.alert, fontSize = 13.sp, modifier = Modifier.padding(top = 6.dp)) }
                    Row(Modifier.fillMaxWidth().padding(vertical = 8.dp), horizontalArrangement = Arrangement.End, verticalAlignment = Alignment.CenterVertically) {
                        QuietButton("Cancel") { if (!savingLot) { addingLot = false; lotProblem = null } }
                        PrimaryButton("Add", enabled = !savingLot) {
                            val read = uniffi.coffeecan.formWithLot(holding, view.holdings, lotQuantity, lotDate, lotCost, into, Dates.forCore)
                            val changing = read.update
                            if (read.problem != null) lotProblem = read.problem
                            else if (changing != null) {
                                savingLot = true
                                lotProblem = null
                                scope.launch {
                                    try {
                                        model.saveHolding(holding.id, changing.changes, changing.lotEdits, changing.newLots, changing.deletedLots)
                                        addingLot = false
                                        lotQuantity = ""
                                        lotCost = ""
                                        lotAccount = null
                                    } catch (error: Exception) {
                                        lotProblem = words(error)
                                    }
                                    savingLot = false
                                }
                            }
                        }
                    }
                    Hairline()
                }
            }

            // A payment can be typed here: the spreadsheet can be changed, and the holding is one that can pay.
            val canAddPayment = !model.viewOnly && !holding.debt && holding.offPlan == null && !holding.subtype.equals("Physical cash", ignoreCase = true)
            if (!holding.debt && (next > 0.5 || holding.distributions.isNotEmpty() || canAddPayment)) {
                Section(if (holding.commitment != null) "Distributions received" else "Payments received")
                if (canAddPayment && !addingPayment) Row(Modifier.offset(x = (-10).dp)) {
                    QuietButton("Add income", strong = true) { addingPayment = true; paymentProblem = null }
                }
                if (addingPayment) {
                    // The accounts it is held in. With more than one, the payment asks which was paid.
                    val heldIn = holding.lots.map { it.account }.filter { it.isNotEmpty() }.distinct()
                    val paid = paymentAccount ?: heldIn.singleOrNull() ?: ""
                    Row(Modifier.padding(vertical = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Field("Date", paymentDate, Dates.show("2026-09-15"), Modifier.weight(1f), Typing.Date) { paymentDate = it }
                        Field(if (holding.currency.isEmpty()) "Amount" else "Amount, ${holding.currency}", paymentAmount, "In total",
                              Modifier.weight(1f), Typing.Number, autofocus = true) { paymentAmount = it }
                    }
                    if (heldIn.size > 1) androidx.compose.foundation.layout.FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        for (name in heldIn) Chip(name, paid == name) { paymentAccount = name }
                        Chip("No account", paid.isEmpty()) { paymentAccount = "" }
                    }
                    paymentProblem?.let { Text(it, color = Ink.alert, fontSize = 13.sp, modifier = Modifier.padding(top = 6.dp)) }
                    Row(Modifier.fillMaxWidth().padding(vertical = 8.dp), horizontalArrangement = Arrangement.End, verticalAlignment = Alignment.CenterVertically) {
                        QuietButton("Cancel") { if (!savingPayment) { addingPayment = false; paymentProblem = null } }
                        PrimaryButton("Add", enabled = !savingPayment) {
                            val read = uniffi.coffeecan.formWithPayment(holding, view.holdings, paymentDate, paymentAmount, paid, Dates.forCore)
                            val problem = read.problem
                            if (problem != null) paymentProblem = problem
                            else {
                                savingPayment = true
                                paymentProblem = null
                                scope.launch {
                                    try {
                                        model.saveDistributions(holding.id, read.payments)
                                        addingPayment = false
                                        paymentAmount = ""
                                        paymentAccount = null
                                    } catch (error: Exception) {
                                        paymentProblem = words(error)
                                    }
                                    savingPayment = false
                                }
                            }
                        }
                    }
                    Hairline()
                }
                if (holding.distributions.isEmpty() && !canAddPayment) Note("None recorded yet.")
                val received = holding.distributions.sortedByDescending { it.date }
                for (paid in if (allPayments) received else received.take(6)) {
                    Entry(Dates.show(paid.date), listOf(paid.kind, paid.note).filter { it.isNotBlank() }.joinToString("  ·  "), own(paid.amount))
                    Hairline()
                }
                if (received.size > 6 && !allPayments) Aside("Show all ${received.size}", strong = false) { allPayments = true }
            }
            Spacer(Modifier.height(30.dp))
        }
        }
    }
}

/** What the user keeps with the holding, open until its heading is pressed. Web and mail addresses in it open. */
@Composable
private fun Notes(notes: String, id: String, startOpen: Boolean) {
    var open by remember(id) { mutableStateOf(startOpen) }
    Spacer(Modifier.height(28.dp))
    Row(Modifier.fillMaxWidth().clickable { open = !open }.padding(bottom = 8.dp), verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        Eyebrow("Notes")
        Text(if (open) "\u25B4" else "\u25BE", color = Ink.muted, fontSize = 12.sp)
    }
    Hairline()
    if (!open) return
    val links = remember(notes) {
        (android.util.Patterns.WEB_URL.toRegex().findAll(notes).filter { it.value.startsWith("http://", true) || it.value.startsWith("https://", true) }
            .map { Triple(it.range.first, it.range.last + 1, it.value) } +
         android.util.Patterns.EMAIL_ADDRESS.toRegex().findAll(notes).map { Triple(it.range.first, it.range.last + 1, "mailto:${it.value}") }).toList()
    }
    val text = remember(notes, links) {
        androidx.compose.ui.text.buildAnnotatedString {
            append(notes)
            for ((from, to, address) in links) {
                addStyle(androidx.compose.ui.text.SpanStyle(textDecoration = androidx.compose.ui.text.style.TextDecoration.Underline), from, to)
                addStringAnnotation("link", address, from, to)
            }
        }
    }
    val opener = androidx.compose.ui.platform.LocalUriHandler.current
    androidx.compose.foundation.text.ClickableText(
        text, Modifier.fillMaxWidth().padding(vertical = 12.dp),
        style = androidx.compose.ui.text.TextStyle(color = Ink.text, fontSize = 14.sp, lineHeight = 21.sp)) { at ->
        text.getStringAnnotations("link", at, at).firstOrNull()?.let { runCatching { opener.openUri(it.item) } }
    }
}

/** A titled list of facts. */
@Composable
private fun Facts(title: String, rows: List<Fact>) {
    if (rows.isEmpty()) return
    Section(title)
    for (fact in rows) {
        Row(Modifier.fillMaxWidth().then(if (fact.open != null) Modifier.clickable(onClick = fact.open) else Modifier).padding(vertical = 10.dp),
            horizontalArrangement = Arrangement.SpaceBetween) {
            Text(fact.label, color = Ink.muted, fontSize = 13.sp, modifier = Modifier.weight(1f, fill = false).padding(end = 16.dp))
            Text(fact.value + if (fact.open != null) "  ›" else "", color = fact.tint ?: Ink.text, fontSize = 14.sp, textAlign = TextAlign.End)
        }
        Hairline()
    }
}
