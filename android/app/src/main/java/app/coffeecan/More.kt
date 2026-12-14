// Three smaller pages: the US federal tax estimate, private funds, and what
// has been sold.

package app.coffeecan

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.draw.clip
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
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.foundation.gestures.detectTapGestures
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
import uniffi.coffeecan.taxRealised
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.rememberUpdatedState
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.delay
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
    var status by remember { mutableStateOf(saved.filingStatus.ifEmpty { "single" }) }
    var earned by remember { mutableStateOf(text(saved.earned)) }
    var spouseEarned by remember { mutableStateOf(text(saved.spouseEarned)) }
    var earnedForeign by remember { mutableStateOf(saved.earnedForeign) }
    var spouseForeign by remember { mutableStateOf(saved.spouseEarnedForeign) }
    var shortGains by remember { mutableStateOf(text(saved.shortTermGains)) }
    var longGains by remember { mutableStateOf(text(saved.longTermGains)) }
    var deduction by remember { mutableStateOf(saved.deduction?.let(::plain) ?: "") }
    // What was last sent to the spreadsheet, and how keeping it went: "", saving, saved, or the fault.
    var sent by remember { mutableStateOf<TaxInputs?>(null) }
    var keeping by remember { mutableStateOf("") }
    var covers by remember { mutableStateOf(false) }
    // The lines of the sum that stand open, the holding whose way of being taxed is open, and the one being saved.
    var openLines by remember { mutableStateOf(setOf<String>()) }
    var opened by remember { mutableStateOf<String?>(null) }
    var changing by remember { mutableStateOf<String?>(null) }
    var changeFault by remember { mutableStateOf<String?>(null) }
    // The last holding moved here: its id, name, the line it was on and what was said of it before.
    var moved by remember { mutableStateOf<List<String>?>(null) }
    val scope = rememberCoroutineScope()
    val joint = status == "joint"
    // Whether what is typed is kept: not for a viewer, the sample, or after the trial.
    val kept = !model.viewOnly && !License.readOnly

    val sold = remember(view) { taxRealised(view) }
    val short = parseNumber(shortGains) ?: 0.0
    val long = parseNumber(longGains) ?: 0.0
    // Gains keep the year they were typed in: untouched, the year they had.
    val gainsYear = if (short == saved.shortTermGains && long == saved.longTermGains) saved.gainsYear
                    else if (short == 0.0 && long == 0.0) 0u else sold.year
    val inputs = TaxInputs(status, parseNumber(earned) ?: 0.0, parseNumber(spouseEarned) ?: 0.0, earnedForeign, spouseForeign,
                           short, long, gainsYear, parseNumber(deduction)?.takeIf { it > 0 })
    val result = remember(view, inputs) { taxEstimate(view, inputs, true) }
    val income = result.income

    // Another device's change is shown; the echo of what was just sent is not typed over.
    LaunchedEffect(saved) {
        if (saved != sent && saved != inputs) {
            status = saved.filingStatus.ifEmpty { "single" }
            earned = text(saved.earned); spouseEarned = text(saved.spouseEarned)
            earnedForeign = saved.earnedForeign; spouseForeign = saved.spouseEarnedForeign
            shortGains = text(saved.shortTermGains); longGains = text(saved.longTermGains)
            deduction = saved.deduction?.let(::plain) ?: ""
        }
    }
    // What is typed is kept a moment after the typing stops.
    LaunchedEffect(inputs) {
        if (!kept || inputs == saved) return@LaunchedEffect
        delay(1200)
        // Kept by the model's own scope, so that leaving the page does not stop it half-way.
        model.viewModelScope.launch {
            sent = inputs
            keeping = "saving"
            keeping = try { model.setTaxInputs(inputs); "saved" } catch (error: Exception) { "Not saved: ${words(error)}" }
        }
    }
    // What was typed is not lost by leaving the page before that moment.
    val latest by rememberUpdatedState(inputs)
    val latestSaved by rememberUpdatedState(saved)
    DisposableEffect(Unit) {
        onDispose {
            val last = latest
            if (kept && last != latestSaved && last != sent) model.viewModelScope.launch { runCatching { model.setTaxInputs(last) } }
        }
    }
    // The line a holding has just moved to opens, so it is not lost from sight.
    LaunchedEffect(income) {
        moved?.let { was -> income.rows.firstOrNull { it.holdingId == was[0] }?.let { openLines = openLines + it.line } }
    }

    val tax = { id: String, name: String, line: String, said: String, kind: String, undoing: Boolean ->
        if (changing == null && (kind != said || undoing)) {
            changing = id
            changeFault = null
            scope.launch {
                try {
                    model.saveHolding(id, uniffi.coffeecan.HoldingChanges(taxKind = kind), emptyList(), emptyList(), emptyList())
                    opened = null
                    moved = if (undoing) null else listOf(id, name, line, said)
                } catch (error: Exception) {
                    changeFault = "$name was not changed: ${words(error)}"
                }
                changing = null
            }
        }
    }

    Screen(model, "Taxes") {
        Eyebrow(if (result.tablesStale) "${result.year} rates, the latest the app has · US federal" else "${result.year} · US federal · an estimate")
        if (view.viewCurrency != "USD") {
            // The tables are in dollars: another currency gets no figure, and a way out.
            Spacer(Modifier.height(14.dp))
            Text("This estimate works in US dollars, and this profile is shown in ${view.viewCurrency}.", color = Ink.text, fontSize = 15.sp, lineHeight = 21.sp)
            Spacer(Modifier.height(12.dp))
            if (model.viewOnly) Note("The display currency is set by whoever shares the profile with you.")
            else PrimaryButton("Show the profile in USD") { model.setViewCurrency("USD") }
            return@Screen
        }
        Headline(Format.money(result.totalTax), "federal tax", "on a year of this income")
        Stats("Of all income" to rate(result.effectivePct), "On the next dollar" to rate(result.marginalPct), "After federal tax" to Format.money(result.netIncome))
        Spacer(Modifier.height(10.dp))
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text("An estimate for planning, not a tax return.", color = Ink.muted, fontSize = 13.sp, modifier = Modifier.weight(1f, fill = false))
            QuietButton(if (covers) "Hide" else "What it covers", strong = true) { covers = !covers }
        }
        if (covers) {
            Note("It covers the income tax brackets, the lower rates on long-term gains and qualified dividends, the net investment income tax and the foreign earned income exclusion. State tax, payroll tax, the alternative minimum tax and credits are left out.")
            Note("Portfolio income is the next 12 months from the Income view, for taxable accounts only. Earned income and realised gains are what you type.")
        }

        Spacer(Modifier.height(28.dp))
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Eyebrow("Your figures")
            val note = when {
                model.viewOnly -> "Try figures: they are not kept"
                !kept -> "Not kept after the trial"
                keeping == "saving" -> "Saving"
                keeping == "saved" -> "Saved in your spreadsheet"
                else -> ""
            }
            if (note.isNotEmpty()) Text(note, color = Ink.muted, fontSize = 12.sp)
        }
        Spacer(Modifier.height(8.dp))
        Hairline()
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
                result.gainsPassedOver?.let { year ->
                    Hint("The gains above were typed for $year, which is over: they are not counted.", color = Ink.alert)
                    QuietButton("Clear them") { shortGains = ""; longGains = "" }
                }
                val offered = sold.sales > 0u && (Math.round(sold.shortTerm) != Math.round(inputs.shortTermGains)
                    || Math.round(sold.longTerm) != Math.round(inputs.longTermGains) || result.gainsPassedOver != null)
                if (offered) {
                    val lots = if (sold.sales == 1u) "1 sold lot" else "${sold.sales} sold lots"
                    val missing = when (sold.leftOut) {
                        0u -> ""
                        1u -> " One more has no purchase date or cost and is not in it."
                        else -> " ${sold.leftOut} more have no purchase date or cost and are not in it."
                    }
                    Hint("From what you sold in ${sold.year}: short-term ${signed(sold.shortTerm)}, long-term ${signed(sold.longTerm)}, from $lots in taxable accounts.$missing")
                    QuietButton("Use these", strong = true) {
                        shortGains = text(Math.round(sold.shortTerm).toDouble())
                        longGains = text(Math.round(sold.longTerm).toDouble())
                    }
                } else {
                    Hint("Realised in the year: short-term is what you held a year or less, long-term over a year. Type a loss as a negative number.")
                }
                if (keeping.startsWith("Not saved")) Text(keeping, color = Ink.alert, fontSize = 13.sp)
            }
        }

        Spacer(Modifier.height(28.dp))
        Eyebrow("How it adds up")
        model.owner?.let { Text("Portfolio income is $it's alone", color = Ink.muted, fontSize = 12.sp, modifier = Modifier.padding(top = 4.dp)) }
        Spacer(Modifier.height(8.dp))
        Hairline()
        moved?.let { was ->
            val now = income.rows.firstOrNull { it.holdingId == was[0] }?.line
            if (now != null && now != was[2]) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text("${was[1]} is now under ${taxLineTitle(now)}.", color = Ink.text, fontSize = 13.sp, modifier = Modifier.weight(1f, fill = false))
                    QuietButton("Undo", strong = true) { tax(was[0], was[1], now, was[3], was[3], true) }
                }
                Hairline()
            }
        }
        if (income.rows.isEmpty() && income.sheltered < 0.5) Note("No income from holdings yet. Enter yields, dividends and rent on the Income view.")

        // A line of portfolio income: it opens to the holdings counted on it.
        val opening = @Composable { group: uniffi.coffeecan.TaxedGroup ->
            val isOpen = group.line in openLines
            val off = group.rates == "none"
            Row(Modifier.fillMaxWidth().clickable { openLines = if (isOpen) openLines - group.line else openLines + group.line }.padding(vertical = 11.dp),
                verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f).padding(end = 12.dp)) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(taxLineTitle(group.line), color = if (off) Ink.muted else Ink.text, fontSize = 14.sp, modifier = Modifier.weight(1f, fill = false))
                        Text(if (isOpen) "  ⌄" else "  ›", color = Ink.faint, fontSize = 14.sp)
                    }
                    Text(when (group.rates) { "lower" -> "lower rates"; "none" -> "not counted"; else -> "ordinary rates" }, color = Ink.muted, fontSize = 12.sp)
                }
                Text(Format.money(group.total), color = if (off) Ink.muted else Ink.text, fontSize = 14.sp)
            }
            if (isOpen) for (row in group.rows) {
                // What is in a sheltered account has nothing to say of its tax here.
                val canChange = kept && row.choices.isNotEmpty()
                val rowOpen = opened == row.holdingId
                Row(Modifier.fillMaxWidth().clickable {
                        if (canChange) { opened = if (rowOpen) null else row.holdingId; changeFault = null } else model.holding = row.holdingId
                    }.padding(start = 18.dp, top = 10.dp, bottom = 10.dp), verticalAlignment = Alignment.CenterVertically) {
                    Row(Modifier.weight(1f), verticalAlignment = Alignment.CenterVertically) {
                        Text(row.name, color = Ink.text, fontSize = 13.sp, maxLines = 1, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis,
                             modifier = Modifier.weight(1f, fill = false))
                        if (row.taxKind.isNotEmpty()) Text("  as you said", color = Ink.muted, fontSize = 12.sp, maxLines = 1)
                        if (canChange) Text(if (rowOpen) "  ⌄" else "  ›", color = Ink.faint, fontSize = 13.sp)
                    }
                    Text(Format.money(row.amount), color = Ink.muted, fontSize = 13.sp, modifier = Modifier.padding(start = 12.dp))
                }
                if (rowOpen) {
                    Column(Modifier.padding(start = 18.dp, bottom = 12.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        Hint(if (changing == row.holdingId) "Saving" else "Its income is taxed as")
                        Chips {
                            for (kind in row.choices) {
                                Chip(taxChoice(kind, row.usual), row.taxKind == kind) { tax(row.holdingId, row.name, row.line, row.taxKind, kind, false) }
                            }
                        }
                        QuietButton("Open the holding") { model.holding = row.holdingId }
                        changeFault?.let { Text(it, color = Ink.alert, fontSize = 13.sp) }
                    }
                }
            }
        }

        for (group in income.groups.filter { it.rates != "none" }) opening(group)
        TaxLine("Earned income", result.earned)
        // One sold lot under its line. It opens to how its gain or loss is taxed.
        val sale = @Composable { lot: uniffi.coffeecan.RealisedLot ->
            val key = "sale-${lot.index}"
            val canChange = kept && lot.choices.isNotEmpty()
            val isOpen = opened == key
            val why = if (lot.gain == null) "no cost" else if (lot.term == "left_out") "no purchase date" else if (lot.taxKind.isNotEmpty()) "as you said" else ""
            Row(Modifier.fillMaxWidth().then(if (canChange) Modifier.clickable { opened = if (isOpen) null else key; changeFault = null } else Modifier)
                    .padding(start = 18.dp, top = 9.dp, bottom = 9.dp), verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f)) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(lot.name, color = Ink.text, fontSize = 13.sp, maxLines = 1, overflow = androidx.compose.ui.text.style.TextOverflow.Ellipsis,
                             modifier = Modifier.weight(1f, fill = false))
                        if (canChange) Text(if (isOpen) "  ⌄" else "  ›", color = Ink.faint, fontSize = 13.sp)
                    }
                    Text(listOf("sold ${Dates.show(lot.sold)}", why).filter { it.isNotEmpty() }.joinToString(" · "), color = Ink.muted, fontSize = 12.sp, maxLines = 1)
                }
                Text(lot.gain?.let { signed(it) } ?: "–", color = Ink.muted, fontSize = 13.sp, modifier = Modifier.padding(start = 12.dp))
            }
            if (isOpen) {
                Column(Modifier.padding(start = 18.dp, bottom = 12.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Hint(if (changing == key) "Saving" else "Its gain or loss is taxed as")
                    Chips {
                        for (kind in lot.choices) {
                            Chip(saleChoice(kind, lot.usual), lot.taxKind == kind) {
                                val was = view.closed.getOrNull(lot.index.toInt())
                                if (changing == null && kind != lot.taxKind && was != null) {
                                    changing = key
                                    changeFault = null
                                    scope.launch {
                                        try {
                                            model.setClosedTax(was, kind)
                                            opened = null
                                            // It may have left the line it was on: every line of sales is opened.
                                            openLines = openLines + setOf("gain-short", "gain-long", "gain-out")
                                        } catch (error: Exception) {
                                            changeFault = "${lot.name} was not changed: ${words(error)}"
                                        }
                                        changing = null
                                    }
                                }
                            }
                        }
                    }
                    changeFault?.let { Text(it, color = Ink.alert, fontSize = 13.sp) }
                }
            }
        }
        val saleHead = @Composable { key: String, label: String, note: String, amount: String, off: Boolean ->
            val isOpen = key in openLines
            Row(Modifier.fillMaxWidth().clickable { openLines = if (isOpen) openLines - key else openLines + key }.padding(vertical = 9.dp),
                verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f).padding(end = 12.dp)) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(label, color = if (off) Ink.muted else Ink.text, fontSize = 14.sp, modifier = Modifier.weight(1f, fill = false))
                        Text(if (isOpen) "  ⌄" else "  ›", color = Ink.faint, fontSize = 14.sp)
                    }
                    if (note.isNotEmpty()) Text(note, color = Ink.muted, fontSize = 12.sp)
                }
                Text(amount, color = if (off) Ink.muted else Ink.text, fontSize = 14.sp)
            }
        }
        // A line of realised gains: where the year has sales of that kind it opens to them.
        val gain = @Composable { term: String, label: String, amount: Double, note: String, from: Double ->
            val lots = sold.lots.filter { it.term == term }
            if (lots.isEmpty()) TaxLine(label, amount, if (abs(amount) >= 0.5) note else "")
            else {
                saleHead("gain-$term", label, note, signed(amount), false)
                if ("gain-$term" in openLines) {
                    for (lot in lots) sale(lot)
                    if (Math.round(amount) != Math.round(from)) Column(Modifier.padding(start = 18.dp, bottom = 8.dp)) {
                        Hint("What you sold in ${sold.year} comes to ${signed(from)}; the figure counted is the one typed above.")
                    }
                }
            }
        }
        gain("short", "Short-term gain or loss", result.shortTermGains, if (result.netShortTerm > 0) "ordinary rates" else "", sold.shortTerm)
        gain("long", "Long-term gain or loss", result.longTermGains, if (result.netLongTerm > 0) "lower rates" else "", sold.longTerm)
        if (result.shortTermGains < 0 || result.longTermGains < 0) Note(netting(result))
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
        // Not in the sum: said after it, and open to the same look.
        for (group in income.groups.filter { it.rates == "none" }) opening(group)
        if (income.sheltered >= 0.5) opening(uniffi.coffeecan.TaxedGroup("sheltered", "none", income.sheltered, income.shelteredRows))
        // The year's sales that are in neither line, to be put back or placed.
        val out = sold.lots.filter { it.term == "exempt" || it.term == "left_out" }
        if (out.isNotEmpty()) {
            saleHead("gain-out", "Sales not counted", "", signed(out.sumOf { it.gain ?: 0.0 }), true)
            if ("gain-out" in openLines) for (lot in out) sale(lot)
        }
    }
}

