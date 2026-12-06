// Three smaller pages: the US federal tax estimate, private funds, and what
// has been sold.

package app.coffeecan

import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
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
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.abs
import kotlinx.coroutines.launch
import uniffi.coffeecan.ClosedCut
import uniffi.coffeecan.ClosedMeasure
import uniffi.coffeecan.ClosedRow
import uniffi.coffeecan.PortfolioView
import uniffi.coffeecan.PrivateMeasure
import uniffi.coffeecan.TaxEstimate
import uniffi.coffeecan.TaxInputs
import uniffi.coffeecan.ClosedFilter
import uniffi.coffeecan.closedReport
import uniffi.coffeecan.privateFunds
import uniffi.coffeecan.taxEstimate

/** A page's large figure, with what it is beside it. */
@Composable
fun Headline(figure: String, what: String, detail: String, color: Color = Ink.text) {
    Row(verticalAlignment = Alignment.Bottom) {
        Text(figure, color = color, fontSize = 46.sp, fontFamily = Display, fontWeight = FontWeight.SemiBold, letterSpacing = (-1.6).sp, maxLines = 1)
        Column(Modifier.padding(start = 12.dp, bottom = 8.dp)) {
            Text(what, color = Ink.muted, fontSize = 16.sp, fontWeight = FontWeight.Medium)
            if (detail.isNotEmpty()) Text(detail, color = Ink.faint, fontSize = 13.sp)
        }
    }
}

