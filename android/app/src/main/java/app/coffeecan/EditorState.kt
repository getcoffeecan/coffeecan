// What the holding editor holds while it is open, and how that becomes rows
// in the spreadsheet. The same rules as the Mac and iPhone apps' Editing.swift:
// keep the two in step.

package app.coffeecan

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import java.math.BigDecimal
import java.math.RoundingMode
import java.time.LocalDate
import java.time.temporal.ChronoUnit
import kotlin.math.abs
import kotlin.math.pow
import kotlin.math.roundToLong
import uniffi.coffeecan.BondTerms
import uniffi.coffeecan.CoffeeCanException
import uniffi.coffeecan.CountsAs
import uniffi.coffeecan.Distribution
import uniffi.coffeecan.HoldingChanges
import uniffi.coffeecan.HoldingView
import uniffi.coffeecan.LotChanges
import uniffi.coffeecan.LotEdit
import uniffi.coffeecan.LotView
import uniffi.coffeecan.NewHolding
import uniffi.coffeecan.NewLot
import uniffi.coffeecan.OffPlanView
import uniffi.coffeecan.Pieces
import uniffi.coffeecan.PortfolioView
import uniffi.coffeecan.PriceInput
import uniffi.coffeecan.Sale
import uniffi.coffeecan.SymbolCheck
import uniffi.coffeecan.SymbolStatus
import uniffi.coffeecan.catalog
import uniffi.coffeecan.parseCounts

/** Something typed that cannot be saved: a sentence the form shows. */
class FormError(message: String) : Exception(message)

/** An error as a sentence for the user. */
fun words(error: Throwable): String = when (error) {
    is FormError -> error.message ?: ""
    is CoffeeCanException.InvalidInput -> error.reason.replaceFirstChar { it.uppercase() } + "."
    else -> (error.message ?: error.toString()).lineSequence().first()
}

object Dates {
    /**
     * How dates are typed and shown (Isaac, 2026-12-06: day first and spelled months too, and a start that follows
     * the device's region). The spreadsheet always holds year-month-day. As Dates in Editing.swift.
     */
    enum class Style(val key: String, val example: String) {
        Iso("iso", "2019-10-16"), Us("us", "10/16/2019"), DayFirst("dayFirst", "16/10/2019"), Words("words", "16 Oct 2019");

        companion object {
            fun of(key: String?): Style? = entries.firstOrNull { it.key == key }

            /** Where nothing was chosen: as the device's region writes dates. */
            val regional: Style get() = if (monthFirstRegion) Us else if (yearFirstRegion) Iso else DayFirst
        }
    }

    var style = Style.Iso

    private val region: String get() = java.util.Locale.getDefault().country
    private val monthFirstRegion get() = region in setOf("US", "PH", "PR", "GU", "VI", "AS", "MP", "UM", "FM", "PW", "MH")
    private val yearFirstRegion get() = region in setOf("CN", "JP", "KR", "KP", "TW", "HU", "LT", "SE", "MN", "CA")
    private val Months = listOf("Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec")

    fun today(): String = LocalDate.now().toString()

    /**
     * Reads a date as typed. Year-month-day is always understood, and so is a month written as a word. Figures with
     * strokes or dots are read in the order of the chosen format; where that format spells the month, in the order
     * of the device's region.
     */
    fun parse(text: String): LocalDate? {
        val typed = text.trim()
        runCatching { return LocalDate.parse(typed) }
        val words = typed.split(' ', ',', '.', '/', '-').filter { it.isNotEmpty() }
        if (words.size != 3) return null
        fun month(word: String): Int? =
            if (word.length < 3) null else Months.indexOfFirst { word.lowercase().startsWith(it.lowercase()) }.takeIf { it >= 0 }?.plus(1)
        val day: Int?
        val monthNumber: Int?
        val second = month(words[1])
        val first = month(words[0])
        when {
            second != null -> { day = words[0].toIntOrNull(); monthNumber = second }
            first != null -> { day = words[1].toIntOrNull(); monthNumber = first }
            else -> {
                if (style == Style.Iso || typed.contains(' ')) return null
                val monthFirst = style == Style.Us || (style == Style.Words && monthFirstRegion)
                day = words[if (monthFirst) 1 else 0].toIntOrNull()
                monthNumber = words[if (monthFirst) 0 else 1].toIntOrNull()
            }
        }
        var year = words[2].toIntOrNull() ?: return null
        if (day == null || monthNumber == null) return null
        // Two digits: 69 and under is this century.
        if (year < 100) year += if (year < 70) 2000 else 1900
        if (year !in 1000..9999) return null
        return runCatching { LocalDate.of(year, monthNumber, day) }.getOrNull()
    }

    /** A date as typed, as the spreadsheet holds it. */
    fun normal(text: String): String? = parse(text)?.toString()

    /** A year-month-day date in the chosen format. */
    fun show(text: String): String {
        if (style == Style.Iso) return text
        val date = runCatching { LocalDate.parse(text) }.getOrNull() ?: return text
        return when (style) {
            Style.Iso -> text
            Style.Us -> "${date.monthValue}/${date.dayOfMonth}/${date.year}"
            Style.DayFirst -> "${date.dayOfMonth}/${date.monthValue}/${date.year}"
            Style.Words -> "${date.dayOfMonth} ${Months[date.monthValue - 1]} ${date.year}"
        }
    }

    fun hint(example: String): String = when (style) {
        Style.Iso -> "year-month-day"
        Style.Us -> "month/day/year"
        Style.DayFirst -> "day/month/year"
        Style.Words -> "day, month and year"
    } + ", like ${show(example)}"
}

/** A number typed by the user. Accepts thousands separators. */
fun parseNumber(text: String): Double? = text.trim().replace(",", "").takeIf { it.isNotEmpty() }?.toDoubleOrNull()

/** A number as a field shows it: thousands grouped as everywhere else, as many decimals as it has, up to eight. `parseNumber` reads it back. */
fun plain(value: Double): String =
    if (value.isNaN() || value.isInfinite()) ""
    else java.text.DecimalFormat("#,##0.########", java.text.DecimalFormatSymbols(java.util.Locale.US)).apply { roundingMode = RoundingMode.HALF_UP }.format(BigDecimal(value))

enum class PriceKind(val title: String) { Market("Market price"), Manual("My own value"), Formula("Formula") }

/** What an own-value holding is, which decides what the form asks for. */
enum class Preset(val title: String) {
    Plain("Plain value"), Bank("Bank account"), Deposit("Deposit or CD"), Fund("Money market fund"), Bond("Bond or bill"),
    Property("Real estate"), OffPlan("Property under construction"),
    /** Something used and not invested in: a watch, a car, jewellery, art. Entered like a property, and left out of target plans. */
    Personal("Personal item"),
    PrivateFund("Private fund"), Mortgage("Mortgage"), Debt("Debt"),
}

/** What a lot's fields mean for the holding it belongs to. */
enum class LotStyle { Units, Face, Property, Bank, Gold, Fund, Call, Instalment, Fee }

/** The symbol physical gold is priced with: gold per troy ounce. */
const val GoldSymbol = "COMEX:GCW00"
const val OunceGrams = 31.1034768

/** Weights gold is entered in, and the grams in one of each. */
val GoldUnits = listOf("g" to 1.0, "oz" to OunceGrams, "tola" to 11.6638038, "kg" to 1000.0)
val BankKinds = listOf("Checking", "Savings", "Business checking")
val CommonCurrencies = listOf("USD", "EUR", "GBP", "CAD", "AUD", "CHF", "JPY", "AED", "SGD", "INR")

private var serial = 0L

