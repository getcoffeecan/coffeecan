// The holding editor: add a holding or change one, its lots, what it pays,
// the payments received and a sale. It covers the whole screen. What the
// fields mean and how they are saved is in EditorState.kt.

package app.coffeecan

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.foundation.background
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.launch
import uniffi.coffeecan.HoldingView
import uniffi.coffeecan.SaleAsk
import uniffi.coffeecan.SymbolCheck
import uniffi.coffeecan.SymbolStatus

/** A few lines explaining a part of a form. */
@Composable
fun Hint(text: String, color: Color = Ink.muted) {
    Text(text, color = color, fontSize = 12.sp, lineHeight = 17.sp)
}

/** Chips that wrap onto as many lines as they need. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun Chips(content: @Composable () -> Unit) {
    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) { content() }
}

/** A text button set back so its words line up with the fields above it. */
@Composable
fun Aside(title: String, strong: Boolean = true, action: () -> Unit) {
    Row(Modifier.offset(x = (-10).dp)) { QuietButton(title, strong = strong, action = action) }
}

/** The small button that takes a row away. */
@Composable
private fun Remove(action: () -> Unit) {
    Text("−", color = Ink.muted, fontSize = 20.sp, modifier = Modifier.clickable(onClick = action).padding(horizontal = 8.dp, vertical = 8.dp))
}

/** A group of fields with room between them. */
@Composable
private fun Group(space: Int = 14, content: @Composable () -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(space.dp)) { content() }
}

/** Fields side by side, each given its share of the width. */
@Composable
private fun Line(content: @Composable androidx.compose.foundation.layout.RowScope.() -> Unit) {
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.Bottom, content = content)
}

@Composable
fun Editor(model: AppModel, target: HoldingView?) {
    val s = remember(target?.id) { EditorState(model, target) }
    val scope = rememberCoroutineScope()
    var confirmingClose by remember { mutableStateOf(false) }
    var confirmingDelete by remember { mutableStateOf(false) }
    // Whether deleting also takes the holding out of the history. Kept unless asked for.
    var deleteHistory by remember { mutableStateOf(false) }
    val close = { model.editor = null }
    // Development only: PRESET="trykind=Bank account" fills that kind in and saves it (EditorState.tryKind).
    androidx.compose.runtime.LaunchedEffect(target?.id) {
        val title = model.preset["trykind"]?.takeIf { model.development && target == null } ?: return@LaunchedEffect
        kotlinx.coroutines.delay(1000)
        if (s.tryKind(title) && s.save()) close()
    }
    // Closes the form, unless that would throw away something typed: then it asks first.
    val attemptClose = {
        if (!s.saving) {
            if (confirmingClose) confirmingClose = false else if (s.unsaved()) confirmingClose = true else close()
        }
    }
    BackHandler(onBack = attemptClose)
    val existing = s.existing

    Column(Modifier.fillMaxSize()) {
        Row(Modifier.fillMaxWidth().padding(start = 20.dp, end = 10.dp, top = 8.dp, bottom = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(existing?.name?.ifEmpty { existing.key } ?: "Add a holding", color = Ink.text, fontSize = 20.sp, fontFamily = Display, fontWeight = FontWeight.SemiBold,
                 maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f))
            QuietButton("Close", action = attemptClose)
        }
        Hairline()
        if (s.picking) {
            Starts(s) { scope.launch { s.lookUp() } }
            return@Column
        }
        Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(horizontal = 20.dp, vertical = 18.dp),
               verticalArrangement = Arrangement.spacedBy(30.dp)) {
            PriceSection(s) { scope.launch { s.lookUp() } }
            // What it is, then how much of it: the two things every holding needs. Its labels come after,
            // and what few holdings need is folded away under them.
            LotsSection(model, s)
            GroupingSection(s)
            if (s.paysIncome) IncomeSection(s)
            if (!s.debt && !s.isDebt && !s.isCash) PaymentsSection(s)
            if (existing != null && !existing.debt && existing.lots.isNotEmpty()) SaleSection(s, existing) { scope.launch { if (s.sell(existing)) close() } }
        }
        Hairline()
        Column(Modifier.padding(horizontal = 20.dp, vertical = 12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            s.problem?.let { Text(it, color = Ink.alert, fontSize = 13.sp) }
            if (confirmingClose) {
                Text("Close without saving what you typed?", color = Ink.text, fontSize = 13.sp)
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Row(Modifier.weight(1f).offset(x = (-10).dp)) { QuietButton("Discard", action = close) }
                    PrimaryButton("Keep editing") { confirmingClose = false }
                }
            } else {
                if (confirmingDelete && existing != null && !s.deleting) {
                    // Asked as a question, with its own two answers, so that the first press on Delete is seen to have done something.
                    Text("Delete ${existing.name.ifEmpty { existing.key }}? Its lots go with it.", color = Ink.text, fontSize = 15.sp, fontWeight = FontWeight.Medium)
                    // Something really held stays in the chart after it is gone; something entered by mistake should not.
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Text("Its past in the chart", color = Ink.text, fontSize = 13.sp)
                        Chip("Keep", !deleteHistory) { deleteHistory = false }
                        Chip("Remove too", deleteHistory) { deleteHistory = true }
                    }
                }
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Row(Modifier.weight(1f).offset(x = (-10).dp), verticalAlignment = Alignment.CenterVertically) {
                        if (s.deleting) {
                            // In place of the buttons, so that it is not pressed again.
                            Text(if (deleteHistory) "Deleting it and its past from your spreadsheet…" else "Deleting it from your spreadsheet…",
                                 color = Ink.muted, fontSize = 13.sp, modifier = Modifier.padding(start = 10.dp, top = 8.dp, bottom = 8.dp))
                        } else if (existing != null) {
                            if (confirmingDelete) {
                                QuietButton("Cancel", strong = true) { confirmingDelete = false; deleteHistory = false }
                            } else if (!s.saving) {
                                QuietButton("Delete") {
                                    confirmingDelete = true
                                    // Entered today and deleted today: most likely a mistake, so its past goes too unless kept.
                                    deleteHistory = model.enteredToday(existing.id)
                                }
                            }
                        }
                        if (s.saving && !s.deleting) Text("Saving to your spreadsheet", color = Ink.muted, fontSize = 12.sp, modifier = Modifier.padding(start = 10.dp))
                    }
                    if (confirmingDelete && existing != null) {
                        // The one filled button while the question stands: red, and it says what it does.
                        if (!s.deleting) Text("Delete", color = Color.White, fontSize = 15.sp, fontWeight = FontWeight.SemiBold,
                            modifier = Modifier.clip(RoundedCornerShape(50)).background(Ink.alert)
                                .clickable { scope.launch { if (s.delete(deleteHistory)) close() } }.padding(horizontal = 22.dp, vertical = 12.dp))
                    } else {
                        PrimaryButton(if (existing == null) "Add" else "Save", enabled = !s.saving && !s.checking) {
                            scope.launch { if (s.save()) close() }
                        }
                    }
                }
            }
        }
    }
}