/** The words for a line of portfolio income. */
private fun taxLineTitle(line: String) = when (line) {
    "qualified_dividends" -> "Qualified dividends"
    "ordinary_dividends" -> "Ordinary dividends"
    "rent" -> "Rental income"
    "exempt" -> "Tax-exempt income"
    "sheltered" -> "In tax-deferred and tax-free accounts"
    else -> "Interest"
}

/** What a choice of how income is taxed is called, for a holding whose usual line is `usual`. */
private fun taxChoice(kind: String, usual: String) = when (kind) {
    "qualified" -> "Qualified dividends"
    "ordinary" -> "Ordinary income"
    "exempt" -> "Tax-exempt"
    else -> "Usual for its type: ${taxLineTitle(usual).lowercase()}"
}

/** What a choice of how a sale is taxed is called, for one whose usual place is `usual`. */
private fun saleChoice(kind: String, usual: String) = when (kind) {
    "short" -> "Short-term"
    "long" -> "Long-term"
    "exempt" -> "Not counted"
    else -> when (usual) {
        "short" -> "Usual: short-term, held a year or less"
        "long" -> "Usual: long-term, held over a year"
        "exempt" -> "Usual for a home you lived in: not counted"
        else -> "As it is: no purchase date"
    }
}

/** An amount with a true minus before a loss or a deduction. */
private fun signed(amount: Double): String =
    if (Math.round(amount) < 0 && Format.money(amount).any { it.isDigit() }) "−${Format.money(-amount)}" else Format.money(amount)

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
        Text(signed(amount), color = Ink.text, fontSize = 14.sp, fontWeight = if (strong) FontWeight.Medium else FontWeight.Normal)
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
            Note("No private funds yet. Add one with Add, by picking “Private fund”: what you committed, what it is worth now, and each capital call.")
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