/** A payment received, while it is being typed. */
class PaymentDraft(paid: Distribution? = null) {
    val id = serial++
    var date by mutableStateOf(paid?.let { Dates.show(it.date) } ?: "")
    var amount by mutableStateOf(paid?.let { plain(it.amount) } ?: "")
    var note by mutableStateOf(paid?.note ?: "")
    /** Kept from the spreadsheet; a new payment gets the holding's usual kind. */
    val kind = paid?.kind ?: ""
}

/** One lot as the form holds it. */
class LotDraft(val original: LotView? = null) {
    val id = serial++
    var quantity by mutableStateOf(original?.quantity?.let(::plain) ?: "")
    var date by mutableStateOf(original?.purchaseDate?.let(Dates::show) ?: "")
    var cost by mutableStateOf(original?.costBasis?.let(::plain) ?: "")
    /** The account's name, or empty when the lot is held outside any account. */
    var account by mutableStateOf(original?.account ?: "")
    /** Who owns it. In an account the owner is the account's, not the lot's. */
    var owner by mutableStateOf(original?.takeIf { it.account.isEmpty() }?.owner ?: "")
    /** Properties and debts: this owner's share of the whole, in percent. */
    var share by mutableStateOf("")
    var note by mutableStateOf(original?.note ?: "")
    /** Physical gold: how many pieces, what one weighs, in what, and how pure. */
    var count by mutableStateOf(original?.pieces?.let { plain(it.count) } ?: "")
    var weight by mutableStateOf(original?.pieces?.let { plain(it.weight) } ?: "")
    var unit by mutableStateOf(original?.pieces?.let { p -> GoldUnits.firstOrNull { it.first == p.unit.lowercase() }?.first ?: p.unit } ?: "g")
    var karat by mutableStateOf(original?.pieces?.let { plain(it.karat) } ?: "")
    /** A schedule row still to be confirmed, and its date and amount as they were read. */
    var planned = original?.planned ?: false
    var plannedAs = "${original?.purchaseDate ?: ""}|${original?.costBasis?.let(::plain) ?: ""}"

    companion object {
        /** A new lot that starts where the previous one is held. */
        fun like(previous: LotDraft?) = LotDraft().apply {
            account = previous?.account ?: ""
            owner = previous?.owner ?: ""
        }
    }

    val isEmpty: Boolean get() = listOf(quantity, date, cost, weight, note).all { it.isBlank() }
    private val ownOwner: String get() = if (account.isEmpty()) owner.trim() else ""

    /** Entered by weight: a gold lot, unless it came from the sheet as a plain quantity. */
    fun weighed(gold: Boolean) = gold && (original == null || original.pieces != null)

    /** The pieces as typed. */
    fun pieces(gold: Boolean): Pieces? {
        if (!weighed(gold)) return null
        val number = if (count.isBlank()) 1.0 else parseNumber(count)
        if (number == null || number <= 0) throw FormError("“$count” is not a number of pieces.")
        val each = parseNumber(weight)?.takeIf { it > 0 } ?: throw FormError("Enter what one piece weighs.")
        val purity = parseNumber(karat.lowercase().replace("k", ""))?.takeIf { it > 0 && it <= 24 } ?: throw FormError("Enter the karat, a number up to 24.")
        return Pieces(number, each, unit, purity)
    }

    /** The pure gold in troy ounces, when enough is typed to tell. */
    fun fineOunces(): Double? {
        val pieces = runCatching { pieces(true) }.getOrNull() ?: return null
        val grams = GoldUnits.firstOrNull { it.first == pieces.unit }?.second ?: return null
        return pieces.count * pieces.weight * grams * pieces.karat / 24 / OunceGrams
    }

    /** One line saying what a gold lot is, while it is folded away. */
    fun goldSummary(): String {
        val parts = mutableListOf<String>()
        if (note.isNotBlank()) parts += note.trim()
        runCatching { pieces(true) }.getOrNull()?.let { parts += "${plain(it.count)} × ${plain(it.weight)} ${it.unit}, ${plain(it.karat)}k" }
        if (!weighed(true)) parseNumber(quantity)?.let { parts += "${plain(it)} oz of pure gold" }
        return if (parts.isEmpty()) "New item" else parts.joinToString("  ·  ")
    }

    /** Whether the row, as typed, is still a plan: dated ahead, or in the past, never confirmed and left as it was. */
    fun staysPlanned(plansAhead: Boolean, day: String?, amount: Double?): Boolean {
        if (!plansAhead || day == null) return false
        if (day > Dates.today()) return true
        return planned && plannedAs == "$day|${amount?.let(::plain) ?: ""}"
    }

    /** The lot as a new row, with the figures the holding's kind puts in place of the typed ones. */
    fun asNew(quantity: String = this.quantity, date: String = this.date, cost: String = this.cost, gold: Boolean = false, plansAhead: Boolean = false): NewLot {
        val pieces = pieces(gold)
        // By weight, the quantity is the pure gold in troy ounces.
        val amount = (if (pieces == null) parseNumber(quantity) else fineOunces()) ?: throw FormError("Each lot needs a quantity.")
        if (cost.isNotBlank() && parseNumber(cost) == null) throw FormError("“$cost” is not a number.")
        val day = date.trim()
        if (day.isNotEmpty() && Dates.parse(day) == null) throw FormError("Write the purchase date as ${Dates.hint("2024-03-15")}.")
        val dated = if (day.isEmpty()) null else Dates.normal(day)
        return NewLot(amount, dated, parseNumber(cost), account.ifEmpty { null }, ownOwner.ifEmpty { null }, pieces, note.trim().ifEmpty { null },
                      staysPlanned(plansAhead, dated, parseNumber(cost)), false)
    }

    /** What changed against the lot in the sheet, if anything. */
    fun changes(new: NewLot): LotChanges? {
        val original = original ?: return null
        var changes = LotChanges()
        var changed = false
        if (new.pieces != original.pieces) {
            changes = changes.copy(pieces = new.pieces, clearPieces = new.pieces == null)
            changed = true
        } else if (new.pieces == null && new.quantity != original.quantity) {
            changes = changes.copy(quantity = new.quantity)
            changed = true
        }
        if ((new.note ?: "") != original.note) {
            changes = changes.copy(note = new.note ?: "")
            changed = true
        }
        if (new.planned != original.planned) {
            changes = changes.copy(planned = new.planned)
            changed = true
        }
        if (new.purchaseDate != original.purchaseDate) {
            changes = changes.copy(purchaseDate = new.purchaseDate, clearPurchaseDate = new.purchaseDate == null)
            changed = true
        }
        if (new.costBasis != original.costBasis) {
            changes = changes.copy(costBasis = new.costBasis, clearCostBasis = new.costBasis == null)
            changed = true
        }
        if (account != original.account) {
            changes = changes.copy(account = account)
            changed = true
        }
        val before = if (original.account.isEmpty()) original.owner else ""
        if (ownOwner != before || (account.isEmpty() && original.account.isNotEmpty())) {
            changes = changes.copy(owner = ownOwner)
            changed = true
        }
        return if (changed) changes else null
    }
}

/** A lot with the figures it is saved with. */
private class Saved(val lot: LotDraft, val quantity: String = lot.quantity, val date: String = lot.date, val cost: String = lot.cost,
                    val gold: Boolean = false, val plansAhead: Boolean = false) {
    fun asNew() = lot.asNew(quantity, date, cost, gold, plansAhead)
}

class EditorState(private val model: AppModel, target: HoldingView?) {
    val catalog = catalog()
    private val view: PortfolioView? get() = model.view
    val holdings: List<HoldingView> get() = view?.holdings ?: emptyList()

    /** The holding being changed: the one opened, or one picked from the matches while adding. */
    var existing by mutableStateOf(target)
        private set