// MARK: The first question

/** "What are you adding?": the kinds as squares, three across, under their groups. */
@Composable
private fun Starts(s: EditorState, lookUp: () -> Unit) {
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp, vertical = 18.dp),
           verticalArrangement = Arrangement.spacedBy(20.dp)) {
        Text("What are you adding?", color = Ink.muted, fontSize = 14.sp, fontWeight = FontWeight.Medium)
        for ((group, kinds) in StartGroups) {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(group.uppercase(), color = Ink.muted, fontSize = 11.sp, fontWeight = FontWeight.Medium, letterSpacing = 0.8.sp)
                for (row in kinds.chunked(3)) {
                    Row(Modifier.fillMaxWidth().height(IntrinsicSize.Min), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        for (start in row) {
                            Column(Modifier.weight(1f).fillMaxHeight().heightIn(min = 98.dp).clip(RoundedCornerShape(8.dp))
                                       .border(1.dp, Ink.line, RoundedCornerShape(8.dp))
                                       .clickable(onClickLabel = start.about) { if (s.begin(start)) lookUp() }
                                       .padding(start = 6.dp, end = 6.dp, top = 16.dp, bottom = 10.dp),
                                   horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp)) {
                                KindTile(start.glyph, start.sign, 34.dp)
                                Text(start.title, color = Ink.text, fontSize = 13.sp, fontWeight = FontWeight.Medium, textAlign = TextAlign.Center)
                            }
                        }
                        repeat(3 - row.size) { Spacer(Modifier.weight(1f)) }
                    }
                }
            }
        }
    }
}

// MARK: Price

@Composable
private fun PriceSection(s: EditorState, lookUp: () -> Unit) {
    Group {
        // What it is, and the way back to the first question.
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(s.kindTitle, color = Ink.text, fontSize = 15.sp, fontWeight = FontWeight.SemiBold)
            QuietButton("Change") { s.picking = true }
        }
        when (s.kind) {
            PriceKind.Market -> {
                Line {
                    Field("Symbol", s.symbol, "AAPL, LON:VOD, BTCUSD", Modifier.weight(1f), Typing.Code) {
                        // Symbols are upper case; the result stays while it is for this symbol.
                        s.symbol = it.uppercase()
                        if (s.check?.symbol?.uppercase() != s.symbol) s.check = null
                    }
                    QuietButton(if (s.checking) "Checking" else "Look up", strong = true) { if (!s.checking && s.symbol.isNotBlank()) lookUp() }
                }
                AlreadyHeld(s, s.symbol)
                val check = s.check
                if (check != null) CheckResult(check)
                else {
                    // The largest coins, for a holding that is crypto: a tap types the symbol as Google spells it and looks it up.
                    if (s.existing == null && s.kindTitle == "Crypto") Chips {
                        for (coin in s.catalog.symbols.filter { it.assetType == "Crypto" }) Chip(coin.label, false) {
                            s.symbol = coin.symbol
                            if (s.subtype.isEmpty() || s.catalog.symbols.any { it.subtype == s.subtype }) s.subtype = coin.subtype
                            lookUp()
                        }
                    }
                    Hint("Prices come from Google Finance. Look the symbol up to see what Google has for it.")
                }
            }
            PriceKind.Manual -> {
                ManualFields(s)
            }
            PriceKind.Formula -> {
                Field("Name", s.name) { s.name = it }
                AlreadyHeld(s, s.name)
                Field("Formula", s.formula, if (s.existing == null) "=IMPORTXML(…)" else "Leave empty to keep the current formula", typing = Typing.Code) { s.formula = it }
                Currency(s)
                Hint("Any Google Sheets formula that returns a price. One that fetches from a website needs a one-time approval in Google Sheets.")
            }
        }
    }
}