/** Figures under a headline, two to a line. */
@Composable
fun Stats(vararg figures: Pair<String, String>) {
    Column(Modifier.padding(top = 14.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
        for (pair in figures.toList().chunked(2)) {
            Row(Modifier.fillMaxWidth()) {
                for ((label, value) in pair) Stat(label, value, modifier = Modifier.weight(1f))
                if (pair.size == 1) Spacer(Modifier.weight(1f))
            }
        }
    }
}

/** Small labelled figures under a row, in place of a table's columns. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun Minis(vararg figures: Pair<String, String>, inset: Boolean = false) {
    FlowRow(Modifier.padding(start = if (inset) 22.dp else 0.dp, bottom = 10.dp), horizontalArrangement = Arrangement.spacedBy(16.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp)) {
        for ((label, value) in figures) {
            Row(horizontalArrangement = Arrangement.spacedBy(5.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(label.uppercase(), color = Ink.faint, fontSize = 10.sp, letterSpacing = 0.8.sp)
                Text(value, color = Ink.muted, fontSize = 13.sp)
            }
        }
    }
}

private fun rate(percent: Double?): String = percent?.let { "${Format.open(it, 1)}%" } ?: "–"

// MARK: Taxes

@Composable
fun TaxesPage(model: AppModel, view: PortfolioView) {
    val saved = view.taxInputs
    val text = { value: Double -> if (value == 0.0) "" else plain(value) }
    var status by remember(saved) { mutableStateOf(saved.filingStatus.ifEmpty { "single" }) }
    var earned by remember(saved) { mutableStateOf(text(saved.earned)) }
    var spouseEarned by remember(saved) { mutableStateOf(text(saved.spouseEarned)) }
    var earnedForeign by remember(saved) { mutableStateOf(saved.earnedForeign) }
    var spouseForeign by remember(saved) { mutableStateOf(saved.spouseEarnedForeign) }
    var shortGains by remember(saved) { mutableStateOf(text(saved.shortTermGains)) }
    var longGains by remember(saved) { mutableStateOf(text(saved.longTermGains)) }
    var deduction by remember(saved) { mutableStateOf(saved.deduction?.let(::plain) ?: "") }
    var saving by remember { mutableStateOf(false) }
    var problem by remember { mutableStateOf<String?>(null) }
    val scope = rememberCoroutineScope()
    val joint = status == "joint"
    val inputs = TaxInputs(status, parseNumber(earned) ?: 0.0, if (joint) parseNumber(spouseEarned) ?: 0.0 else 0.0, earnedForeign, joint && spouseForeign,
                           parseNumber(shortGains) ?: 0.0, parseNumber(longGains) ?: 0.0, parseNumber(deduction))
    val result = remember(view, inputs) { taxEstimate(view, inputs, true) }
    val income = result.income

    Screen(model, "Taxes") {
        Eyebrow("${result.year} · US federal · an estimate")
        Headline(Format.money(result.totalTax), "federal tax", "on a year at today's income")
        Stats("Of all income" to rate(result.effectivePct), "On the next dollar" to rate(result.marginalPct), "Income after tax" to Format.money(result.netIncome))
        Spacer(Modifier.height(10.dp))
        Note("An estimate, not a tax return. It covers the income tax brackets, the lower rates on long-term gains and qualified dividends, the net investment income tax and the foreign earned income exclusion. State tax, payroll tax, the alternative minimum tax and credits are left out.")
        Note("Portfolio income is the next 12 months from the Income view, for taxable accounts only. Earned income and realised gains are what you type below.")
        if (view.viewCurrency != "USD") Note("Amounts are in ${view.viewCurrency} and are read as if they were dollars. Switch the view currency to USD for a figure that means something.")

        Section("Your figures")
        Spacer(Modifier.height(12.dp))
        if (model.hideBalances) {
            Text("Hidden while balances are hidden.", color = Ink.muted, fontSize = 13.sp)
        } else {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Chips {
                    Chip("Single", status == "single") { status = "single" }
                    Chip("Married filing jointly", joint) { status = "joint" }
                    Chip("Head of household", status == "head") { status = "head" }
                }
                Field(if (joint) "Your earned income" else "Earned income", earned, "Wages for the year, before tax", typing = Typing.Number) { earned = it }
                Chips { Chip("Earned abroad", earnedForeign) { earnedForeign = !earnedForeign } }
                if (joint) {
                    Field("Spouse's earned income", spouseEarned, "Wages for the year, before tax", typing = Typing.Number) { spouseEarned = it }
                    Chips { Chip("Earned abroad", spouseForeign) { spouseForeign = !spouseForeign } }
                }
                Field("Short-term gain or loss", shortGains, "A loss as -5,000") { shortGains = it }
                Field("Long-term gain or loss", longGains, "A loss as -5,000") { longGains = it }
                Field("Itemised deductions", deduction, "Empty for the standard one", typing = Typing.Number) { deduction = it }
                Hint("Realised in the year: short-term is what you held a year or less, long-term over a year. Type a loss as a negative number.")
                if (inputs != saved && model.viewOnly) {
                    // A viewer may try figures: they are counted above and kept nowhere.
                    Hint("The figures above use what you typed. They are not kept: this profile is shared with you to view.")
                } else if (inputs != saved) {
                    Hint("The figures above already use what you typed. Saving keeps it in your spreadsheet's Settings tab.")
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        PrimaryButton(if (saving) "Saving" else "Save", enabled = !saving) {
                            saving = true
                            problem = null
                            scope.launch {
                                try {
                                    model.setTaxInputs(inputs)
                                } catch (error: Exception) {
                                    problem = words(error)
                                }
                                saving = false
                            }
                        }
                    }
                }
                problem?.let { Text(it, color = Ink.alert, fontSize = 13.sp) }
            }
        }

        Section("How it adds up")
        TaxLine("Interest", income.interest)
        TaxLine("Rental income", income.rent)
        TaxLine("Ordinary dividends", income.ordinaryDividends)
        TaxLine("Qualified dividends", income.qualifiedDividends, "lower rates")
        TaxLine("Earned income", result.earned)
        TaxLine(if (result.shortTermGains < 0) "Short-term loss" else "Short-term gain", result.shortTermGains)
        TaxLine(if (result.longTermGains < 0) "Long-term loss" else "Long-term gain", result.longTermGains, if (result.netLongTerm > 0) "lower rates" else "")
        if ((result.shortTermGains < 0) != (result.longTermGains < 0) && result.shortTermGains != 0.0 && result.longTermGains != 0.0 || result.lossDeducted > 0) {
            Note(netting(result))
        }
        TaxLine("Gross income", result.grossIncome, strong = true, always = true)
        Hairline()
        TaxLine("Foreign earned income excluded", -result.excluded)
        TaxLine(if (result.deductionIsStandard) "Standard deduction" else "Itemised deductions", -result.deduction, always = true)
        TaxLine("Taxable income", result.taxableIncome, strong = true, always = true)
        Hairline()
        TaxLine("Income tax at the ordinary rates", result.ordinaryTax, always = true)
        TaxLine("Tax on long-term gains and qualified dividends", result.preferentialTax, always = true)
        TaxLine("Net investment income tax", result.investmentTax, always = true)
        TaxLine("Total federal tax", result.totalTax, strong = true, always = true)
        Hairline()

        Section("From your portfolio")
        if (income.rows.isEmpty()) {
            Note("No taxable income from holdings yet. Enter yields, dividends and rent on the Income view.")
        }
        for (row in income.rows) {
            Entry(row.name, when (row.line) {
                "qualified_dividends" -> "Qualified dividends"
                "ordinary_dividends" -> "Ordinary dividends"
                "rent" -> "Rental income"
                "exempt" -> "Tax-exempt, left out"
                else -> "Interest"
            }, Format.money(row.amount)) { model.holding = row.holdingId }
            Hairline()
        }
        if (income.sheltered >= 0.5) Note("Left out: ${Format.money(income.sheltered)} paid inside tax-deferred and tax-free accounts.")
    }
}

/** How a loss and a gain were set against each other. */
private fun netting(result: TaxEstimate): String = when {
    result.lossDeducted > 0 -> "The losses are more than the gains. ${Format.money(result.lossDeducted)} comes off other income this year, the most allowed" +
        if (result.lossCarried > 0) ", and ${Format.money(result.lossCarried)} is carried to later years." else "."
    result.netShortTerm > 0 -> "The loss comes off the gain: ${Format.money(result.netShortTerm)} is taxed as a short-term gain."
    result.netLongTerm > 0 -> "The loss comes off the gain: ${Format.money(result.netLongTerm)} is taxed as a long-term gain."
    else -> "The loss and the gain cancel out."
}

@Composable
private fun TaxLine(label: String, amount: Double, note: String = "", strong: Boolean = false, always: Boolean = false) {
    if (!always && abs(amount) < 0.5) return
    Row(Modifier.fillMaxWidth().padding(vertical = 9.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f).padding(end = 12.dp)) {
            Text(label, color = Ink.text, fontSize = 14.sp, fontWeight = if (strong) FontWeight.Medium else FontWeight.Normal)
            if (note.isNotEmpty()) Text(note, color = Ink.muted, fontSize = 12.sp)
        }
        Text(Format.money(amount), color = Ink.text, fontSize = 14.sp, fontWeight = if (strong) FontWeight.Medium else FontWeight.Normal)
    }
}