    var kind by mutableStateOf(PriceKind.Market)
    var preset by mutableStateOf(Preset.Plain)
        private set
    var symbol by mutableStateOf("")
    var name by mutableStateOf("")
    var value by mutableStateOf("")
    /** Save was refused over the value: its box is outlined until a number stands in it. */
    var valueRefused by mutableStateOf(false)
    val valueWrong get() = valueRefused && parseNumber(value) == null
    var formula by mutableStateOf("")
    var currency by mutableStateOf(view?.viewCurrency ?: "USD")
    var assetType by mutableStateOf("")
    var subtype by mutableStateOf("")
    var theme by mutableStateOf("")
    var debt by mutableStateOf(false)
    var principal by mutableStateOf("")
    var opened by mutableStateOf("")
    /** Debts: the key of the property that secures it, or empty. */
    var securedBy by mutableStateOf("")
    var maturity by mutableStateOf("")
    var coupon by mutableStateOf("")
    var frequency by mutableStateOf("")
    var identifier by mutableStateOf("")
    var rate by mutableStateOf("")
    var propertyDate by mutableStateOf("")
    var propertyPaid by mutableStateOf("")
    var income by mutableStateOf("")
    var payYield by mutableStateOf("")
    var payDividend by mutableStateOf("")
    var payMonths by mutableStateOf(setOf<UInt>())
    /** The holding pays no income: kept as a yield of zero, which stops the Income view asking about it. */
    var paysNothing by mutableStateOf(false)
    var taxKind by mutableStateOf("")
    var notInvestable by mutableStateOf(false)
    var countsAs by mutableStateOf("")
    var commitment by mutableStateOf("")
    /** A property under construction: the agreed price, who owns it, and what is paid on top. Its lots are the schedule. */
    var contract by mutableStateOf("")
    val lots = mutableStateListOf<LotDraft>()
    val planOwners = mutableStateListOf(LotDraft())
    val fees = mutableStateListOf<LotDraft>()
    val payments = mutableStateListOf<PaymentDraft>()

    // Recording a sale.
    var selling by mutableStateOf(false)
    var saleDate by mutableStateOf("")
    var salePrice by mutableStateOf("")
    var saleTotal by mutableStateOf("")
    var saleNote by mutableStateOf("")
    var saleQuantities by mutableStateOf(mapOf<String, String>())

    var check by mutableStateOf<SymbolCheck?>(null)
    var checking by mutableStateOf(false)
    var saving by mutableStateOf(false)
    var problem by mutableStateOf<String?>(null)

    private var opening = ""

    init {
        val holding = target
        if (holding == null) lots += LotDraft() else fill(holding)
        opening = typed()
    }

    // MARK: What the form is

    val isGold get() = kind == PriceKind.Market && symbol.trim().equals(GoldSymbol, ignoreCase = true)
    private fun manual(vararg presets: Preset) = kind == PriceKind.Manual && preset in presets
    val isBond get() = manual(Preset.Bond)
    val isDeposit get() = manual(Preset.Deposit)
    val isDebt get() = manual(Preset.Debt, Preset.Mortgage)
    val isMortgage get() = manual(Preset.Mortgage)
    /** A property, or a personal item, which is entered and saved the same way. */
    val isProperty get() = manual(Preset.Property, Preset.Personal)
    val isPersonal get() = manual(Preset.Personal)
    /** A property that is a home lived in: left out of target plans, and it pays nothing. */
    val livedIn get() = preset == Preset.Property && notInvestable && paysNothing

    fun setLivedIn(home: Boolean) {
        notInvestable = home
        paysNothing = home
        if (home) {
            income = ""
            if (subtype.isEmpty()) subtype = "Primary home"
        } else if (subtype == "Primary home") {
            subtype = ""
        }
    }
    val isBank get() = manual(Preset.Bank)
    val isFund get() = manual(Preset.Fund)
    val isPrivate get() = manual(Preset.PrivateFund)
    val isOffPlan get() = manual(Preset.OffPlan)

    /** A deposit is kept as a bond with one purchase. */
    val simpleDeposit get() = isDeposit && lots.size == 1
    private fun boughtAtOnce() = lots.mapNotNull { it.original }.map { it.purchaseDate ?: "" }.toSet().size <= 1
    /** A debt taken out in one go, with one entry per owner whose quantity is that owner's share of it. */
    val simpleDebt get() = isDebt && lots.isNotEmpty() && boughtAtOnce()
    /** A property bought in one go. Purchases on different dates are shown as lots. */
    val simpleProperty get() = isProperty && lots.isNotEmpty() && boughtAtOnce()
    /** A bank account entered the usual way: one entry, a balance, no quantity. */
    val simpleBank get() = isBank && lots.size == 1 && (lots[0].quantity.isBlank() || parseNumber(lots[0].quantity) == 1.0)
    val simpleEntry get() = simpleDebt || simpleProperty || simpleBank || simpleDeposit

    /** Holdings that can pay a dividend or a yield: anything priced by a symbol or a formula, and a plain value. */
    val paysIncome get() = !debt && !isGold && (kind != PriceKind.Manual || preset == Preset.Plain || preset == Preset.PrivateFund)

    /** Lots whose quantity is a number of units, which can be sold in part. */
    val sellsByUnit get() = kind == PriceKind.Market && !isGold

    val lotStyle: LotStyle
        get() = when {
            simpleBank || simpleDeposit -> LotStyle.Bank
            simpleProperty || simpleDebt -> LotStyle.Property
            isBond -> LotStyle.Face
            isGold -> LotStyle.Gold
            isFund -> LotStyle.Fund
            isPrivate -> LotStyle.Call
            isOffPlan -> LotStyle.Instalment
            else -> LotStyle.Units
        }

    /** The currency costs are entered in: the holding's own. For a symbol, the one Google quotes it in, once known. */
    val costCurrency: String
        get() {
            if (kind != PriceKind.Market) return currency.trim().uppercase()
            existing?.let { if (it.key.equals(symbol, ignoreCase = true)) return it.currency }
            check?.let { found -> if (found.symbol.equals(symbol, ignoreCase = true)) found.currency?.let { return it } }
            return if (isGold) "USD" else ""
        }

    /** What a mortgage can be on: the properties in the portfolio. */
    val properties get() = holdings.filter { !it.debt && it.id != existing?.id && it.assetType.equals("Real estate", ignoreCase = true) }

    val key: String get() = (if (kind == PriceKind.Market) symbol else name).trim()

    // MARK: Suggestions

    private fun merged(shipped: List<String>, used: List<String>): List<String> {
        val out = shipped.toMutableList()
        for (value in used.sorted()) if (value.isNotEmpty() && out.none { it.equals(value, ignoreCase = true) }) out += value
        return out
    }

    val typeSuggestions get() = merged(catalog.assetTypes.map { it.name }, holdings.map { it.assetType })
    val subtypeSuggestions
        get() = merged(catalog.assetTypes.firstOrNull { it.name.equals(assetType, ignoreCase = true) }?.subtypes ?: emptyList(),
                       holdings.filter { it.assetType.equals(assetType, ignoreCase = true) }.map { it.subtype })
    val themeSuggestions get() = merged(emptyList(), holdings.map { it.theme })

    /** Codes that start with what is typed: the ones already in use first, then the common ones, then the rest. */
    fun currencyMatches(): List<String> {
        val typed = currency.trim().uppercase()
        val all = java.util.Currency.getAvailableCurrencies().map { it.currencyCode }.sorted()
        val ordered = (listOf(view?.viewCurrency ?: "") + holdings.map { it.currency } + CommonCurrencies + all).filter { it.isNotEmpty() }.distinct()
        val found = if (typed.isEmpty() || typed in ordered) ordered.filter { it != typed } else ordered.filter { it.startsWith(typed) }
        return found.take(8)
    }