@Composable
private fun ManualFields(s: EditorState) {
    @Composable fun named(prompt: String) {
        Field("Name", s.name, prompt) { s.name = it }
        AlreadyHeld(s, s.name)
    }
    @Composable fun number(label: String, text: String, prompt: String, modifier: Modifier = Modifier, wrong: Boolean = false, change: (String) -> Unit) =
        Field(label, text, prompt, modifier, Typing.Number, wrong = wrong, change = change)
    @Composable fun date(label: String, text: String, example: String, modifier: Modifier = Modifier, change: (String) -> Unit) =
        Field(label, text, Dates.show(example), modifier, Typing.Date, change = change)

    when (s.preset) {
        Preset.Fund -> {
            named("SNSXX, SWVXX, Vanguard Federal Money Market")
            Line { number("Yield %", s.rate, "Optional", Modifier.weight(1f)) { s.rate = it } }
            Currency(s)
            Hint("Every share is worth 1, so the number of shares is the balance. Enter the shares under Details below: one entry is enough for a balance, or add one for each purchase and each account, with its own date. The yield is optional and is used for the income figures. An entry needs its date to count in Performance: without it there is nothing to measure its interest against.")
        }
        Preset.Deposit -> {
            named("Marcus 12-month CD, fixed deposit 2027")
            Line {
                number("Amount deposited", s.principal, "25,000", Modifier.weight(1.4f)) { s.principal = it }
                number("Interest %", s.rate, "4.5", Modifier.weight(1f)) { s.rate = it }
            }
            Currency(s)
            Line {
                date("Opened", s.opened, "2026-05-20", Modifier.weight(1f)) { s.opened = it }
                date("Matures", s.maturity, "2027-05-20", Modifier.weight(1f)) { s.maturity = it }
            }
            Hint("The value is estimated: it grows in a straight line from what you deposited to what it pays at maturity, with the yearly rate compounded once a year. If the interest is paid out to you as it is earned, use Bank account instead, so the value stays at the deposit.")
        }
        Preset.Bank -> {
            named("Chase checking, Ally savings, Acme LLC checking")
            Chips { for (kind in BankKinds) Chip(kind, s.subtype.equals(kind, ignoreCase = true)) { s.subtype = kind } }
            Line {
                number("Balance", s.value, "12,000", Modifier.weight(1.4f), wrong = s.valueWrong) { s.value = it }
                number("Interest %", s.rate, "Optional", Modifier.weight(1f)) { s.rate = it }
            }
            Currency(s)
            Hint(if (s.subtype.equals("Business checking", ignoreCase = true))
                     "Enter today's balance and update it here, or in the spreadsheet, when you check in. If you also list the business itself with a value, leave this cash out of that value, or it is counted twice."
                 else "Enter today's balance and update it here, or in the spreadsheet, when you check in. The interest rate is optional.")
        }
        Preset.Cash -> {
            named("Cash at home, Euros in the safe")
            number("Amount", s.value, "2,500", wrong = s.valueWrong) { s.value = it }
            Currency(s)
            Hint("Notes and coins in one currency. Add another holding for each other currency you keep.")
        }
        Preset.PrivateFund -> {
            named("Buyout fund IV, venture fund, real estate syndication")
            Line {
                number("Committed", s.commitment, "500,000", Modifier.weight(1f)) { s.commitment = it }
                number("Value now", s.value, "Last statement", Modifier.weight(1f), wrong = s.valueWrong) { s.value = it }
            }
            Currency(s)
            Hint("What you committed in all, and what your stake is worth by the fund's latest statement. Each capital call goes under Capital calls below, with its date and what you paid; what is left of the commitment is still to be called. Once the fund is saved, record what it pays back under Distributions received. From these the app works out the multiple and the yearly return.")
        }
        Preset.OffPlan -> {
            named("Marina tower flat, off-plan villa")
            Line {
                number("Contract price", s.contract, "1,000,000", Modifier.weight(1f)) { s.contract = it }
                number("Worth now", s.value, "Same as the price", Modifier.weight(1f), wrong = s.valueWrong) { s.value = it }
            }
            Currency(s)
            Hint("The price agreed for the whole property, and what the whole of it would be worth today; leave that empty to use the price. Enter the payments under Payment schedule below, the ones still to come included. The app counts the property at what it is worth less what is still to pay, and each payment is counted from its date on. A loan on it is added separately as a mortgage.")
        }
        Preset.Property -> {
            named("Family home, 12 Elm Street rental")
            number("Property value", s.value, "650,000", wrong = s.valueWrong) { s.value = it }
            Currency(s)
            Chips {
                Chip("Investment or rental", !s.livedIn && !s.vacation) { s.setLivedIn(false) }
                Chip("Home you live in", s.livedIn) { s.setLivedIn(true) }
                Chip("Vacation home", s.vacation) { s.setVacation() }
            }
            if (!s.livedIn) {
                if (!s.paysNothing) number("Net monthly income", s.income, "Optional, for rentals") { s.income = it }
                Chips { Chip("Pays no income", s.paysNothing) { s.paysNothing = !s.paysNothing } }
            }
            Hint(if (s.livedIn) "The value of the whole property today, which you keep up to date yourself. Who owns it, and how much of it, is set under Details. A home you live in counts in your net worth and is left out of target plans. A mortgage on it is added separately as a debt."
                 else "The value of the whole property today, which you keep up to date yourself. Who owns it, and how much of it, is set under Details. The income is for the part you own, after costs; for land or a flip, pick “Pays no income” and the Income view will not ask about it. A mortgage on it is added separately as a debt.")
        }
        Preset.Personal -> {
            named("Watch, car, jewellery, art")
            number("Value", s.value, "12,000", wrong = s.valueWrong) { s.value = it }
            Currency(s)
            Hint("What it would sell for today, which you keep up to date yourself. It counts in your net worth and is left out of target plans.")
        }
        Preset.Debt, Preset.Mortgage -> {
            val mortgage = s.preset == Preset.Mortgage
            named(if (mortgage) "Mortgage on 12 Elm Street" else "Pledged asset line, car loan, credit card")
            Line {
                number("Balance owed", s.value, "300,000", Modifier.weight(1.4f), wrong = s.valueWrong) { s.value = it }
                number("Interest %", s.rate, "Optional", Modifier.weight(1f)) { s.rate = it }
            }
            Currency(s)
            val properties = s.properties
            if (mortgage && properties.isNotEmpty()) {
                Group(7) {
                    Eyebrow("Secured by")
                    Chips {
                        for (property in properties) {
                            val on = property.key.equals(s.securedBy, ignoreCase = true)
                            Chip(property.name.ifEmpty { property.key }, on) { s.securedBy = if (on) "" else property.key }
                        }
                    }
                }
            }
            Hint("Enter what you owe today as a positive number. It counts against your net worth. Update the balance here, or in the spreadsheet, when it changes." + when {
                !mortgage -> " For a loan against a brokerage account, pick that account under Details."
                properties.isEmpty() -> " Add the property as Real estate first, and you can pick it here to see its equity."
                else -> " Pick the property it is on: the property then shows the loan and what is left as equity."
            })
        }
        Preset.Bond -> {
            named("T-bill May 2027, City 4% 2034")
            Line {
                date("Matures", s.maturity, "2027-05-20", Modifier.weight(1.3f)) { s.maturity = it }
                number("Coupon %", s.coupon, "0", Modifier.weight(1f)) { s.coupon = it }
                number("Per year", s.frequency, "2", Modifier.weight(0.8f)) { s.frequency = it }
            }
            number("Price per 100", s.value, "Estimated if empty", wrong = s.valueWrong) { s.value = it }
            Currency(s)
            Field("CUSIP or ISIN", s.identifier, "Optional", typing = Typing.Code) { s.identifier = it }
            Hint("Enter each purchase below as a lot: the face amount, the date and what you paid. With no price, the value is estimated: each lot moves in a straight line from what it cost to its face value at maturity. Type a price from your statement to use that instead.")
        }
        Preset.Plain -> {
            named("Mutual fund, private company shares")
            number("Value per unit", s.value, "650,000", wrong = s.valueWrong) { s.value = it }
            Currency(s)
            Hint("You keep this value up to date yourself, here or in the spreadsheet.")
        }
    }
}

