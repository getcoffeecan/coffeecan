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
import kotlin.math.roundToLong
import uniffi.coffeecan.DateStyle
import uniffi.coffeecan.FormDates
import uniffi.coffeecan.FormKind
import uniffi.coffeecan.FormLot
import uniffi.coffeecan.FormPayment
import uniffi.coffeecan.FormPreset
import uniffi.coffeecan.HoldingForm
import uniffi.coffeecan.formChoose
import uniffi.coffeecan.formFill
import uniffi.coffeecan.formLivedIn
import uniffi.coffeecan.formPayments
import uniffi.coffeecan.SaleAsk
import uniffi.coffeecan.SaleLot
import uniffi.coffeecan.formSale
import uniffi.coffeecan.formSaleAsk
import uniffi.coffeecan.formSaleTotal
import uniffi.coffeecan.formSave
import uniffi.coffeecan.CoffeeCanException
import uniffi.coffeecan.Distribution
import uniffi.coffeecan.HoldingView
import uniffi.coffeecan.LotView
import uniffi.coffeecan.Pieces
import uniffi.coffeecan.PortfolioView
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

    /** What the core needs to read and write dates as this device does. */
    val forCore: FormDates
        get() = FormDates(when (style) {
            Style.Iso -> DateStyle.ISO
            Style.Us -> DateStyle.US
            Style.DayFirst -> DateStyle.DAY_FIRST
            Style.Words -> DateStyle.WORDS
        }, monthFirstRegion, today())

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

enum class PriceKind(val title: String, val core: FormKind) {
    Market("Market price", FormKind.MARKET), Manual("My own value", FormKind.MANUAL), Formula("Formula", FormKind.FORMULA)
}

/** What an own-value holding is, which decides what the form asks for. */
enum class Preset(val title: String, val core: FormPreset) {
    Plain("Plain value", FormPreset.PLAIN), Bank("Bank account", FormPreset.BANK), Cash("Physical cash", FormPreset.CASH), Deposit("Deposit or CD", FormPreset.DEPOSIT),
    Fund("Money market fund", FormPreset.FUND), Bond("Bond or bill", FormPreset.BOND),
    Property("Real estate", FormPreset.PROPERTY), OffPlan("Property under construction", FormPreset.OFF_PLAN),
    /** Something used and not invested in: a watch, a car, jewellery, art. Entered like a property, and left out of target plans. */
    Personal("Personal item", FormPreset.PERSONAL),
    PrivateFund("Private fund", FormPreset.PRIVATE_FUND), Mortgage("Mortgage", FormPreset.MORTGAGE), Debt("Debt", FormPreset.DEBT),
}

/** One thing a holding can start as: a square of the first question, "What are you adding?". */
class Start(val title: String, val about: String, val glyph: String, val sign: Boolean = false, val kind: PriceKind = PriceKind.Manual,
            val preset: Preset? = null, val symbol: String = "", val assetType: String = "", val subtype: String = "",
            /** The asset types that suit this kind, for the suggestions; none means any. */
            val types: List<String> = emptyList())