    /** The symbol without its exchange: `NASDAQ:IBIT` and `ibit` are the same. */
    private fun bare(key: String) = key.substringAfterLast(":").trim().lowercase()

    /** The holding that already has this symbol or name, if any. */
    fun holdingNamed(text: String): HoldingView? {
        val typed = text.trim().lowercase()
        if (typed.isEmpty()) return null
        return holdings.firstOrNull { held ->
            val key = held.key.lowercase()
            // Two different exchanges are two different listings.
            key == typed || (!(key.contains(":") && typed.contains(":")) && bare(key) == bare(typed))
        }
    }

    /** Holdings already in the portfolio that match what is being typed. */
    fun matches(text: String): List<HoldingView> {
        val typed = text.trim().lowercase()
        if (existing != null || typed.isEmpty()) return emptyList()
        holdingNamed(typed)?.let { return listOf(it) }
        if (typed.length < 2) return emptyList()
        return holdings.filter { it.key.lowercase().startsWith(typed) || bare(it.key).startsWith(typed) || it.name.lowercase().contains(typed) }.take(4)
    }

    // MARK: Closing

    /** Everything typed into the form, as one string to compare. */
    private fun typed(): String {
        val fields = listOf(kind.name, preset.name, symbol, name, value, formula, currency, assetType, subtype, theme, "$debt", principal, opened,
                            maturity, coupon, frequency, identifier, rate, propertyDate, commitment, contract, propertyPaid, income, securedBy,
                            payYield, payDividend, payMonths.sorted().joinToString(","), "$paysNothing", taxKind, "$notInvestable", countsAs)
        val entries = (lots + if (isOffPlan) planOwners + fees else emptyList()).map {
            listOf(it.quantity, it.date, it.cost, it.account, it.owner, it.share, it.note, it.count, it.weight, it.unit, it.karat).joinToString("\u001F")
        }
        val paid = payments.map { listOf(it.date, it.amount, it.note).joinToString("\u001F") }
        return (fields + entries + paid).joinToString("\u001E")
    }

    /** Whether closing now would throw away something typed. */
    fun unsaved(): Boolean {
        if (existing != null) return typed() != opening
        val fields = listOf(symbol, name, value, formula, theme, principal, opened, maturity, coupon, frequency, identifier, rate, propertyDate,
                            propertyPaid, income, payYield, payDividend, countsAs, commitment, contract)
        val entries = lots.flatMap { listOf(it.quantity, it.date, it.cost, it.share, it.note, it.count, it.weight, it.karat, it.owner) }
        return (fields + entries).any { it.isNotBlank() }
    }

    // MARK: Choosing

    fun choose(next: Preset) {
        val before = preset
        preset = next
        val owed = { p: Preset -> p == Preset.Debt || p == Preset.Mortgage }
        if (owed(before) && !owed(next)) {
            debt = false
            if (assetType == "Debt") assetType = ""
        }
        if (before == Preset.Mortgage && next != Preset.Mortgage) {
            securedBy = ""
            if (subtype == "Mortgage") subtype = ""
        }
        if (before == Preset.Property && next != Preset.Property && next != Preset.OffPlan && assetType == "Real estate") assetType = ""
        if (before == Preset.Property && next != Preset.Property && subtype == "Primary home") {
            subtype = ""
            notInvestable = false
            paysNothing = false
        }
        if (before == Preset.Personal && next != Preset.Personal) {
            if (assetType == "Personal") assetType = ""
            notInvestable = false
            paysNothing = false
        }
        if (before == Preset.OffPlan && next != Preset.OffPlan) {
            if (assetType == "Real estate" && next != Preset.Property) assetType = ""
            if (subtype == "Under construction") subtype = ""
        }
        if (before == Preset.Bank && next != Preset.Bank) {
            if (assetType == "Cash") assetType = ""
            if (subtype in BankKinds) subtype = ""
        }
        if (before == Preset.Fund && next != Preset.Fund) {
            if (assetType == "Cash") assetType = ""
            if (subtype == "Money market") subtype = ""
        }
        if (before == Preset.Deposit && next != Preset.Deposit) {
            if (assetType == "Cash") assetType = ""
            if (subtype == "CDs") subtype = ""
        }
        when (next) {
            Preset.Deposit -> {
                if (assetType.isEmpty()) assetType = "Cash"
                if (subtype.isEmpty()) subtype = "CDs"
            }
            Preset.Fund -> {
                if (assetType.isEmpty()) assetType = "Cash"
                if (subtype.isEmpty()) subtype = "Money market"
            }
            Preset.Bank -> if (assetType.isEmpty()) assetType = "Cash"
            Preset.Debt, Preset.Mortgage -> {
                debt = true
                if (assetType.isEmpty()) assetType = "Debt"
                if (next == Preset.Mortgage && subtype.isEmpty()) subtype = "Mortgage"
            }
            Preset.Property -> if (assetType.isEmpty()) assetType = "Real estate"
            Preset.Personal -> {
                if (assetType.isEmpty()) assetType = "Personal"
                notInvestable = true
                paysNothing = true
            }
            Preset.PrivateFund -> {
                if (assetType.isEmpty()) assetType = "Private equity"
                if (subtype.isEmpty()) subtype = "Funds"
            }
            Preset.OffPlan -> {
                if (assetType.isEmpty()) assetType = "Real estate"
                if (subtype.isEmpty()) subtype = "Under construction"
            }
            else -> {}
        }
        if (lots.isEmpty()) lots += LotDraft()
    }

    /** A new holding of a debt type is a debt unless the user says otherwise. */
    fun typeChanged() {
        if (existing == null) catalog.assetTypes.firstOrNull { it.name.equals(assetType, ignoreCase = true) }?.let { debt = it.debt }
    }

    /** Adds an owner to a property or a debt. The first split is half and half. */
    fun addOwner(to: MutableList<LotDraft>) {
        val next = LotDraft()
        if (to.size == 1 && to[0].share.isBlank()) {
            to[0].share = "50"
            next.share = "50"
        }
        to += next
    }

    /** Turns the add form into an edit of a holding that is already there. Lots typed so far are kept as new lots. */
    fun adopt(holding: HoldingView) {
        val kept = lots.filter { it.original == null && !it.isEmpty }
        existing = holding
        check = null
        problem = null
        formula = ""
        fill(holding)
        if (kept.isEmpty()) lots += LotDraft.like(lots.lastOrNull()) else lots += kept
        opening = ""
    }