// MARK: Private funds

private fun times(value: Double?): String = value?.let { String.format("%.2fx", it) } ?: "–"

@Composable
private fun FundMinis(measure: PrivateMeasure) {
    Minis("Committed" to Format.money(measure.commitment), "Paid in" to Format.money(measure.called),
          "To call" to if (measure.unfunded >= 0.5) Format.money(measure.unfunded) else "–",
          "Paid back" to if (measure.distributed >= 0.5) Format.money(measure.distributed) else "–",
          "Back" to times(measure.dpi), "A year" to (measure.irrPct?.let { Format.percent(it) } ?: "–"))
}

@Composable
fun PrivateFundsPage(model: AppModel, view: PortfolioView) {
    val result = remember(view) { privateFunds(view) }
    val total = result.total
    Screen(model, "Private funds") {
        if (result.funds.isEmpty()) {
            Note("No private funds yet. Add one with Add, under “My own value”, by picking “Private fund”: what you committed, what it is worth now, and each capital call.")
            return@Screen
        }
        Headline(Format.money(total.unfunded), "still to be called", "of ${Format.money(total.commitment)} committed")
        Stats("Paid in" to Format.money(total.called), "Paid back" to Format.money(total.distributed), "Value now" to Format.money(total.value),
              "Multiple" to times(total.tvpi), "A year" to (total.irrPct?.let { Format.percent(it) } ?: "–"))
        Spacer(Modifier.height(10.dp))
        Note("Still to be called is the commitment less what has been paid in: money to keep within reach. The multiple is value now plus what was paid back, over what was paid in; “back” is what was paid back alone, over paid in. The yearly return weighs each call and each distribution by its date. Values are the funds' own, as you last typed them.")
        Spacer(Modifier.height(20.dp))
        Row(Modifier.fillMaxWidth().padding(vertical = 4.dp), horizontalArrangement = Arrangement.SpaceBetween) {
            Eyebrow("Fund")
            Eyebrow("Value · Multiple")
        }
        Hairline()
        for (fund in result.funds) {
            val detail = listOfNotNull(fund.vintage?.let { "since $it" }, "${fund.calls} call${if (fund.calls == 1u) "" else "s"}",
                                       if (fund.measure.irrPct == null && fund.calls > 0u) "a call has no date" else null).joinToString("  ·  ")
            Entry(fund.name, detail, Format.money(fund.measure.value), times(fund.measure.tvpi)) { model.holding = fund.holdingId }
            FundMinis(fund.measure)
            Hairline()
        }
        Entry("Total", figure = Format.money(total.value), under = times(total.tvpi), strong = true)
        FundMinis(total)
        Hairline()
    }
}