/** What the sold lots can be narrowed by: the other pages' kinds, and the subtype. */
private val SoldNarrowing = listOf(Dimension.Type, Dimension.Subtype, Dimension.Theme, Dimension.Account, Dimension.Owner, Dimension.Tax)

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
    // The row of the Closed tab whose sold lot is open to be put right, and whether the form for a past sale is open.
    var editing by remember { mutableStateOf<UInt?>(null) }
    var adding by remember { mutableStateOf(false) }
    // A sold lot can be put right where the spreadsheet can be written to.
    val canEdit = !model.viewOnly && !model.sample
    // The labels there are to pick from, among what the owner shown has sold. A lot with no label goes by the kind's own word for that.
    val labels = remember(view, model.owner) {
        val lots = view.closed.filter { lot -> model.owner?.let { lot.owner.trim() == it.trim() } ?: true }
        SoldNarrowing.associateWith { dimension -> lots.map { closedLabel(it, dimension) }.distinct().sorted() }
    }
    val soldSubtypes = remember(view, model.owner) {
        view.closed.filter { lot -> model.owner?.let { lot.owner.trim() == it.trim() } ?: true }
            .groupBy { closedLabel(it, Dimension.Type) }.mapValues { (_, own) -> own.map { closedLabel(it, Dimension.Subtype) }.distinct().sorted() }
    }
    val chosen = facets.together(soldSubtypes)
    fun picked(dimension: Dimension) = chosen.picked(dimension).map { if (it == dimension.unlabelled) "" else it }
    val only = ClosedFilter(picked(Dimension.Type), picked(Dimension.Subtype), picked(Dimension.Theme), picked(Dimension.Account), picked(Dimension.Owner), picked(Dimension.Tax))
    val result = remember(view, cut, search, model.owner, facets) { closedReport(view, cut, search, model.owner, only) }
    val total = result.total

    var sort by remember { mutableStateOf<String?>(null) }
    var ascending by remember { mutableStateOf(false) }
    Screen(model, "Sold") {
        if (result.all == 0u) {
            Note("Nothing sold yet. When you sell something, open it and use “Record a sale” at the bottom of its page: it moves here with what it cost, what it fetched and what it paid you while you held it.")
            if (canEdit) {
                Note("Something you bought and sold before you had the app can be added here directly.")
                Spacer(Modifier.height(10.dp))
                if (adding) SoldEditor(model, view, null) { adding = false }
                else QuietButton("Add a past sale", strong = true) { adding = true }
            }
            return@Screen
        }
        Headline(Format.signedMoney(total.gain), "realised", "on ${total.measured} sold lot${if (total.measured == 1u) "" else "s"}", tone(total.gain))
        Stats("Return in all" to (total.simplePct?.let { Format.percent(it) } ?: "–"), "A year" to (total.annualPct?.let { Format.percent(it) } ?: "–"),
              "Cost" to Format.money(total.cost), "Proceeds" to Format.money(total.proceeds), "Income while held" to Format.money(total.income))
        Spacer(Modifier.height(10.dp))
        Note("Gain is proceeds plus income received while held, less cost. The yearly return weighs each amount by its date. Amounts in other currencies are converted at today's rate.")
        val unmeasured = (total.lots - total.measured).toInt()
        if (unmeasured > 0) {
            Note("$unmeasured sold lot${if (unmeasured == 1) " has" else "s have"} no cost or no purchase date, so ${if (unmeasured == 1) "it is" else "they are"} listed but not in the returns.${if (canEdit) " Tap ${if (unmeasured == 1) "it" else "one"} to fill it in." else ""}")
        }
        val sales = remember(result) { result.groups.flatMap { it.rows }.filter { it.measure.measured > 0u && it.measure.simplePct != null } }
        if (sales.size > 1) {
            Spacer(Modifier.height(22.dp))
            SoldBubbles(sales)
        }
        Spacer(Modifier.height(18.dp))
        // The grouping and the search share a line, as on the Overview and Performance.
        FindOrGroup(search, { search = it }, "A name, an account, a year") {
            GroupBy(ClosedCuts.map { it.first }, by) { name -> by = name; open = setOf(); model.remember("closed_by", name) }
        }
        Spacer(Modifier.height(10.dp))
        FacetFilter(labels, facets, SoldNarrowing, subtypes = soldSubtypes) { facets = it }
        if (canEdit) {
            Spacer(Modifier.height(6.dp))
            if (adding) SoldEditor(model, view, null) { adding = false }
            else QuietButton("Add a past sale", strong = true) { adding = true; editing = null }
        }
        Spacer(Modifier.height(10.dp))
        // A tap on a heading orders by it, another turns the order round; until then the core's order stands.
        @Composable fun head(words: String, column: String) =
            Eyebrow((if (sort == column) (if (ascending) "↑ " else "↓ ") else "") + words, Modifier.clickable {
                if (sort == column) ascending = !ascending else { sort = column; ascending = column == "name" }
            }.padding(vertical = 6.dp))
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
            head(by, "name")
            Row(horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                head("Cost", "cost"); head("Proceeds", "proceeds"); head("Gain", "gain"); head("Return", "simple"); head("A year", "annual")
            }
        }
        Hairline()
        if (result.groups.isEmpty()) Note(if (facets.isEmpty) "Nothing sold matches “$search”." else "Nothing sold matches.")
        fun figure(measure: uniffi.coffeecan.ClosedMeasure): Double? = when (sort) {
            "cost" -> measure.cost.takeIf { it > 0 }
            "proceeds" -> measure.proceeds
            "gain" -> if (measure.measured > 0u) measure.gain else null
            "simple" -> measure.simplePct
            "annual" -> measure.annualPct
            else -> null
        }
        // In the order of the column picked, what has no figure last.
        fun <T> arranged(items: List<T>, name: (T) -> String, measure: (T) -> uniffi.coffeecan.ClosedMeasure): List<T> = when (sort) {
            null -> items
            "name" -> items.sortedWith(compareBy(String.CASE_INSENSITIVE_ORDER, name)).let { if (ascending) it else it.reversed() }
            else -> {
                val (with, without) = items.partition { figure(measure(it)) != null }
                (if (ascending) with.sortedBy { figure(measure(it)) } else with.sortedByDescending { figure(measure(it)) }) + without
            }
        }
        for (group in arranged(result.groups, { it.label }, { it.measure })) {
            val shown = group.label in open || group.rows.any { editing != null && it.lot.row == editing }
            val known = group.measure.measured > 0u
            // A group of one sold lot opens straight to its form: there is nothing else in it to see.
            val only = group.rows.singleOrNull()?.lot?.row?.takeIf { canEdit && it > 0u }
            Entry((if (shown) "⌄  " else "›  ") + group.label.ifEmpty { unnamed(by) },
                  "${group.rows.size} sold lot${if (group.rows.size == 1) "" else "s"}" + if (only != null && editing != only) "  ·  Tap to edit or delete" else "",
                  if (known) Format.signedMoney(group.measure.gain) else "–", group.measure.simplePct?.let { Format.percent(it) } ?: "–",
                  if (known) tone(group.measure.gain) else Ink.faint, strong = true) {
                if (only != null) { editing = if (editing == only) null else only; open = open - group.label }
                else open = if (shown) open - group.label else open + group.label
            }
            ClosedMinis(group.measure)
            if (shown) for (row in arranged(group.rows, { it.lot.saleDate }, { it.measure })) {
                val known = canEdit && row.lot.row > 0u
                ClosedLot(row, by == "Holding", if (known) ({ editing = if (editing == row.lot.row) null else row.lot.row }) else null,
                          editing == row.lot.row)
                if (known && editing == row.lot.row) {
                    androidx.compose.runtime.key(row.lot.row) { SoldEditor(model, view, row.lot) { editing = null } }
                }
            }
            Hairline()
        }
    }
}