    private fun fill(holding: HoldingView) {
        val source = holding.priceSource
        kind = when (source) {
            "ticker" -> PriceKind.Market
            "formula" -> PriceKind.Formula
            else -> PriceKind.Manual
        }
        symbol = holding.key
        name = holding.key
        value = holding.price?.let(::plain) ?: ""
        val costs = holding.lots.mapNotNull { it.costBasis }
        val paidInAll = if (costs.isNotEmpty() && costs.size == holding.lots.size) plain(costs.sum()) else ""
        val bond = holding.bond
        val first = holding.lots.firstOrNull()
        preset = Preset.Plain
        if (bond != null) {
            preset = Preset.Bond
            maturity = bond.maturityDate?.let(Dates::show) ?: ""
            coupon = bond.couponPct?.let(::plain) ?: ""
            frequency = bond.couponFrequency?.let(::plain) ?: ""
            identifier = bond.identifier
            // A bond's price is per 1 of face inside the app and per 100 on screen. An estimated price is an empty field.
            value = if (source == "estimated") "" else holding.price?.let { plain((it * 100 * 1e6).roundToLong() / 1e6) } ?: ""
            // A deposit: one purchase, a yearly rate and no coupon.
            val yearly = holding.yieldPct
            if (source == "estimated" && bond.couponPct == null && holding.lots.size == 1 && yearly != null && first?.costBasis != null && first.purchaseDate != null) {
                preset = Preset.Deposit
                rate = plain(yearly)
                principal = plain(first.costBasis!!)
                opened = Dates.show(first.purchaseDate!!)
            }
        } else if (source == "manual" && !holding.debt && holding.offPlan != null) {
            preset = Preset.OffPlan
        } else if (source == "manual" && !holding.debt && holding.commitment != null) {
            preset = Preset.PrivateFund
            commitment = plain(holding.commitment!!)
        } else if (holding.debt && source == "manual") {
            preset = if (holding.securedBy != null || holding.subtype.equals("Mortgage", ignoreCase = true)) Preset.Mortgage else Preset.Debt
            rate = holding.yieldPct?.let(::plain) ?: ""
            securedBy = holdings.firstOrNull { it.id == holding.securedBy }?.key ?: ""
            propertyDate = first?.purchaseDate?.let(Dates::show) ?: ""
            propertyPaid = paidInAll
        } else if (source == "manual" && !holding.debt && holding.price == 1.0 && holding.subtype.equals("Money market", ignoreCase = true)) {
            preset = Preset.Fund
            rate = holding.yieldPct?.let(::plain) ?: ""
        } else if (source == "manual" && !holding.debt && holding.assetType.equals("Cash", ignoreCase = true) && holding.lots.size == 1 && first?.quantity == 1.0) {
            preset = Preset.Bank
            rate = holding.yieldPct?.let(::plain) ?: ""
        } else if (source == "manual" && holding.assetType.equals("Real estate", ignoreCase = true)) {
            preset = Preset.Property
            paysNothing = holding.incomeMonthly == 0.0
            income = if (paysNothing) "" else holding.incomeMonthly?.let(::plain) ?: ""
            propertyDate = first?.purchaseDate?.let(Dates::show) ?: ""
            propertyPaid = paidInAll
        } else if (source == "manual" && !holding.debt && holding.assetType.equals("Personal", ignoreCase = true)) {
            preset = Preset.Personal
            paysNothing = true
            propertyDate = first?.purchaseDate?.let(Dates::show) ?: ""
            propertyPaid = paidInAll
        }
        currency = holding.currency
        assetType = holding.assetType
        subtype = holding.subtype
        theme = holding.theme
        debt = holding.debt
        taxKind = holding.taxKind
        notInvestable = holding.notInvestable
        countsAs = holding.countsAs.joinToString("; ") { "${it.label} ${plain(it.pct)}%" }
        payments.clear()
        payments += holding.distributions.map { PaymentDraft(it) }
        if (preset == Preset.Plain || preset == Preset.PrivateFund) {
            paysNothing = holding.yieldPct == 0.0 && holding.dividend == null
            payYield = if (paysNothing) "" else holding.yieldPct?.let(::plain) ?: ""
            payDividend = holding.dividend?.let(::plain) ?: ""
            payMonths = holding.payMonths.toSet()
        }
        // With them, for a private fund, the calls entered ahead of their date.
        lots.clear()
        lots += (holding.lots + holding.scheduled).map { LotDraft(it) }
        holding.offPlan?.let { if (preset == Preset.OffPlan) fillSchedule(holding, it) }
        if (preset == Preset.Property || preset == Preset.Personal || preset == Preset.Debt || preset == Preset.Mortgage) {
            // Each entry is an owner; its quantity is the share owned.
            val alone = holding.lots.size == 1 && first?.quantity == 1.0
            if (!alone) holding.lots.forEachIndexed { index, lot ->
                lots.getOrNull(index)?.share = lot.quantity?.let { plain((it * 100 * 1e6).roundToLong() / 1e6) } ?: ""
            }
        }
    }

    // MARK: A property under construction

    val scheduleTotal get() = lots.mapNotNull { parseNumber(it.cost) }.sum()
    val scheduleTooMuch get() = parseNumber(contract)?.takeIf { it > 0 }?.let { scheduleTotal > it * 1.000001 } ?: false

    /** One line under the schedule: how much of the price it covers, and how much of that falls due by today. */
    fun scheduleSummary(): String {
        val today = Dates.today()
        val due = lots.filter { (Dates.normal(it.date) ?: "9999") <= today }.mapNotNull { parseNumber(it.cost) }.sum()
        val amount = { v: Double -> "${Format.money(v)} $costCurrency" }
        val price = parseNumber(contract)?.takeIf { it > 0 } ?: return "The schedule adds up to ${amount(scheduleTotal)}."
        val percent = { v: Double -> "${plain((v / price * 1000).roundToLong() / 10.0)}%" }
        if (scheduleTooMuch) return "The schedule adds up to ${amount(scheduleTotal)}, which is more than the price."
        var text = "The schedule adds up to ${amount(scheduleTotal)}, ${percent(scheduleTotal)} of the price"
        text += "; ${amount(due)}, ${percent(due)}, is dated today or earlier and counts as paid"
        if (price - scheduleTotal > 0.5) text += ". ${amount(price - scheduleTotal)} is not on the schedule yet"
        val onTop = fees.mapNotNull { parseNumber(it.cost) }.sum()
        if (onTop > 0) text += ". Fees and taxes add ${amount(onTop)} on top"
        return "$text."
    }

    private fun contractPrice(): Double =
        parseNumber(contract)?.takeIf { it > 0 } ?: throw FormError("Enter the contract price of the whole property, as a number.")

    /** The rows a property under construction is saved as: one for each payment and owner. */
    private fun instalments(): List<NewLot> {
        val price = contractPrice()
        val owners = planOwners.map { entry ->
            val typed = entry.share.replace("%", "").trim()
            val share = if (typed.isEmpty()) {
                if (planOwners.size != 1) throw FormError("Enter each owner's share of the property.")
                100.0
            } else {
                parseNumber(typed)?.takeIf { it > 0 && it <= 100 } ?: throw FormError("An owner's share is a percent between 0 and 100.")
            }
            Triple(entry.account, if (entry.account.isEmpty()) entry.owner.trim() else "", share)
        }
        val owned = owners.sumOf { it.third }
        if (planOwners.size != 1 && abs(owned - 100) >= 0.01) {
            throw FormError("The owners' shares add up to ${plain(owned)}%, not 100%. For a part you own with someone outside, enter your part of the price as the contract price.")
        }
        val rows = mutableListOf<NewLot>()
        // A fee left wholly empty is dropped.
        val extra = fees.filter { (it.cost + it.date + it.note).isNotBlank() }
        (lots + extra).forEachIndexed { index, payment ->
            val fee = index >= lots.size
            val what = if (fee) "Fee ${index - lots.size + 1}" else "Payment ${index + 1}"
            val amount = parseNumber(payment.cost)?.takeIf { it > 0 } ?: throw FormError("$what: enter its amount as a number.")
            val day = Dates.normal(payment.date) ?: throw FormError("$what: write its date as ${Dates.hint("2027-06-01")}.")
            val planned = payment.staysPlanned(true, day, amount)
            for ((account, owner, share) in owners) {
                val part = (amount * share / owned * 100).roundToLong() / 100.0
                // A fee pays off none of the price: it holds no share of it.
                rows += NewLot(if (fee) 0.0 else Math.round(part / price * 1e10) / 1e10, day, part, account.ifEmpty { null }, owner.ifEmpty { null },
                               null, payment.note.trim().ifEmpty { null }, planned, fee)
            }
        }
        if (scheduleTooMuch) throw FormError("The payments add up to more than the contract price.")
        return rows
    }