// MARK: Closed

private val ClosedCuts = listOf("Holding" to ClosedCut.HOLDING, "Year sold" to ClosedCut.YEAR, "Asset type" to ClosedCut.ASSET_TYPE, "Subtype" to ClosedCut.SUBTYPE,
                                "Theme" to ClosedCut.THEME, "Account" to ClosedCut.ACCOUNT, "Owner" to ClosedCut.OWNER, "Tax" to ClosedCut.TAX)

private fun held(days: UInt): String {
    val count = days.toInt()
    if (count < 60) return "$count day${if (count == 1) "" else "s"}"
    val months = Math.round(count / 30.44).toInt()
    if (months < 24) return "$months months"
    return "${Format.open(count / 365.25, 1)} years"
}

@Composable
private fun ClosedMinis(measure: ClosedMeasure, inset: Boolean = false) {
    Minis("Cost" to if (measure.cost > 0) Format.money(measure.cost) else "–", "Proceeds" to Format.money(measure.proceeds),
          "Income" to if (abs(measure.income) >= 0.5) Format.money(measure.income) else "–",
          "A year" to (measure.annualPct?.let { Format.percent(it) } ?: "–"), inset = inset)
}

private fun closedLabel(lot: uniffi.coffeecan.ClosedLot, dimension: Dimension): String = when (dimension) {
    Dimension.Type -> lot.assetType
    Dimension.Subtype -> lot.subtype
    Dimension.Theme -> lot.theme
    Dimension.Account -> lot.account
    Dimension.Owner -> lot.owner
    Dimension.Tax -> lot.taxTreatment
    Dimension.Holding -> lot.name
}.trim().ifEmpty { dimension.unlabelled }