/** A bubble: one sold lot, or all the lots of one thing sold on one day. Its gain is with what it paid while held. */
private data class SoldBubble(val name: String, val sold: String, val lots: Int, val gain: Double, val total: Double, val yearly: Double?, val aYear: Boolean) {
    /** Where it stands. Held under a year it has no yearly return, and stands at its return in all, with a dashed outline. */
    val pct get() = if (aYear) yearly ?: total else total
    val short get() = aYear && yearly == null
    val day = runCatching { java.time.LocalDate.parse(sold.take(10)).toEpochDay().toDouble() }.getOrDefault(0.0)
}

/** Each sale as a bubble: across, the day it was sold; up, its return; as large as the gain or loss was. A tap on one says what it was. */
@Composable
private fun SoldBubbles(rows: List<ClosedRow>) {
    // A bubble for each position sold on a day, or for each lot.
    var byLot by remember { mutableStateOf(false) }
    // Up by the return a year, not the return in all: a long hold is then no higher for being long.
    var aYear by remember { mutableStateOf(true) }
    val sales = remember(rows, byLot, aYear) {
        (if (byLot) rows.map { listOf(it) } else rows.groupBy { it.lot.holding.lowercase() to it.lot.saleDate }.values).mapNotNull { own ->
            val measure = if (own.size == 1) own[0].measure else uniffi.coffeecan.closedMeasure(own.map { it.lot })
            measure.simplePct?.let { SoldBubble(own[0].lot.name.ifEmpty { own[0].lot.holding }, own[0].lot.saleDate, own.size, measure.gain, it, measure.annualPct, aYear) }
        }
    }
    if (sales.isEmpty()) return
    var picked by remember(sales) { mutableStateOf<SoldBubble?>(null) }
    val up = tone(1.0)
    val down = tone(-1.0)
    val line = Ink.line
    val muted = Ink.muted
    val most = sales.maxOf { abs(it.gain) }
    val low = minOf(sales.minOf { it.pct }, 0.0)
    val high = maxOf(sales.maxOf { it.pct }, 0.0)
    val room = maxOf(high - low, 1.0) * 0.16
    val first = sales.minOf { it.day }
    val last = sales.maxOf { it.day }
    val edge = maxOf((last - first) * 0.06, 3.0)
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Eyebrow(if (aYear) "Each sale, by its return a year with income" else "Each sale, by its return with income")
        Chips {
            Chip("By position", !byLot) { byLot = false }
            Chip("By lot", byLot) { byLot = true }
            Spacer(Modifier.width(8.dp))
            Chip("Total return", !aYear) { aYear = false }
            Chip("A year", aYear) { aYear = true }
        }
        picked?.let { sale ->
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
                Text("${sale.name}, sold ${Dates.show(sale.sold)}" + if (sale.lots > 1) ", ${sale.lots} lots" else "", color = Ink.text, fontSize = 13.sp,
                     fontWeight = FontWeight.Medium, maxLines = 1, modifier = Modifier.weight(1f, fill = false))
                Text("${Format.signedMoney(sale.gain)} (${Format.percent(sale.total)}" + (if (!aYear) "" else sale.yearly?.let { ", ${Format.percent(it)} a year" } ?: ", held under a year") + ")",
                     color = tone(sale.gain), fontSize = 13.sp,
                     fontWeight = FontWeight.Medium, maxLines = 1)
            }
        }
        Row(Modifier.fillMaxWidth().height(200.dp)) {
            // The scale stands in a margin of its own.
            Column(Modifier.width(34.dp).height(200.dp), verticalArrangement = Arrangement.SpaceBetween) {
                Text("${high.toInt()}%", color = Ink.faint, fontSize = 10.sp)
                Text("${low.toInt()}%", color = Ink.faint, fontSize = 10.sp)
            }
            androidx.compose.foundation.Canvas(Modifier.weight(1f).height(200.dp).pointerInput(sales) {
                detectTapGestures { place ->
                    fun x(sale: SoldBubble) = ((sale.day - first + edge) / (last - first + 2 * edge) * size.width).toFloat()
                    fun y(sale: SoldBubble) = ((high + room - sale.pct) / (high - low + 2 * room) * size.height).toFloat()
                    fun wide(sale: SoldBubble) = (if (most > 0) 5 + 19 * Math.sqrt(abs(sale.gain) / most) else 5.0).dp.toPx()
                    // The smallest bubble the tap is in; a tap on none lets go.
                    val hit = sales.filter { Math.hypot((place.x - x(it)).toDouble(), (place.y - y(it)).toDouble()) <= maxOf(wide(it), 14.dp.toPx()) }
                        .minByOrNull { abs(it.gain) }
                    picked = if (hit == picked) null else hit
                }
            }) {
                fun x(sale: SoldBubble) = ((sale.day - first + edge) / (last - first + 2 * edge) * size.width).toFloat()
                fun y(of: Double) = ((high + room - of) / (high - low + 2 * room) * size.height).toFloat()
                drawLine(line, androidx.compose.ui.geometry.Offset(0f, y(high)), androidx.compose.ui.geometry.Offset(size.width, y(high)), strokeWidth = 1.dp.toPx())
                drawLine(line, androidx.compose.ui.geometry.Offset(0f, y(low)), androidx.compose.ui.geometry.Offset(size.width, y(low)), strokeWidth = 1.dp.toPx())
                drawLine(muted, androidx.compose.ui.geometry.Offset(0f, y(0.0)), androidx.compose.ui.geometry.Offset(size.width, y(0.0)), strokeWidth = 1.dp.toPx())
                // The largest first, so that a small one over a large one can still be seen.
                for (sale in sales.sortedByDescending { abs(it.gain) }) {
                    val color = if (sale.gain < 0) down else up
                    val radius = (if (most > 0) 5 + 19 * Math.sqrt(abs(sale.gain) / most) else 5.0).dp.toPx()
                    val centre = androidx.compose.ui.geometry.Offset(x(sale), y(sale.pct))
                    drawCircle(color.copy(alpha = if (sale == picked) 0.3f else 0.12f), radius, centre)
                    drawCircle(color, radius, centre, style = androidx.compose.ui.graphics.drawscope.Stroke((if (sale == picked) 2 else 1).dp.toPx(),
                        pathEffect = if (sale.short) androidx.compose.ui.graphics.PathEffect.dashPathEffect(floatArrayOf(4.dp.toPx(), 3.dp.toPx())) else null))
                }
            }
        }
        Row(Modifier.fillMaxWidth().padding(start = 34.dp), horizontalArrangement = Arrangement.SpaceBetween) {
            Text(Dates.show(sales.minBy { it.day }.sold), color = Ink.faint, fontSize = 10.sp)
            Text(Dates.show(sales.maxBy { it.day }.sold), color = Ink.faint, fontSize = 10.sp)
        }
    }
}