/** The first question's kinds, in their groups. The same as Editing.swift's startGroups: keep the two in step. */
val StartGroups: List<Pair<String, List<Start>>> = listOf(
    "Followed by its market price" to listOf(
        Start("Stock, ETF or fund", "By its symbol", "chart", kind = PriceKind.Market, types = listOf("Stocks", "Bonds", "Real estate", "Gold", "Crypto", "Other")),
        Start("Bond fund or ETF", "By its symbol; counts as bonds", "paper", kind = PriceKind.Market, assetType = "Bonds", subtype = "Funds", types = listOf("Bonds")),
        Start("Crypto", "Bitcoin, Ether and others, by symbol", "₿", sign = true, kind = PriceKind.Market, assetType = "Crypto", types = listOf("Crypto")),
        Start("Physical gold", "By weight and karat, at the price of gold", "gold", kind = PriceKind.Market, symbol = GoldSymbol, types = listOf("Gold")),
        Start("Silver", "By the troy ounce", "Ag", sign = true, kind = PriceKind.Market, symbol = "COMEX:SIW00", types = listOf("Other", "Gold")),
    ),
    "Cash" to listOf(
        Start("Bank account", "A balance, and perhaps an interest rate", "bank", preset = Preset.Bank, types = listOf("Cash")),
        Start("Physical cash", "Notes and coins: a currency and an amount", "note", preset = Preset.Cash, types = listOf("Cash")),
        Start("Deposit or CD", "An amount at a rate until a date", "lock", preset = Preset.Deposit, types = listOf("Cash")),
        Start("Money market fund", "Shares worth 1 each, with a yield", "$", sign = true, preset = Preset.Fund, types = listOf("Cash")),
    ),
    "Property and things you own" to listOf(
        Start("Real estate", "A home, a rental, land", "house", preset = Preset.Property, types = listOf("Real estate")),
        Start("Under construction", "Paid in instalments before it is built", "hammer", preset = Preset.OffPlan, types = listOf("Real estate")),
        Start("Personal item", "A car, a watch, art", "tag", preset = Preset.Personal, types = listOf("Personal")),
    ),
    "Other investments" to listOf(
        Start("Bond or bill", "Pays its face value on a set date", "paper", preset = Preset.Bond, assetType = "Bonds", types = listOf("Bonds")),
        Start("Private fund", "A commitment, called over time", "case", preset = Preset.PrivateFund, types = listOf("Private equity", "Real estate", "Business ownership")),
        Start("Something else", "Anything whose value you keep up to date", "dots", preset = Preset.Plain),
        Start("Priced by a formula", "Your own formula in the spreadsheet", "ƒ", sign = true, kind = PriceKind.Formula),
    ),
    "What you owe" to listOf(
        Start("Mortgage", "A debt on a property", "house", preset = Preset.Mortgage, types = listOf("Debt")),
        Start("Debt", "A loan, a credit line, a card", "card", preset = Preset.Debt, types = listOf("Debt")),
    ),
)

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

    /** The lot as the core reads it. */
    fun form() = FormLot(original?.id ?: "", quantity, date, cost, account, owner, share, note, count, weight, unit, karat, planned, plannedAs)

    /** Takes what the core filled in. */
    fun take(lot: FormLot) = apply {
        quantity = lot.quantity; date = lot.date; cost = lot.cost; account = lot.account; owner = lot.owner; share = lot.share
        note = lot.note; count = lot.count; weight = lot.weight; unit = lot.unit; karat = lot.karat
        planned = lot.planned; plannedAs = lot.plannedAs
    }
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
    var notes by mutableStateOf("")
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

    fun setLivedIn(home: Boolean) = take(formLivedIn(form(), home), lots = false)
    val vacation get() = preset == Preset.Property && !livedIn && subtype == "Vacation home"
    fun setVacation() = take(uniffi.coffeecan.formVacation(form()), lots = false)

    /** A bank account, or notes and coins, which are entered the same way with no rate. */
    val isBank get() = manual(Preset.Bank, Preset.Cash)
    val isCash get() = manual(Preset.Cash)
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

    /** What a sale asks for is the core's to say (form.rs sale_ask): units, shares or face lot by lot, or all of it. */
    val saleAsk get() = formSaleAsk(form())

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

    /** Asset types to suggest: only those that suit the kind chosen at the first question, or, for a kind that can be anything, all. */
    val typeSuggestions: List<String> get() {
        val all = StartGroups.flatMap { it.second }
        val title = kindTitle
        val start = if (kind == PriceKind.Manual) all.firstOrNull { it.preset == preset } else all.firstOrNull { it.title == title }
        return start?.types?.takeIf { it.isNotEmpty() } ?: merged(catalog.assetTypes.map { it.name }, holdings.map { it.assetType })
    }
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
                            payYield, payDividend, payMonths.sorted().joinToString(","), "$paysNothing", taxKind, "$notInvestable", countsAs, notes)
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
                            propertyPaid, income, payYield, payDividend, countsAs, commitment, contract, notes)
        val entries = lots.flatMap { listOf(it.quantity, it.date, it.cost, it.share, it.note, it.count, it.weight, it.karat, it.owner) }
        return (fields + entries).any { it.isNotBlank() }
    }

    // MARK: Choosing

    /** What the kind sets by itself, and what the kind before had set, is the core's to say (form.rs choose). */
    /** The first question is showing: a new holding starts there, and "Change" beside the kind goes back to it. */
    var picking by mutableStateOf(target == null)
    /** The asset type and subtype the kind chosen set by itself, to take back when another kind is chosen. */
    private var startLabels = "" to ""

    /** What the form is of, in the first question's words. */
    val kindTitle: String get() {
        val all = StartGroups.flatMap { it.second }
        return when (kind) {
            PriceKind.Formula -> "Priced by a formula"
            PriceKind.Manual -> if (preset == Preset.OffPlan) "Property under construction" else all.firstOrNull { it.preset == preset }?.title ?: "Something else"
            PriceKind.Market -> all.firstOrNull { it.symbol.isNotEmpty() && it.symbol.equals(symbol.trim(), ignoreCase = true) }?.title
                ?: if (assetType == "Bonds" && subtype == "Funds") "Bond fund or ETF"
                else if (assetType.equals("Crypto", ignoreCase = true)) "Crypto" else "Stock, ETF or fund"
        }
    }

    /**
     * Sets the form up as the kind chosen. What was typed stays; the labels the kind before had set by itself are
     * taken back, for a holding being added. True when the kind comes with a symbol to look up.
     */
    fun begin(start: Start): Boolean {
        if (existing == null) {
            if (assetType == startLabels.first) assetType = ""
            if (subtype == startLabels.second) subtype = ""
            // A kind of own value takes back what it had set (the core's choose), before another way of pricing.
            if (kind == PriceKind.Manual && start.kind != PriceKind.Manual) choose(Preset.Plain)
            if (StartGroups.flatMap { it.second }.any { it.symbol.isNotEmpty() && it.symbol.equals(symbol, ignoreCase = true) }) { symbol = ""; check = null }
        }
        kind = start.kind
        start.preset?.let { choose(it) }
        var set = "" to ""
        if (start.symbol.isNotEmpty()) {
            symbol = start.symbol
            check = null
            catalog.symbols.firstOrNull { it.symbol == start.symbol }?.let { known ->
                if (assetType.isEmpty() && known.assetType.isNotEmpty()) { assetType = known.assetType; set = set.copy(first = known.assetType) }
                if (subtype.isEmpty() && known.subtype.isNotEmpty()) { subtype = known.subtype; set = set.copy(second = known.subtype) }
            }
        }
        if (start.assetType.isNotEmpty() && assetType.isEmpty()) { assetType = start.assetType; set = set.copy(first = start.assetType) }
        if (start.subtype.isNotEmpty() && subtype.isEmpty()) { subtype = start.subtype; set = set.copy(second = start.subtype) }
        startLabels = set
        picking = false
        return start.symbol.isNotEmpty()
    }

    fun choose(next: Preset) {
        take(formChoose(form(), next.core), lots = false)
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

    /** The holding read into the fields: the core's reading (form.rs fill). */
    private fun fill(holding: HoldingView) = take(formFill(holding, holdings, Dates.forCore), lots = true)

    // MARK: The form, for the core

    /** Everything typed, as the core takes it. */
    fun form() = HoldingForm(
        kind.core, preset.core, symbol, name, value, formula, currency, assetType, subtype, theme, notes, debt, principal, opened, securedBy,
        maturity, coupon, frequency, identifier, rate, propertyDate, propertyPaid, income, payYield, payDividend, payMonths.sorted(),
        paysNothing, taxKind, notInvestable, countsAs, commitment, contract,
        lots.map { it.form() }, planOwners.map { it.form() }, fees.map { it.form() },
        payments.map { FormPayment(it.date, it.amount, it.note, it.kind) })

    /** Takes a form back from the core. The lots only where the core filled them in: a draft on screen keeps its place. */
    private fun take(form: HoldingForm, lots: Boolean) {
        kind = PriceKind.entries.first { it.core == form.kind }
        preset = Preset.entries.first { it.core == form.preset }
        symbol = form.symbol; name = form.name; value = form.value; formula = form.formula; currency = form.currency
        assetType = form.assetType; subtype = form.subtype; theme = form.theme; notes = form.notes; debt = form.debt
        principal = form.principal; opened = form.opened; securedBy = form.securedBy
        maturity = form.maturity; coupon = form.coupon; frequency = form.frequency; identifier = form.identifier; rate = form.rate
        propertyDate = form.propertyDate; propertyPaid = form.propertyPaid; income = form.income
        payYield = form.payYield; payDividend = form.payDividend; payMonths = form.payMonths.toSet(); paysNothing = form.paysNothing
        taxKind = form.taxKind; notInvestable = form.notInvestable; countsAs = form.countsAs
        commitment = form.commitment; contract = form.contract
        if (!lots) return
        val held = existing?.let { it.lots + it.scheduled }?.associateBy { it.id } ?: emptyMap()
        val drafts = { rows: List<FormLot> -> rows.map { LotDraft(held[it.original]).take(it) } }
        this.lots.clear(); this.lots += drafts(form.lots)
        planOwners.clear(); planOwners += drafts(form.planOwners)
        fees.clear(); fees += drafts(form.fees)
        payments.clear(); payments += form.payments.map { PaymentDraft(Distribution(it.date, 0.0, it.kind, it.note)).apply { date = it.date; amount = it.amount } }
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

    // MARK: Saving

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
            SymbolStatus.UNSUPPORTED_EXCHANGE -> throw FormError("Google has no prices for this exchange. Press Change and pick “Something else” to keep its value yourself.")
            SymbolStatus.NOT_FOUND -> throw FormError("Google has no price for “${result.symbol}”. Press Change and pick “Something else” to keep its value yourself.")
        }
    }

    /** The accounts a payment can be recorded for: those this holding is held in first, then the others. */
    fun paymentAccounts(): List<String> {
        val all = model.view?.accounts?.map { it.name } ?: emptyList()
        val here = lots.map { it.account }.filter { it.isNotEmpty() }
        return all.filter { it in here } + all.filter { it !in here }
    }

    /**
     * Development only (PRESET="trykind=<a first question's title>"): goes through that choice, fills in made-up
     * figures and leaves the form ready to save, as COFFEECAN_TRY_KIND does on Apple. For scripts/smoke.sh, where
     * nothing types into a store build. The dev sheet only.
     */
    fun tryKind(title: String): Boolean {
        val start = StartGroups.flatMap { it.second }.firstOrNull { it.title == title } ?: return false
        begin(start)
        if (kind == PriceKind.Market && symbol.isEmpty()) symbol = "PEP"
        name = "Zq $title"
        value = "1200"; rate = "4"; principal = "10000"; coupon = "4"; commitment = "100000"; income = "90"
        opened = Dates.show("2026-06-01"); maturity = Dates.show("2028-06-01")
        propertyDate = Dates.show("2022-01-05"); propertyPaid = "1000"
        val lot = lots.firstOrNull() ?: LotDraft().also { lots.add(it) }
        lot.quantity = "5"; lot.date = Dates.show("2026-01-15"); lot.cost = "400"
        while (lots.size > 1) lots.removeAt(lots.size - 1)
        if (!debt && !isDebt) {
            payments.clear()
            payments.add(PaymentDraft().apply { date = Dates.show("2026-06-01"); amount = "5" })
        }
        return true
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

    /** What a save does is the core's to say (form.rs save): here it is only sent. */
    private suspend fun add() {
        val saved = formSave(form(), null, holdings, Dates.forCore)
        saved.problem?.let { valueRefused = saved.valueRefused; throw FormError(it) }
        val adding = saved.add ?: return
        model.addHolding(adding.holding, adding.lots)
        // Payments typed on the way in go to the holding just made: they need its id, which it has only now.
        if (adding.payments.isNotEmpty()) {
            model.view?.holdings?.firstOrNull { it.key.equals(key, ignoreCase = true) }?.let { model.saveDistributions(it.id, adding.payments) }
        }
    }

    private suspend fun update(holding: HoldingView) {
        val saved = formSave(form(), holding, holdings, Dates.forCore)
        saved.problem?.let { valueRefused = saved.valueRefused; throw FormError(it) }
        val changing = saved.update ?: return
        model.saveHolding(holding.id, changing.changes, changing.lotEdits, changing.newLots, changing.deletedLots)
        changing.payments?.let { model.saveDistributions(holding.id, it) }
    }

    /** The payments as typed, oldest first. A row left wholly empty is dropped. */
    private fun recordedPayments(): List<Distribution> {
        val read = formPayments(form(), Dates.forCore)
        read.problem?.let { throw FormError(it) }
        return read.payments
    }

    // MARK: Selling

    /** The total the form last worked out from the lots: one typed over it is left alone. */
    private var saleTotalWorked = ""

    /**
     * The lots typed say the total (form.rs sale_total): a fund's always, units at a price while the total is
     * empty or still the one worked out here.
     */
    fun workOutSaleTotal(holding: HoldingView) {
        val typed = holding.lots.map { SaleLot(it.id, saleQuantities[it.id] ?: "") }
        val ours = saleTotal.isBlank() || saleTotal == saleTotalWorked
        if (saleAsk != SaleAsk.SHARES && !ours) return
        val total = formSaleTotal(form(), typed, salePrice)
        if (total == null) {
            if (ours) { saleTotal = ""; saleTotalWorked = "" }
            return
        }
        saleTotal = total
        saleTotalWorked = total
    }

    /**
     * A money market fund's total, typed, fills its lots, the oldest first (form.rs sale_spread), there to change.
     * The total the lots worked out fills nothing.
     */
    fun typedSaleTotal(holding: HoldingView, text: String) {
        saleTotal = text
        if (saleAsk != SaleAsk.SHARES || holding.lots.size < 2 || parseNumber(text) == parseNumber(saleTotalWorked)) return
        val spread = uniffi.coffeecan.formSaleSpread(form(), holding, text) ?: return
        saleQuantities = spread.associate { it.lotId to it.sold }
    }

    fun startSale(holding: HoldingView) {
        selling = true
        if (saleDate.isEmpty()) saleDate = Dates.show(Dates.today())
        // One lot is the one sold, so its amount is there to change. With several, which were sold is asked.
        val only = holding.lots.singleOrNull()?.takeIf { saleAsk != SaleAsk.SHARES }
        saleQuantities = holding.lots.associate { it.id to (saleQuantities[it.id] ?: only?.quantity?.let(::plain) ?: "") }
    }

    /** The lots being sold, with how much of each and what each fetched: the core reads what was typed (form.rs sale). */
    private fun sales(holding: HoldingView): List<Sale> {
        val typed = holding.lots.map { SaleLot(it.id, saleQuantities[it.id] ?: "") }
        val read = formSale(form(), holding, typed, salePrice, saleTotal)
        read.problem?.let { throw FormError(it) }
        return read.sales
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