    /** Whether the rows in the sheet already say what the form says. */
    private fun sameInstalments(rows: List<NewLot>, held: List<LotView>): Boolean {
        val wanted = rows.map { "${it.purchaseDate ?: ""}|${plain(it.costBasis ?: 0.0)}|${it.account ?: ""}|${it.owner ?: ""}|${it.note ?: ""}|${it.planned}|${it.fee}" }.sorted()
        val found = held.map { "${it.purchaseDate ?: ""}|${plain(it.costBasis ?: 0.0)}|${it.account}|${if (it.account.isEmpty()) it.owner else ""}|${it.note}|${it.planned}|${it.fee}" }.sorted()
        return wanted == found
    }

    /** Reads the rows of a property under construction back into a schedule and its owners. */
    private fun fillSchedule(holding: HoldingView, plan: OffPlanView) {
        val everything = holding.lots + holding.scheduled
        val rows = everything.filter { !it.fee && (it.quantity ?: 0.0) > 0 }
        val whole = rows.sumOf { it.quantity ?: 0.0 }
        // Owners, in the order they first appear, each with their part of the whole.
        val owners = LinkedHashMap<Pair<String, String>, Double>()
        for (row in rows) {
            val who = row.account to (if (row.account.isEmpty()) row.owner else "")
            owners[who] = (owners[who] ?: 0.0) + (row.quantity ?: 0.0)
        }
        planOwners.clear()
        planOwners += owners.map { (who, part) ->
            LotDraft().apply {
                account = who.first
                owner = who.second
                share = if (owners.size == 1) "" else plain(Math.round(part / maxOf(whole, 1e-12) * 100 * 1e4) / 1e4)
            }
        }
        if (planOwners.isEmpty()) planOwners += LotDraft()
        lots.clear()
        lots += drafts(rows, plan.contractPrice)
        if (lots.isEmpty()) lots += LotDraft()
        fees.clear()
        fees += drafts(everything.filter { it.fee }, plan.contractPrice)
        contract = plain(plan.contractPrice)
        value = plan.fullValue?.let(::plain) ?: ""
    }

    /** Rows gathered by day and what they are for: a payment split between owners is one payment. */
    private fun drafts(rows: List<LotView>, price: Double): List<LotDraft> {
        val payments = mutableListOf<LotDraft>()
        val sums = mutableListOf<Double>()
        for (row in rows.sortedBy { it.purchaseDate ?: "" }) {
            val day = row.purchaseDate?.let(Dates::show) ?: ""
            val amount = row.costBasis ?: ((row.quantity ?: 0.0) * price)
            val index = payments.indexOfFirst { it.date == day && it.note == row.note }
            if (index >= 0) {
                sums[index] += amount
                payments[index].planned = payments[index].planned || row.planned
            } else {
                payments += LotDraft().apply {
                    date = day
                    note = row.note
                    planned = row.planned
                }
                sums += amount
            }
        }
        payments.forEachIndexed { index, payment ->
            val amount = (sums[index] * 100).roundToLong() / 100.0
            payment.cost = plain(amount)
            payment.plannedAs = "${Dates.normal(payment.date) ?: ""}|${plain(amount)}"
        }
        return payments
    }

    // MARK: What is typed, as figures

    private fun optional(text: String, what: String): Double? =
        if (text.isBlank()) null else parseNumber(text) ?: throw FormError("“$text” is not a number for $what.")

    private fun interest(): Double? = optional(rate, "the interest rate")

    /** The monthly income as typed. A property that pays nothing is kept as an income of zero. */
    private fun monthlyIncome(): Double? = if (paysNothing) 0.0 else optional(income, "the monthly income")

    private fun payNumber(text: String, what: String): Double? =
        if (text.isBlank()) null else parseNumber(text)?.takeIf { it >= 0 } ?: throw FormError("“$text” is not a number for the $what.")

    /** What the Income section says: a holding that pays nothing has a yield of zero and nothing else. */
    private fun paid(): Triple<Double?, Double?, List<UInt>> =
        if (paysNothing) Triple(0.0, null, emptyList()) else Triple(payNumber(payYield, "yield"), payNumber(payDividend, "dividend"), payMonths.sorted())

    private fun committed(): Double =
        parseNumber(commitment)?.takeIf { it > 0 } ?: throw FormError("Enter what you committed to the fund in all, as a number.")

    /** What the holding counts as in target plans, as typed. Empty for a debt or gold. */
    private fun countedParts(): List<CountsAs> {
        val typed = countsAs.trim()
        if (typed.isEmpty() || debt || isDebt || isGold) return emptyList()
        val parts = parseCounts(typed)
        // Every piece typed must have been understood.
        val pieces = typed.split(';', ',', '\n').filter { it.isNotBlank() }
        if (parts.isEmpty() || parts.size != pieces.size) throw FormError("Write what it counts as like this: US stocks 55%; Developed markets stocks 30%.")
        if (parts.sumOf { it.pct } > 100.0001) throw FormError("The parts it counts as add up to more than 100%.")
        return parts
    }

    /** What a deposit pays at maturity, with the amount put in and the day it was opened. */
    private fun depositTerms(): Triple<Double, Double, String> {
        val paid = parseNumber(principal)?.takeIf { it > 0 } ?: throw FormError("Enter the amount deposited as a number.")
        val yearly = interest() ?: throw FormError("Enter the interest rate, as a percent a year.")
        val from = Dates.parse(opened) ?: throw FormError("Write the day it was opened as ${Dates.hint("2026-05-20")}.")
        val to = Dates.parse(maturity) ?: throw FormError("Write the maturity date as ${Dates.hint("2027-05-20")}.")
        val years = ChronoUnit.DAYS.between(from, to) / 365.25
        if (years <= 0) throw FormError("The maturity date must be after the day it was opened.")
        return Triple((paid * (1 + yearly / 100).pow(years) * 100).roundToLong() / 100.0, paid, opened.trim())
    }

    private fun bondTerms(): BondTerms {
        val day = Dates.normal(maturity) ?: throw FormError("Write the maturity date as ${Dates.hint("2027-05-20")}.")
        if (isDeposit) return BondTerms(day, null, null, "")
        return BondTerms(day, optional(coupon, "the coupon"), optional(frequency, "coupons per year"), identifier.trim())
    }

    /** Each owner's share of a property or a debt as a fraction. A single owner with nothing typed has all of it. */
    private fun ownedShares(): List<Double> {
        val shares = lots.map { lot ->
            val typed = lot.share.replace("%", "").trim()
            if (typed.isEmpty()) {
                if (lots.size == 1) 1.0 else throw FormError("Enter each owner's share.")
            } else {
                (parseNumber(typed)?.takeIf { it > 0 && it <= 100 } ?: throw FormError("A share is a percent between 0 and 100.")) / 100
            }
        }
        if (shares.sum() > 1.000001) throw FormError("The shares add up to more than 100%.")
        return shares
    }