@Composable
private fun ClosedLot(row: ClosedRow, byHolding: Boolean, open: (() -> Unit)?, opened: Boolean) {
    val lot = row.lot
    val name = lot.name.ifEmpty { lot.holding }
    val parts = mutableListOf("${Format.number(lot.quantity, 6)} sold")
    lot.purchaseDate?.let { parts += "bought ${Dates.show(it)}" }
    row.days?.let { parts += "held ${held(it)}" }
    if (lot.account.isNotEmpty()) parts += lot.account
    if (lot.note.isNotEmpty()) parts += lot.note
    if (row.measure.measured == 0u) parts += "not in the returns"
    // Says that the row opens: nothing else on it would.
    if (open != null) parts += if (opened) "Tap to close" else "Tap to edit or delete"
    val known = row.measure.measured > 0u
    Entry(if (byHolding) "Sold ${Dates.show(lot.saleDate)}" else "$name, sold ${Dates.show(lot.saleDate)}", parts.joinToString("  ·  "),
          if (known) Format.signedMoney(row.measure.gain) else "–", row.measure.simplePct?.let { Format.percent(it) } ?: "–",
          if (known) tone(row.measure.gain) else Ink.faint, inset = true, open = open)
    ClosedMinis(row.measure, inset = true)
}

/** A sold lot open to be put right, or to have its record taken out; with no lot, a sale made before the app knew of it. A port of SoldEditor in Closed.swift. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun SoldEditor(model: AppModel, view: PortfolioView, lot: uniffi.coffeecan.ClosedLot?, done: () -> Unit) {
    val scope = rememberCoroutineScope()
    var saleDate by remember { mutableStateOf(lot?.let { Dates.show(it.saleDate) } ?: "") }
    var proceeds by remember { mutableStateOf(lot?.let { plain(it.proceeds) } ?: "") }
    var quantity by remember { mutableStateOf(lot?.let { plain(it.quantity) } ?: "1") }
    var bought by remember { mutableStateOf(lot?.purchaseDate?.let { Dates.show(it) } ?: "") }
    var cost by remember { mutableStateOf(lot?.cost?.let { plain(it) } ?: "") }
    var income by remember { mutableStateOf(lot?.let { if (abs(it.income) < 0.005) "" else plain(it.income) } ?: "") }
    var note by remember { mutableStateOf(lot?.note ?: "") }
    // Its name is asked only of a sale that is being added.
    var named by remember { mutableStateOf("") }
    var assetType by remember { mutableStateOf(lot?.assetType ?: "") }
    var subtype by remember { mutableStateOf(lot?.subtype ?: "") }
    var theme by remember { mutableStateOf(lot?.theme ?: "") }
    var account by remember { mutableStateOf(lot?.account ?: "") }
    var owner by remember { mutableStateOf(lot?.owner ?: "") }
    var currency by remember { mutableStateOf(lot?.currency ?: view.viewCurrency) }
    var saving by remember { mutableStateOf(false) }
    var confirmingDelete by remember { mutableStateOf(false) }
    var deleting by remember { mutableStateOf(false) }
    var problem by remember { mutableStateOf<String?>(null) }
    val money = currency.trim().uppercase().let { if (it.isEmpty()) "" else ", $it" }

    fun save() {
        val sold = Dates.normal(saleDate) ?: run { problem = "The day it was sold is not a date. Write it as ${Dates.hint("2026-11-20")}."; return }
        val since = bought.trim()
        val purchased = if (since.isEmpty()) null else Dates.normal(since)
        if (since.isNotEmpty() && purchased == null) { problem = "The day it was bought is not a date. Write it as ${Dates.hint("2024-03-15")}."; return }
        val fetched = parseNumber(proceeds) ?: run { problem = "Say what it fetched."; return }
        val amount = parseNumber(quantity) ?: run { problem = "Say how much was sold."; return }
        if (cost.isNotBlank() && parseNumber(cost) == null) { problem = "The cost is not a number."; return }
        if (income.isNotBlank() && parseNumber(income) == null) { problem = "The income is not a number."; return }
        if (lot == null && named.isBlank()) { problem = "Say what it was."; return }
        problem = null
        saving = true
        scope.launch {
            try {
                if (lot != null) {
                    model.updateClosed(lot, uniffi.coffeecan.ClosedEdit(assetType, subtype, theme, account, owner, amount, purchased, parseNumber(cost), sold, fetched, parseNumber(income) ?: 0.0, note))
                } else {
                    val tax = view.accounts.firstOrNull { it.name == account }?.taxTreatment ?: ""
                    model.addClosed(uniffi.coffeecan.ClosedLot(
                        holding = named, name = named, assetType = assetType, subtype = subtype, theme = theme, account = account, owner = owner,
                        taxTreatment = tax, quantity = amount, purchaseDate = purchased, cost = parseNumber(cost), saleDate = sold,
                        proceeds = fetched, income = parseNumber(income) ?: 0.0, payments = emptyList(), currency = currency, note = note,
                        toView = null, row = 0u, taxKind = ""))
                }
                done()
            } catch (error: Exception) {
                problem = words(error)
                saving = false
            }
        }
    }

    Column(Modifier.fillMaxWidth().padding(start = if (lot == null) 0.dp else 22.dp, top = 6.dp, bottom = 14.dp)
               .border(1.dp, Ink.line, RoundedCornerShape(12.dp)).padding(14.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        // The portfolio's accounts and owners, and the ones it had if they are gone since.
        val accounts = (view.accounts.map { it.name } + listOfNotNull(lot?.account?.takeIf { it.isNotEmpty() })).distinct()
        val owners = (view.owners + listOfNotNull(lot?.owner?.takeIf { it.isNotEmpty() })).distinct()
        // How it is sorted and whose it was: first for a sale being added, last for one being put right.
        val what: @Composable () -> Unit = {
            Field("Asset type", assetType, "Optional") { assetType = it }
            val types = (listOf("Stocks", "Funds", "Bonds", "Crypto", "Gold", "Cash", "Real estate", "Private equity") +
                (view.holdings.map { it.assetType } + view.closed.map { it.assetType }).filter { it.isNotEmpty() && it != "Debt" }).distinct()
            Chips { for (type in types) Chip(type, assetType == type) { assetType = if (assetType == type) "" else type } }
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Field("Subtype", subtype, "Optional", Modifier.weight(1f)) { subtype = it }
                Field("Theme", theme, "Optional", Modifier.weight(1f)) { theme = it }
            }
            if (accounts.isNotEmpty()) {
                Eyebrow("Account it was in")
                Chips {
                    for (held in accounts) Chip(held, account == held) {
                        account = if (account == held) "" else held
                        val its = view.accounts.firstOrNull { it.name == held }?.owner.orEmpty()
                        if (account == held && its.isNotEmpty()) owner = its
                    }
                }
            }
            if (owners.isNotEmpty()) {
                Eyebrow("Whose it was")
                Chips { for (person in owners) Chip(person, owner == person) { owner = if (owner == person) "" else person } }
            }
        }
        if (lot == null) {
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Field("What it was", named, "A flat, a stock, a fund", Modifier.weight(1f), autofocus = true) { named = it }
                Field("Currency", currency, view.viewCurrency, Modifier.width(96.dp), typing = Typing.Code) { currency = it }
            }
            what()
        }
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Field("Sold on", saleDate, Dates.show("2026-11-20"), Modifier.weight(1f), typing = Typing.Date) { saleDate = it }
            Field("Proceeds$money", proceeds, "What it fetched", Modifier.weight(1f), typing = Typing.Number) { proceeds = it }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Field("Bought on", bought, "Not known", Modifier.weight(1f), typing = Typing.Date) { bought = it }
            Field("Cost$money", cost, "Not known", Modifier.weight(1f), typing = Typing.Number) { cost = it }
        }
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            Field("Quantity", quantity, "1", Modifier.weight(1f), typing = Typing.Number) { quantity = it }
            Field("Income while held", income, "None", Modifier.weight(1f), typing = Typing.Number) { income = it }
        }
        Field("Note", note, "Optional") { note = it }
        if (lot != null) what()
        problem?.let { Text(it, color = Ink.alert, fontSize = 13.sp) }
        if (confirmingDelete && !deleting && lot != null) {
            Text("Delete the record of this sale of ${lot.name.ifEmpty { lot.holding }}? Nothing goes back into your portfolio.",
                 color = Ink.text, fontSize = 15.sp, fontWeight = FontWeight.Medium)
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            Row(Modifier.weight(1f).offset(x = (-10).dp), verticalAlignment = Alignment.CenterVertically) {
                if (deleting) {
                    Text("Deleting it from your spreadsheet…", color = Ink.muted, fontSize = 13.sp, modifier = Modifier.padding(start = 10.dp, top = 8.dp, bottom = 8.dp))
                } else if (confirmingDelete) {
                    QuietButton("Cancel", strong = true) { confirmingDelete = false }
                } else if (lot != null && !saving) {
                    QuietButton("Delete") { confirmingDelete = true; problem = null }
                }
                if (saving) Text("Saving to your spreadsheet", color = Ink.muted, fontSize = 12.sp, modifier = Modifier.padding(start = 10.dp))
            }
            if (confirmingDelete && lot != null) {
                // The one filled button while the question stands: red, and it says what it does.
                if (!deleting) Text("Delete", color = Color.White, fontSize = 15.sp, fontWeight = FontWeight.SemiBold,
                    modifier = Modifier.clip(RoundedCornerShape(50)).background(Ink.alert).clickable {
                        if (!deleting) {
                            deleting = true
                            problem = null
                            scope.launch {
                                try {
                                    model.deleteClosed(lot)
                                    done()
                                } catch (error: Exception) {
                                    problem = words(error)
                                    deleting = false
                                    confirmingDelete = false
                                }
                            }
                        }
                    }.padding(horizontal = 22.dp, vertical = 12.dp))
            } else {
                if (!saving) QuietButton("Cancel") { done() }
                PrimaryButton(if (lot == null) "Add" else "Save", enabled = !saving) { save() }
            }
        }
    }
}