@Composable
fun ClosedPage(model: AppModel, view: PortfolioView) {
    var by by remember { mutableStateOf(model.remembered("closed_by", "Holding")) }
    var search by remember { mutableStateOf("") }
    var open by remember { mutableStateOf(setOf<String>()) }
    val cut = ClosedCuts.first { it.first == by }.second
    var facets by remember { mutableStateOf(Facets()) }
    // The labels there are to pick from, among what the owner shown has sold. A lot with no label goes by the kind's own word for that.
    val labels = remember(view, model.owner) {
        val lots = view.closed.filter { lot -> model.owner?.let { lot.owner.trim() == it.trim() } ?: true }
        Dimension.filters.associateWith { dimension -> lots.map { closedLabel(it, dimension) }.distinct().sorted() }
    }
    fun picked(dimension: Dimension) = facets.picked(dimension).map { if (it == dimension.unlabelled) "" else it }
    val only = ClosedFilter(picked(Dimension.Type), picked(Dimension.Theme), picked(Dimension.Account), picked(Dimension.Owner), picked(Dimension.Tax))
    val result = remember(view, cut, search, model.owner, facets) { closedReport(view, cut, search, model.owner, only) }
    val total = result.total

    Screen(model, "Sold") {
        if (result.all == 0u) {
            Note("Nothing sold yet. When you sell something, open it and use “Record a sale” at the bottom of its page: it moves here with what it cost, what it fetched and what it paid you while you held it.")
            return@Screen
        }
        Headline(Format.signedMoney(total.gain), "realised", "on ${total.measured} sold lot${if (total.measured == 1u) "" else "s"}", tone(total.gain))
        Stats("Return in all" to (total.simplePct?.let { Format.percent(it) } ?: "–"), "A year" to (total.annualPct?.let { Format.percent(it) } ?: "–"),
              "Cost" to Format.money(total.cost), "Proceeds" to Format.money(total.proceeds), "Income while held" to Format.money(total.income))
        Spacer(Modifier.height(10.dp))
        Note("Gain is proceeds plus income received while held, less cost. The yearly return weighs each amount by its date. Amounts in other currencies are converted at today's rate.")
        val unmeasured = (total.lots - total.measured).toInt()
        if (unmeasured > 0) {
            Note("$unmeasured sold lot${if (unmeasured == 1) " has" else "s have"} no cost or no purchase date, so ${if (unmeasured == 1) "it is" else "they are"} listed but not in the returns. You can fill these in on the Closed tab of your spreadsheet.")
        }
        Spacer(Modifier.height(18.dp))
        Field("", search, "Search: a name, an account, a year") { search = it }
        Spacer(Modifier.height(10.dp))
        FacetFilter(labels, facets) { facets = it }
        Spacer(Modifier.height(10.dp))
        GroupBy(ClosedCuts.map { it.first }, by) { name -> by = name; open = setOf(); model.remember("closed_by", name) }
        Spacer(Modifier.height(10.dp))
        Row(Modifier.fillMaxWidth().padding(vertical = 4.dp), horizontalArrangement = Arrangement.SpaceBetween) {
            Eyebrow(by)
            Eyebrow("Gain · Return")
        }
        Hairline()
        if (result.groups.isEmpty()) Note(if (facets.isEmpty) "Nothing sold matches “$search”." else "Nothing sold matches.")
        for (group in result.groups) {
            val shown = group.label in open
            val known = group.measure.measured > 0u
            Entry((if (shown) "⌄  " else "›  ") + group.label.ifEmpty { "None" }, "${group.rows.size} sold lot${if (group.rows.size == 1) "" else "s"}",
                  if (known) Format.signedMoney(group.measure.gain) else "–", group.measure.simplePct?.let { Format.percent(it) } ?: "–",
                  if (known) tone(group.measure.gain) else Ink.faint, strong = true) { open = if (shown) open - group.label else open + group.label }
            ClosedMinis(group.measure)
            if (shown) for (row in group.rows) ClosedLot(row, by == "Holding")
            Hairline()
        }
    }
}

@Composable
private fun ClosedLot(row: ClosedRow, byHolding: Boolean) {
    val lot = row.lot
    val name = lot.name.ifEmpty { lot.holding }
    val parts = mutableListOf("${Format.number(lot.quantity, 6)} sold")
    lot.purchaseDate?.let { parts += "bought ${Dates.show(it)}" }
    row.days?.let { parts += "held ${held(it)}" }
    if (lot.account.isNotEmpty()) parts += lot.account
    if (lot.note.isNotEmpty()) parts += lot.note
    if (row.measure.measured == 0u) parts += "not in the returns"
    val known = row.measure.measured > 0u
    Entry(if (byHolding) "Sold ${Dates.show(lot.saleDate)}" else "$name, sold ${Dates.show(lot.saleDate)}", parts.joinToString("  ·  "),
          if (known) Format.signedMoney(row.measure.gain) else "–", row.measure.simplePct?.let { Format.percent(it) } ?: "–",
          if (known) tone(row.measure.gain) else Ink.faint, inset = true)
    ClosedMinis(row.measure, inset = true)
}