    /** Lots as they are saved, with what the holding's kind works out for them. */
    private fun savedLots(): List<Saved> {
        if (isPrivate) {
            // The fund is one thing worth its latest value; each call owns the part of it that it paid for.
            val paid = lots.map { parseNumber(it.cost) ?: 0.0 }
            val total = paid.sum()
            if (total <= 0 || paid.any { it <= 0 }) {
                throw FormError("Enter what was paid for each capital call. A fund with nothing called yet can wait until its first call.")
            }
            return lots.mapIndexed { index, lot -> Saved(lot, quantity = plain(paid[index] / total), plansAhead = true) }
        }
        // A share of a money market fund costs 1, so what was put in is the number of shares.
        if (isFund) return lots.map { Saved(it, cost = parseNumber(it.quantity)?.let(::plain) ?: "") }
        if (simpleDeposit) {
            val (face, paid, start) = depositTerms()
            return listOf(Saved(lots[0], quantity = plain(face), date = start, cost = plain(paid)))
        }
        if (simpleBank) return listOf(Saved(lots[0], quantity = "1"))
        if (isGold) return lots.map { Saved(it, gold = true) }
        if (!simpleProperty && !simpleDebt) return lots.map { Saved(it) }
        val shares = ownedShares()
        val total = shares.sum()
        val paid = if (propertyPaid.isBlank()) null else parseNumber(propertyPaid) ?: throw FormError("“$propertyPaid” is not a number for what you paid.")
        return lots.mapIndexed { index, lot ->
            Saved(lot, quantity = plain(shares[index]), date = propertyDate.trim(),
                  cost = paid?.let { plain((it * shares[index] / total * 100).roundToLong() / 100.0) } ?: "")
        }
    }

    /** The price input for the form as it stands, or none when it is unchanged. */
    private fun priceInput(): PriceInput? {
        val was = existing
        when (kind) {
            PriceKind.Market -> return if (was?.priceSource == "ticker") null else PriceInput.Ticker
            PriceKind.Formula -> {
                val text = formula.trim()
                if (text.isEmpty()) {
                    if (was?.priceSource == "formula") return null
                    throw FormError("Enter the formula, starting with =.")
                }
                return PriceInput.Formula(text)
            }
            PriceKind.Manual -> {
                // Turning a holding into a bond or back changes what the price cell means, so it is always written then.
                val wasBond = was?.bond != null
                val estimated = if (wasBond && was?.priceSource == "estimated") null else PriceInput.Estimated
                if (preset == Preset.Deposit) return estimated
                if (preset == Preset.Bond) {
                    if (value.isBlank()) return estimated
                    val number = parseNumber(value) ?: run { valueRefused = true; throw FormError("Enter the price per 100 as a number, or leave it empty.") }
                    val price = was?.price
                    if (wasBond && was?.priceSource == "manual" && price != null && abs(price * 100 - number) < 1e-6) return null
                    return PriceInput.Manual(number)
                }
                if (preset == Preset.OffPlan) {
                    // What the whole property is worth: its price, unless a better figure is typed.
                    val number = if (value.isBlank()) contractPrice()
                                 else parseNumber(value) ?: run { valueRefused = true; throw FormError("Enter what the property is worth now as a number, or leave it empty.") }
                    return if (was?.offPlan?.fullValue == number) null else PriceInput.Manual(number)
                }
                // A money market fund share is always worth 1.
                val number = if (preset == Preset.Fund) 1.0 else parseNumber(value) ?: run { valueRefused = true; throw FormError("Enter a number in the box outlined in red.") }
                if (!wasBond && was?.priceSource == "manual" && was.price == number) return null
                return PriceInput.Manual(number)
            }
        }
    }

    // MARK: Saving

    /** Runs a check on one entry and, when there are several, says which one a problem is in. */
    private fun <T> numbered(index: Int, count: Int, body: () -> T): T =
        try {
            body()
        } catch (error: FormError) {
            if (count > 1) throw FormError("${if (isGold) "Item" else if (simpleEntry) "Owner" else "Lot"} ${index + 1}: ${error.message}") else throw error
        }

    suspend fun lookUp() {
        val asked = symbol
        checking = true
        problem = null
        try {
            val result = model.checkSymbol(asked)
            // The answer is dropped if the field changed while Google was asked.
            if (asked.equals(symbol, ignoreCase = true)) {
                if (result.status == SymbolStatus.PRICED || result.status == SymbolStatus.KNOWN_BUT_UNPRICED) {
                    symbol = result.symbol
                    // What Google calls it says it is a fund of bonds: it starts as one.
                    val known = result.name
                    if (existing == null && assetType.isEmpty() && known != null && uniffi.coffeecan.isBondFund(known)) {
                        assetType = "Bonds"
                        if (subtype.isEmpty()) subtype = "Funds"
                    }
                }
                check = result
            }
        } catch (error: Exception) {
            problem = words(error)
        }
        checking = false
    }

    /** Makes sure Google knows the symbol before it is written to the sheet. */
    private suspend fun confirmSymbol() {
        // An existing ticker whose symbol is unchanged was checked when added.
        existing?.let { if (it.priceSource == "ticker" && it.key == symbol) return }
        val result = check ?: model.checkSymbol(symbol)
        check = result
        when (result.status) {
            SymbolStatus.PRICED, SymbolStatus.KNOWN_BUT_UNPRICED -> symbol = result.symbol
            SymbolStatus.UNSUPPORTED_EXCHANGE -> throw FormError("Google has no prices for this exchange. Use “My own value” instead.")
            SymbolStatus.NOT_FOUND -> throw FormError("Google has no price for “${result.symbol}”. Use “My own value” instead.")
        }
    }

    /** Saves the form. True when it is done and the form can close. */
    suspend fun save(): Boolean {
        problem = null
        saving = true
        try {
            if (kind == PriceKind.Market) confirmSymbol()
            val holding = existing
            if (holding != null) {
                update(holding)
            } else {
                val held = holdingNamed(key)
                if (held != null) {
                    // Caught here so it is not refused after everything was typed.
                    adopt(held)
                    problem = "${held.key} is already in your portfolio, so this is now a change to it. Your lot is below the ones it already has. Check it and press Save."
                    return false
                }
                add()
            }
            return true
        } catch (error: Exception) {
            problem = words(error)
            return false
        } finally {
            saving = false
        }
    }

    private suspend fun add() {
        val price = priceInput() ?: return
        val income = if (paysIncome) paid() else null
        val holding = NewHolding(
            key = key, name = null, assetType = assetType, subtype = subtype, theme = theme, debt = debt || isDebt,
            // A ticker takes the currency Google quotes it in.
            currency = if (kind == PriceKind.Market) null else currency,
            price = price,
            yieldPct = if (isDebt || isBank || isDeposit || isFund) interest() else income?.first,
            // Nothing is rented out while it is being built: the Income view need not ask.
            incomeMonthly = if (isProperty) monthlyIncome() else if (isOffPlan) 0.0 else null,
            dividend = income?.second, payMonths = income?.third ?: emptyList(),
            taxKind = taxKind.ifEmpty { null }, notInvestable = notInvestable && !debt && !isDebt,
            commitment = if (isPrivate) committed() else null, contractPrice = if (isOffPlan) contractPrice() else null,
            countsAs = countedParts(), bond = if (isBond || isDeposit) bondTerms() else null,
            securedBy = if (isMortgage && securedBy.isNotEmpty()) securedBy else null,
        )
        // Read before anything is saved, so a slip here stops the whole save.
        val received = if (debt || isDebt) emptyList() else recordedPayments()
        if (isOffPlan) {
            model.addHolding(holding, instalments())
        } else {
            val entries = savedLots()
            model.addHolding(holding, entries.mapIndexed { index, entry -> numbered(index, entries.size) { entry.asNew() } })
        }
        // Payments typed on the way in go to the holding just made: they need its id, which it has only now.
        if (received.isNotEmpty()) {
            model.view?.holdings?.firstOrNull { it.key.equals(key, ignoreCase = true) }?.let { model.saveDistributions(it.id, received) }
        }
    }