/** The currency field, with codes offered under it while it is being typed. */
@Composable
private fun Currency(s: EditorState) {
    var choosing by remember { mutableStateOf(false) }
    Field("Currency", s.currency, "USD", Modifier.width(110.dp), Typing.Code, focused = { choosing = it }) { s.currency = it.uppercase().take(3) }
    if (choosing) {
        val found = s.currencyMatches()
        if (found.isEmpty()) {
            Hint("“${s.currency.trim()}” is not a currency code Coffee Can knows. Use the three-letter code, like USD or EUR.")
        } else {
            Chips { for (code in found) Chip(code, false) { s.currency = code } }
        }
    }
}

/** While adding: offers the holdings that match, so a second purchase goes into the holding that is already there. */
@Composable
private fun AlreadyHeld(s: EditorState, text: String) {
    val found = s.matches(text)
    if (found.isEmpty()) return
    Group(2) {
        Eyebrow("Already in your portfolio")
        for (holding in found) {
            Row(Modifier.fillMaxWidth().clickable { s.adopt(holding) }.padding(vertical = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(holding.key, color = Ink.text, fontSize = 13.sp)
                Text(if (holding.name != holding.key) holding.name else "", color = Ink.muted, fontSize = 13.sp, maxLines = 1, overflow = TextOverflow.Ellipsis,
                     modifier = Modifier.weight(1f))
                Text("Add a lot to it", color = Ink.muted, fontSize = 13.sp)
            }
        }
    }
}

@Composable
private fun CheckResult(check: SymbolCheck) {
    val (text, color) = when (check.status) {
        SymbolStatus.PRICED -> "${check.name ?: check.symbol}  ·  ${Format.number(check.price)} ${check.currency ?: ""}" to Ink.up
        SymbolStatus.KNOWN_BUT_UNPRICED -> "Google knows ${check.symbol} but is not giving a price right now. You can still add it." to Ink.down
        SymbolStatus.UNSUPPORTED_EXCHANGE -> "Google has no prices for this exchange. Press Change and pick “Something else” to keep its value yourself." to Ink.alert
        SymbolStatus.NOT_FOUND -> "Google has no price for “${check.symbol}”. Check the spelling. If it is right, Google does not cover it: this is common for money market funds and some mutual funds. Press Change and pick “Money market fund” or “Something else” to keep its value yourself." to Ink.alert
    }
    Text(text, color = color, fontSize = 13.sp)
}

// MARK: Grouping and income

/** A field with the values already in use offered underneath. With [asked], only while it says so; [focused] tells
 *  when the field takes the cursor and [chosen] when a suggestion is taken. */
@Composable
fun Suggesting(label: String, text: String, suggestions: List<String>, prompt: String = "", asked: Boolean = true,
               focused: ((Boolean) -> Unit)? = null, chosen: () -> Unit = {}, change: (String) -> Unit) {
    Group(8) {
        Field(label, text, prompt, focused = focused, change = change)
        val offered = suggestions.filter { !it.equals(text, ignoreCase = true) }
        if (asked && offered.isNotEmpty()) Chips { for (suggestion in offered) Chip(suggestion, false) { change(suggestion); chosen() } }
    }
}

@Composable
private fun GroupingSection(s: EditorState) {
    // Suggestions show for one field at a time: the one last tapped into, or the asset type while it is empty,
    // since every holding needs one. They stay until a choice is made or another field is tapped into.
    var choosing by remember { mutableStateOf("") }
    var moreOpen by remember { mutableStateOf(false) }
    Group(16) {
        Suggesting("Asset type", s.assetType, s.typeSuggestions,
                   asked = choosing == "Asset type" || (choosing.isEmpty() && s.assetType.isBlank()),
                   focused = { if (it) choosing = "Asset type" }, chosen = { choosing = "" }) {
            s.assetType = it
            s.typeChanged()
        }
        Suggesting("Subtype", s.subtype, s.subtypeSuggestions, asked = choosing == "Subtype",
                   focused = { if (it) choosing = "Subtype" }, chosen = { choosing = "" }) { s.subtype = it }
        Suggesting("Theme", s.theme, s.themeSuggestions, "Optional, for example AI or Rental", asked = choosing == "Theme",
                   focused = { if (it) choosing = "Theme" }, chosen = { choosing = "" }) { s.theme = it }
        val owed = s.debt || s.isDebt
        // The debt preset says so already, and a property is never one.
        val debtAsked = !s.isDebt && !s.isProperty && !s.isBank && !s.isDeposit && !s.isFund
        run {
            // What is set under "More options" is said beside it while it is folded, so that nothing set is out of sight.
            val set = listOfNotNull(
                "counts as a debt".takeIf { s.debt && debtAsked },
                "left out of target plans".takeIf { s.notInvestable && !owed },
                "counts as several types".takeIf { s.countsAs.isNotBlank() },
                "taxed its own way".takeIf { s.taxKind.isNotEmpty() },
                "has notes".takeIf { s.notes.isNotBlank() }).joinToString(", ")
            Row(Modifier.clickable { moreOpen = !moreOpen }.padding(vertical = 6.dp), verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Text("More options", color = Ink.muted, fontSize = 14.sp, fontWeight = FontWeight.Medium)
                if (!moreOpen && set.isNotEmpty()) Text(set, color = Ink.faint, fontSize = 13.sp, maxLines = 1,
                                                        overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
                Text(if (moreOpen) "\u25B4" else "\u25BE", color = Ink.muted, fontSize = 12.sp)
            }
            if (moreOpen) {
                Chips {
                    if (debtAsked) Chip(if (s.debt) "Counts as a debt" else "Count as a debt", s.debt) { s.debt = !s.debt }
                    if (!owed) Chip(if (s.notInvestable) "Left out of target plans" else "Leave out of target plans", s.notInvestable) { s.notInvestable = !s.notInvestable }
                }
                if (!owed && !s.isGold) {
                    Group(6) {
                        Field("Counts as, in target plans", s.countsAs, "Optional: US stocks 55%; Developed markets stocks 30%") { s.countsAs = it }
                        Hint("For a fund that holds several kinds of asset, such as a global fund. Name each part by a subtype or an asset type with its share, separated by semicolons. Each part is placed in your target plans as if it were held on its own; whatever is left over counts as the subtype above.")
                    }
                    // For the tax estimate. A debt and gold pay nothing to tax.
                    Group(7) {
                        Eyebrow("Income is taxed as")
                        Chips {
                            Chip("Usual for its type", s.taxKind.isEmpty()) { s.taxKind = "" }
                            Chip("Qualified dividends", s.taxKind == "qualified") { s.taxKind = "qualified" }
                            Chip("Ordinary income", s.taxKind == "ordinary") { s.taxKind = "ordinary" }
                            Chip("Tax-exempt", s.taxKind == "exempt") { s.taxKind = "exempt" }
                        }
                    }
                }
                // Every kind of holding has its notes. Kept as typed: nothing is worked out from them.
                NotesField("Notes", s.notes, "Optional: where its figures come from, links, a word for a partner or adviser", 5000) { s.notes = it }
            }
        }
    }
}

private val MonthNames = listOf("Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec")

@Composable
private fun IncomeSection(s: EditorState) {
    val cycles = listOf("Every month" to setOf(), "Mar Jun Sep Dec" to setOf(3u, 6u, 9u, 12u), "Jan Apr Jul Oct" to setOf(1u, 4u, 7u, 10u),
                        "Feb May Aug Nov" to setOf(2u, 5u, 8u, 11u))
    Group {
        Eyebrow("Income")
        Chips { Chip("Pays no income", s.paysNothing) { s.paysNothing = !s.paysNothing } }
        if (s.paysNothing) {
            Hint("Nothing is expected from it from here on. Payments it has already made are kept below and still count.")
        } else {
            Line {
                Field("Yield %", s.payYield, "Optional", Modifier.weight(1f), Typing.Number) { s.payYield = it }
                Field(if (s.costCurrency.isEmpty()) "Or dividend a share" else "Or dividend a share, ${s.costCurrency}", s.payDividend, "A year",
                      Modifier.weight(1.5f), Typing.Number) { s.payDividend = it }
            }
            Group(7) {
                Eyebrow("Paid in")
                Chips { for ((title, months) in cycles) Chip(title, s.payMonths == months) { s.payMonths = months } }
                Chips {
                    for (month in 1u..12u) Chip(MonthNames[month.toInt() - 1], month in s.payMonths) {
                        s.payMonths = if (month in s.payMonths) s.payMonths - month else s.payMonths + month
                    }
                }
            }
            Hint("For the Income view. The simple way is the yield: look it up now and then, and the year's income is spread over the months paid. A dividend per share, also for the whole year, is more exact and is used instead when both are filled in.")
        }
    }
}

// MARK: Lots

@Composable
private fun LotsSection(model: AppModel, s: EditorState) {
    val style = s.lotStyle
    val money = s.costCurrency
    Group {
        Eyebrow(when {
            s.simpleEntry || s.isFund -> "Details"
            s.isGold -> "Items"
            s.isPrivate -> "Capital calls"
            s.isOffPlan -> "Payment schedule"
            else -> "Lots"
        })
        if (s.simpleProperty || s.simpleDebt) {
            Line {
                Field(if (s.simpleDebt) "Started" else "Purchased", s.propertyDate, Dates.show(if (s.simpleDebt) "2021-06-01" else "2019-06-01"), Modifier.weight(1f), Typing.Date) { s.propertyDate = it }
                Field((if (s.simpleDebt) "Original amount" else "What you paid") + if (money.isEmpty()) "" else ", $money", s.propertyPaid,
                      if (s.simpleDebt) "Optional" else "For the part you own", Modifier.weight(1.3f), Typing.Number) { s.propertyPaid = it }
            }
        }
        for (lot in s.lots.toList()) {
            LotEditor(model, lot, style, money, removable = s.lots.size > 1) { s.lots.remove(lot) }
        }
        if (s.simpleProperty || s.simpleDebt) Aside("Split with another owner") { s.addOwner(s.lots) }
        if (!s.simpleEntry) {
            Aside(when {
                s.isGold -> "Add another item"
                s.isFund -> "Add another purchase"
                s.isPrivate -> "Add a capital call"
                s.isOffPlan -> "Add a payment"
                else -> "Add a lot"
            }) { s.lots += LotDraft.like(s.lots.lastOrNull()) }
        }
        val held = s.existing
        if (held != null && !s.simpleEntry && !s.isGold && !s.isPrivate && !s.isOffPlan && !s.isDebt && !model.viewOnly && !model.sample) {
            // The lots as the broker has them, in place of typing each: the import, opened on this holding.
            val context = androidx.compose.ui.platform.LocalContext.current
            var trouble by remember { mutableStateOf<String?>(null) }
            val choose = androidx.activity.compose.rememberLauncherForActivityResult(androidx.activity.result.contract.ActivityResultContracts.OpenDocument()) { uri ->
                if (uri != null) pickedFile(context, uri) { trouble = it }?.let { model.importLots(held, it) }
            }
            Aside("Import its lots from a file", strong = false) { choose.launch(AnyFile) }
            trouble?.let { Hint(it, Ink.alert) }
        }
        if (s.isOffPlan) {
            Hint(s.scheduleSummary(), if (s.scheduleTooMuch) Ink.alert else Ink.muted)
            Eyebrow("Fees and taxes", Modifier.padding(top = 10.dp))
            for (fee in s.fees.toList()) LotEditor(model, fee, LotStyle.Fee, money, removable = true) { s.fees.remove(fee) }
            Aside("Add a fee or tax") { s.fees += LotDraft() }
            Hint("What is paid on top of the price: a transfer or city tax, registration, an agent's or closing fee. It counts as money put in, so the gain and the return carry it, and it pays off none of the price. One dated ahead waits for its day like a payment.")
            Eyebrow("Owners", Modifier.padding(top = 10.dp))
            for (owner in s.planOwners.toList()) LotEditor(model, owner, LotStyle.Property, money, removable = s.planOwners.size > 1) { s.planOwners.remove(owner) }
            Aside("Split with another owner") { s.addOwner(s.planOwners) }
        }
        Hint(when {
            s.isOffPlan -> "One entry for each payment: the amount, and the day it was paid or is due. A payment dated ahead waits for its day; the Review page brings it up as it nears, and afterwards asks what was actually paid and when. Until you answer it counts as paid as planned. You can also change an amount or a date here at any time. Each owner's share is a percent of the whole property; an empty share is all of it."
            s.simpleProperty -> "When it was bought and what was paid for the part you own, which gives the gain and draws its past on the chart. Each owner's share is a percent of the whole${if (s.isPersonal) "" else " property"}; an empty share is all of it."
            s.simpleDeposit -> "Optional: the account it is held in, or whose it is."
            s.isCash -> "Optional: whose cash it is."
            s.simpleBank -> "Optional: whose account it is. For a business account, the business can be the owner."
            s.simpleDebt -> "Optional: when the debt started and how much it was for, which draws its past on the chart. Pick who owes it. For a debt shared between owners, each one's share is a percent of the whole; an empty share is all of it."
            s.isFund -> "The number of shares in each account, as your statement shows it. Update it here, or in the spreadsheet, when you check in."
            s.isPrivate -> "One entry for each capital call: the day you paid and how much. The fund's value is shared between the calls by what each one paid in. A call you know is coming can be entered with its date ahead: it waits for its day, the Review page brings it up as it nears, and afterwards asks what was actually paid."
            s.isGold -> "Each entry is one kind of item: how many, what one weighs, and its karat. It is valued as the pure gold in it at today's gold price, so jewellery counts for its gold only. For a coin sold by its gold content, such as a 1 oz Krugerrand or Eagle, enter 1 oz at 24k."
            s.isBond -> "Each lot is one purchase: the face amount (what it pays at maturity), when you bought it, what you paid in total, and where it is held."
            else -> "Each lot is one purchase: how many, when, what it cost in total, and where it is held. For a house or an account balance, use a quantity of 1."
        })
    }
}

/** One lot in the holding editor: its figures, and where it is held. */
@Composable
private fun LotEditor(model: AppModel, lot: LotDraft, style: LotStyle, currency: String, removable: Boolean, remove: () -> Unit) {
    var choosing by remember(lot.id) { mutableStateOf(false) }
    var creating by remember(lot.id) { mutableStateOf(false) }
    // A gold lot is folded to one line until it is tapped. A new one starts open.
    var folded by remember(lot.id) { mutableStateOf(lot.original != null) }
    val accounts = model.view?.accounts ?: emptyList()
    val owners = model.view?.owners ?: emptyList()
    val cost = { label: String -> if (currency.isEmpty()) label else "$label, $currency" }
    val gold = style == LotStyle.Gold

    Group(8) {
        if (gold) {
            Row(Modifier.fillMaxWidth().clickable { folded = !folded }.padding(vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(if (folded) "›" else "⌄", color = Ink.faint, fontSize = 14.sp, modifier = Modifier.width(18.dp))
                Text(lot.goldSummary(), color = Ink.text, fontSize = 13.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis,
                     modifier = Modifier.weight(1f))
                if (folded) lot.fineOunces()?.let { Text("${Format.number(it * OunceGrams, 1)} g pure", color = Ink.muted, fontSize = 12.sp) }
            }
            if (!folded) {
                Line {
                    Field("Description", lot.note, "Wedding bangles, Krugerrands, 100 g bar", Modifier.weight(1f)) { lot.note = it }
                    Remove(remove)
                }
                if (lot.weighed(true)) {
                    Line {
                        Field("Count", lot.count, "1", Modifier.weight(0.8f), Typing.Number) { lot.count = it }
                        Field("Weight each, ${lot.unit}", lot.weight, "10", Modifier.weight(1.4f), Typing.Number) { lot.weight = it }
                        Field("Karat", lot.karat, "22", Modifier.weight(0.9f), Typing.Number) { lot.karat = it }
                    }
                    Chips {
                        for ((unit, _) in GoldUnits) Chip(unit, lot.unit == unit) { lot.unit = unit }
                        Spacer(Modifier.width(4.dp))
                        for (karat in listOf("24", "22", "21", "18", "14")) Chip("${karat}k", lot.karat == karat) { lot.karat = karat }
                    }
                } else {
                    // Entered in the spreadsheet as a plain quantity: it stays that way.
                    Field("Troy ounces of pure gold", lot.quantity, "1", typing = Typing.Number) { lot.quantity = it }
                }
                Line {
                    Field("Bought", lot.date, Dates.show("2024-03-15"), Modifier.weight(1f), Typing.Date) { lot.date = it }
                    Field(cost("Total cost"), lot.cost, "Optional", Modifier.weight(1.3f), Typing.Number) { lot.cost = it }
                }
                if (lot.weighed(true)) lot.fineOunces()?.let {
                    Text("${Format.number(it * OunceGrams, 2)} g of pure gold, ${Format.number(it, 4)} troy oz", color = Ink.muted, fontSize = 13.sp)
                }
            }
        }
        if (!gold || !folded) {
            when (style) {
                LotStyle.Bank, LotStyle.Gold -> {}
                LotStyle.Property -> Line {
                    Field("Share %", lot.share, "100", Modifier.width(110.dp), Typing.Number) { lot.share = it }
                    Spacer(Modifier.weight(1f))
                    if (removable) Remove(remove)
                }
                LotStyle.Instalment, LotStyle.Fee -> {
                    Line {
                        Field(cost("Amount"), lot.cost, if (style == LotStyle.Fee) "40,000" else "100,000", Modifier.weight(1f), Typing.Number) { lot.cost = it }
                        Field("Date", lot.date, Dates.show("2027-06-01"), Modifier.weight(1f), Typing.Date) { lot.date = it }
                    }
                    Line {
                        Field("What for", lot.note, if (style == LotStyle.Fee) "Registration" else "Deposit", Modifier.weight(1f)) { lot.note = it }
                        if (removable) Remove(remove)
                    }
                }
                LotStyle.Call -> Line {
                    Field("Called on", lot.date, Dates.show("2024-03-15"), Modifier.weight(1f), Typing.Date) { lot.date = it }
                    Field(cost("Amount paid"), lot.cost, "100,000", Modifier.weight(1.3f), Typing.Number) { lot.cost = it }
                    if (removable) Remove(remove)
                }
                LotStyle.Fund -> Line {
                    Field("Shares", lot.quantity, "12,000", Modifier.weight(1.2f), Typing.Number) { lot.quantity = it }
                    Field("Held since", lot.date, "Optional", Modifier.weight(1f), Typing.Date) { lot.date = it }
                    if (removable) Remove(remove)
                }
                LotStyle.Units, LotStyle.Face -> {
                    Line {
                        Field(if (style == LotStyle.Face) "Face amount" else "Quantity", lot.quantity, if (style == LotStyle.Face) "10,000" else "1",
                              Modifier.weight(1f), Typing.Number) { lot.quantity = it }
                        Field("Bought", lot.date, Dates.show("2024-03-15"), Modifier.weight(1.1f), Typing.Date) { lot.date = it }
                    }
                    Line {
                        Field(cost("Total cost"), lot.cost, "Optional", Modifier.weight(1f), Typing.Number) { lot.cost = it }
                        Remove(remove)
                    }
                }
            }
            // A payment on a schedule has no place of its own: the owners are set beside it.
            if (style != LotStyle.Instalment && style != LotStyle.Fee) {
                val account = accounts.firstOrNull { it.name == lot.account }
                val held = when {
                    account != null -> if (account.owner.isEmpty()) account.name else "${account.name}  ·  ${account.owner}"
                    lot.account.isNotEmpty() -> lot.account
                    style == LotStyle.Bank -> lot.owner.ifEmpty { "Owner not set" }
                    else -> if (lot.owner.isEmpty()) "Not in an account" else "Not in an account  ·  ${lot.owner}"
                }
                Aside("$held  ${if (choosing) "⌃" else "⌄"}", strong = lot.account.isNotEmpty() || lot.owner.isNotEmpty()) {
                    choosing = !choosing
                    creating = false
                }
                if (choosing) {
                    Group(10) {
                        Chips {
                            for (each in accounts) Chip(each.name, lot.account == each.name) {
                                lot.account = each.name
                                choosing = false
                            }
                            Chip("Not in an account", lot.account.isEmpty()) { lot.account = "" }
                            Chip("New account", creating) { creating = !creating }
                        }
                        if (creating) {
                            NewAccountForm(model) { name ->
                                lot.account = name
                                creating = false
                                choosing = false
                            }
                        } else if (lot.account.isEmpty()) {
                            // Held directly, like a house: say whose it is.
                            Suggesting("Owner", lot.owner, owners, "Optional, for example your name or a trust") { lot.owner = it }
                        }
                    }
                }
            }
        }
        Hairline()
    }
}

// MARK: Accounts

/** How an account's contents are taxed: suggestions that exist in most countries, or anything the user types. */
@Composable
fun TaxTreatmentPicker(treatment: String, change: (String) -> Unit) {
    val suggestions = remember { uniffi.coffeecan.catalog().taxTreatments }
    Group(8) {
        Eyebrow("Tax treatment")
        Chips { for (each in suggestions) Chip(each.name, treatment.equals(each.name, ignoreCase = true)) { change(each.name) } }
        suggestions.firstOrNull { it.name.equals(treatment, ignoreCase = true) }?.let { Hint(it.examples) }
        Field("", treatment, "Or type your own, for example the name your country uses", change = change)
    }
}

/** Creates an account in place. */
@Composable
fun NewAccountForm(model: AppModel, created: (String) -> Unit) {
    var name by remember { mutableStateOf("") }
    var owner by remember { mutableStateOf("") }
    var treatment by remember { mutableStateOf("Taxable") }
    var saving by remember { mutableStateOf(false) }
    var problem by remember { mutableStateOf<String?>(null) }
    val scope = rememberCoroutineScope()
    Column(Modifier.fillMaxWidth().border(1.dp, Ink.line, RoundedCornerShape(10.dp)).padding(14.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Field("Account name", name, "Schwab brokerage ..123") { name = it }
        Suggesting("Owner", owner, model.view?.owners ?: emptyList(), "Who owns what is in it") { owner = it }
        TaxTreatmentPicker(treatment) { treatment = it }
        problem?.let { Text(it, color = Ink.alert, fontSize = 13.sp) }
        PrimaryButton(if (saving) "Creating" else "Create account", enabled = !saving && name.isNotBlank()) {
            saving = true
            problem = null
            scope.launch {
                try {
                    model.addAccount(name, owner, treatment)
                    created(name.trim())
                } catch (error: Exception) {
                    problem = words(error)
                }
                saving = false
            }
        }
    }
}

// MARK: Payments and selling

@Composable
private fun PaymentsSection(s: EditorState) {
    val money = s.costCurrency
    // The accounts a payment can be recorded for: those this holding is held in first, then the others, since the
    // lots that earned an old payment may be gone.
    val accounts = s.paymentAccounts()
    var choosing by remember { mutableStateOf<Long?>(null) }
    fun text(payment: PaymentDraft) = payment.note.trim()
    Group {
        Eyebrow(if (s.isPrivate) "Distributions received" else "Payments received")
        for (payment in s.payments.toList()) {
            Group(8) {
                Line {
                    Field("Date", payment.date, Dates.show("2026-09-15"), Modifier.weight(1f), Typing.Date) { payment.date = it }
                    Field(if (money.isEmpty()) "Amount" else "Amount, $money", payment.amount, "In total", Modifier.weight(1f), Typing.Number) { payment.amount = it }
                }
                // Which account was paid: one of the portfolio's, or none, in place of a free note. Returns give the
                // payment to the lots in that account.
                Line {
                    val text = payment.note.trim()
                    val named = accounts.any { it.equals(text, ignoreCase = true) }
                    val paidTo = when {
                        text.isEmpty() -> "No account"
                        named -> text
                        // Words from when the column was a free note.
                        else -> "$text (not an account)"
                    }
                    androidx.compose.foundation.layout.Box(Modifier.weight(1f)) {
                        if (accounts.isNotEmpty() || text.isNotEmpty()) {
                            Aside("$paidTo  ${if (choosing == payment.id) "⌃" else "⌄"}", strong = named) {
                                choosing = if (choosing == payment.id) null else payment.id
                            }
                        }
                    }
                    Remove { s.payments.remove(payment) }
                }
                if (choosing == payment.id) Chips {
                    for (name in accounts) Chip(name, name.equals(text(payment), ignoreCase = true)) {
                        payment.note = name
                        choosing = null
                    }
                    Chip("No account", payment.note.isEmpty()) {
                        payment.note = ""
                        choosing = null
                    }
                }
                Hairline()
            }
        }
        Aside("Add a payment") { s.payments += PaymentDraft() }
        Hint("What it actually paid you: dividends, interest, rent, distributions. Enter the whole amount received on each date. Once a holding has payments here, its return uses them and no longer estimates its income from the yield.")
    }
}

@Composable
private fun SaleSection(s: EditorState, holding: HoldingView, sell: () -> Unit) {
    val money = s.costCurrency
    val cost = { label: String -> if (money.isEmpty()) label else "$label, $money" }
    Group {
        Eyebrow("Sold it?")
        if (!s.selling) {
            Aside("Record a sale", strong = false) { s.startSale(holding) }
        } else {
            Field("Sale date", s.saleDate, Dates.show("2026-11-20"), Modifier.width(160.dp), Typing.Date) { s.saleDate = it }
            Line {
                if (s.saleAsk == SaleAsk.UNITS) Field(cost("Price per unit"), s.salePrice, "This, or the total", Modifier.weight(1f), Typing.Number) { s.salePrice = it; s.workOutSaleTotal(holding) }
                Field(cost("Total proceeds"), s.saleTotal, when (s.saleAsk) { SaleAsk.UNITS -> "This, or the price"; SaleAsk.SHARES -> if (holding.lots.size > 1) "Fills the lots, oldest first" else "Or the shares below"; else -> "What it fetched" }, Modifier.weight(1f), Typing.Number) { s.typedSaleTotal(holding, it) }
            }
            if (s.saleAsk != SaleAsk.WHOLE) {
                holding.lots.forEachIndexed { index, lot ->
                    Line {
                        Field(if (index > 0) "" else when (s.saleAsk) { SaleAsk.SHARES -> "Shares sold"; SaleAsk.FACE -> "Face sold"; else -> "Quantity sold" }, s.saleQuantities[lot.id] ?: "", "Empty to keep it", Modifier.width(130.dp), Typing.Number) {
                            s.saleQuantities = s.saleQuantities + (lot.id to it)
                            s.workOutSaleTotal(holding)
                        }
                        Text("of ${Format.number(lot.quantity ?: 0.0, 6)}" + (lot.purchaseDate?.let { ", bought ${Dates.show(it)}" } ?: "")
                                 + if (lot.account.isEmpty()) "" else ", ${lot.account}",
                             color = Ink.muted, fontSize = 13.sp, maxLines = 2, modifier = Modifier.weight(1f).padding(bottom = 8.dp))
                    }
                }
            } else {
                Hint("This records the sale of all of it.")
            }
            Field("Note", s.saleNote, "Optional: why you sold, for later") { s.saleNote = it }
            Hint("What is sold moves to Sold with its cost, the sale and its share of every payment recorded above, and leaves your portfolio. Payments typed above are saved with it; other changes on this page are not.")
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                PrimaryButton(if (s.saving) "Saving" else "Record the sale", enabled = !s.saving, action = sell)
                QuietButton("Cancel") { if (!s.saving) s.selling = false }
            }
        }
    }
}