    private suspend fun update(holding: HoldingView) {
        var changes = HoldingChanges()
        if (key != holding.key) changes = changes.copy(key = key)
        if (assetType != holding.assetType) changes = changes.copy(assetType = assetType)
        if (subtype != holding.subtype) changes = changes.copy(subtype = subtype)
        if (theme != holding.theme) changes = changes.copy(theme = theme)
        if ((debt || isDebt) != holding.debt) changes = changes.copy(debt = debt || isDebt)
        if (taxKind != holding.taxKind) changes = changes.copy(taxKind = taxKind)
        if (notInvestable != holding.notInvestable) changes = changes.copy(notInvestable = notInvestable)
        val pledged = if (isPrivate) committed() else null
        if (pledged != holding.commitment) changes = changes.copy(commitment = pledged, clearCommitment = pledged == null)
        val agreed = if (isOffPlan) contractPrice() else null
        if (agreed != holding.offPlan?.contractPrice) changes = changes.copy(contractPrice = agreed, clearContractPrice = agreed == null)
        val parts = countedParts()
        if (parts != holding.countsAs) changes = changes.copy(countsAs = parts)
        if (kind != PriceKind.Market && currency.uppercase() != holding.currency) changes = changes.copy(currency = currency)
        changes = changes.copy(price = priceInput())
        if (isBond || isDeposit) {
            val terms = bondTerms()
            val before = holding.bond
            if (before == null || before.maturityDate != terms.maturityDate || before.couponPct != terms.couponPct
                || before.couponFrequency != terms.couponFrequency || before.identifier != terms.identifier) {
                changes = changes.copy(bond = terms)
            }
        } else if (holding.bond != null) {
            changes = changes.copy(clearBond = true)
        }
        // Only a mortgage is secured by a property.
        val securedBefore = holdings.firstOrNull { it.id == holding.securedBy }?.key ?: ""
        val securedNow = if (isMortgage) securedBy else ""
        if (!securedNow.equals(securedBefore, ignoreCase = true)) changes = changes.copy(securedBy = securedNow)
        if (isProperty) {
            val typed = monthlyIncome()
            if (typed != holding.incomeMonthly) changes = changes.copy(incomeMonthly = typed, clearIncome = typed == null)
        }
        if (isDebt || isBank || isDeposit || isFund) {
            val typed = interest()
            if (typed != holding.yieldPct) changes = changes.copy(yieldPct = typed, clearYield = typed == null)
        }
        if (paysIncome) {
            val (typed, each, months) = paid()
            if (typed != holding.yieldPct) changes = changes.copy(yieldPct = typed, clearYield = typed == null)
            if (each != holding.dividend) changes = changes.copy(dividend = each, clearDividend = each == null)
            if (months != holding.payMonths) changes = changes.copy(payMonths = months)
        }

        val held = holding.lots + holding.scheduled
        val record = !debt && !isDebt
        if (isOffPlan) {
            // The schedule is written as a whole: when it differs from the rows in the sheet, they are replaced.
            val rows = instalments()
            val same = sameInstalments(rows, held)
            val received = recordedPayments()
            model.saveHolding(holding.id, changes, emptyList(), if (same) emptyList() else rows, if (same) emptyList() else held.map { it.id })
            if (record && received != holding.distributions) model.saveDistributions(holding.id, received)
            return
        }
        val entries = savedLots()
        val edits = mutableListOf<LotEdit>()
        val added = mutableListOf<NewLot>()
        entries.forEachIndexed { index, entry ->
            numbered(index, entries.size) {
                val new = entry.asNew()
                val original = entry.lot.original
                if (original == null) added += new else entry.lot.changes(new)?.let { edits += LotEdit(original.id, it) }
            }
        }
        val kept = lots.mapNotNull { it.original?.id }.toSet()
        // Read before anything is saved, so a slip here stops the whole save.
        val received = recordedPayments()
        model.saveHolding(holding.id, changes, edits, added, held.map { it.id }.filter { it !in kept })
        if (record && received != holding.distributions) model.saveDistributions(holding.id, received)
    }

    // MARK: Payments received

    private val paymentKind: String
        get() = when {
            isPrivate -> "distribution"
            isBond || isDeposit || isBank || isFund -> "interest"
            isProperty -> "rent"
            else -> "dividend"
        }

    /** The payments as typed, oldest first. A row left wholly empty is dropped. */
    private fun recordedPayments(): List<Distribution> {
        val filled = payments.filter { (it.date + it.amount + it.note).isNotBlank() }
        return filled.mapIndexed { index, payment ->
            val label = if (filled.size > 1) "Payment ${index + 1}: " else ""
            val date = Dates.normal(payment.date) ?: throw FormError("${label}write the date it was paid as ${Dates.hint("2026-09-15")}.")
            val amount = parseNumber(payment.amount)?.takeIf { it != 0.0 } ?: throw FormError("${label}enter the amount received as a number.")
            Distribution(date, amount, payment.kind.ifEmpty { paymentKind }, payment.note.trim())
        }.sortedBy { it.date }
    }

    // MARK: Selling

    fun startSale(holding: HoldingView) {
        selling = true
        if (saleDate.isEmpty()) saleDate = Dates.show(Dates.today())
        saleQuantities = holding.lots.associate { it.id to (saleQuantities[it.id] ?: it.quantity?.let(::plain) ?: "") }
    }

    /** The lots being sold, with how much of each and what each fetched. */
    private fun sales(holding: HoldingView): List<Sale> {
        val parts = mutableListOf<Pair<String, Double>>()
        for (lot in holding.lots) {
            val whole = lot.quantity ?: 0.0
            if (!sellsByUnit) {
                parts += lot.id to whole
                continue
            }
            val typed = (saleQuantities[lot.id] ?: "").trim()
            if (typed.isEmpty()) continue
            val quantity = parseNumber(typed)?.takeIf { it >= 0 } ?: throw FormError("“$typed” is not a number for the quantity sold.")
            if (quantity > whole * 1.000000001) throw FormError("A lot holds ${Format.number(whole, 6)}; ${Format.number(quantity, 6)} is more than that.")
            if (quantity > 0) parts += lot.id to quantity
        }
        val sold = parts.sumOf { it.second }
        if (sold <= 0) throw FormError("Enter how much was sold.")
        // The total wins when both are typed.
        val total = parseNumber(saleTotal)
            ?: (if (sellsByUnit) parseNumber(salePrice)?.let { it * sold } else null)
            ?: throw FormError(if (sellsByUnit) "Enter the price per unit or the total proceeds." else "Enter what the sale fetched in total.")
        if (total < 0) throw FormError("The proceeds cannot be below zero.")
        return parts.map { Sale(it.first, it.second, total * it.second / sold) }
    }

    suspend fun sell(holding: HoldingView): Boolean {
        problem = null
        saving = true
        try {
            val date = Dates.normal(saleDate) ?: throw FormError("Write the sale date as ${Dates.hint("2026-11-20")}.")
            val parts = sales(holding)
            // Payments typed on this page and not yet saved go in first: the sale takes its share of them with it.
            val received = recordedPayments()
            if (received != holding.distributions) model.saveDistributions(holding.id, received)
            model.closeLots(holding.id, date, parts, saleNote)
            return true
        } catch (error: Exception) {
            problem = words(error)
            return false
        } finally {
            saving = false
        }
    }

    /** While the holding is being deleted: the buttons give way to a line that says so. */
    var deleting by mutableStateOf(false)
        private set

    suspend fun delete(withHistory: Boolean = false): Boolean {
        val holding = existing ?: return false
        if (deleting) return false
        saving = true
        deleting = true
        try {
            model.deleteHolding(holding.id, withHistory)
            return true
        } catch (error: Exception) {
            // Already gone: an earlier press deleted it and its answer was lost on the way. That is what was asked for.
            if (words(error).contains("no holding with id")) {
                model.refresh()
                return true
            }
            problem = words(error)
            return false
        } finally {
            saving = false
            deleting = false
        }
    }
}
