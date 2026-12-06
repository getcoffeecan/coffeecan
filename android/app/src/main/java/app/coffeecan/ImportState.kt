// Bringing an account in line with a file from a bank or a broker: what the screens in Import.kt stand on.
//
// A port of the Mac's Import.swift; keep the two in step. No bank is known by name. The file is shown as a
// table, each column is said to be something, and every change the file would make is listed for the user to
// agree to. Nothing is written before that. The reading and comparing are the core's (import.rs).
//
// The file is read on this device and goes nowhere: only the holdings taken from it are written to the
// user's own spreadsheet.

package app.coffeecan

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import uniffi.coffeecan.ActionFound
import uniffi.coffeecan.ActionSaid
import uniffi.coffeecan.Alias
import uniffi.coffeecan.CoffeeCanException
import uniffi.coffeecan.ColumnUse
import uniffi.coffeecan.FileRow
import uniffi.coffeecan.HoldingChanges
import uniffi.coffeecan.HoldingView
import uniffi.coffeecan.ImportAction
import uniffi.coffeecan.ImportActivity
import uniffi.coffeecan.ImportChange
import uniffi.coffeecan.ImportExtract
import uniffi.coffeecan.ImportField
import uniffi.coffeecan.ImportGathered
import uniffi.coffeecan.ImportGiven
import uniffi.coffeecan.ImportHint
import uniffi.coffeecan.ImportKind
import uniffi.coffeecan.ImportMapping
import uniffi.coffeecan.ImportPreset
import uniffi.coffeecan.ImportProposal
import uniffi.coffeecan.ImportSetup
import uniffi.coffeecan.ImportStep
import uniffi.coffeecan.ImportTable
import uniffi.coffeecan.Instrument
import uniffi.coffeecan.LotChanges
import uniffi.coffeecan.LotEdit
import uniffi.coffeecan.LotGiven
import uniffi.coffeecan.LotsFit
import uniffi.coffeecan.LotsReading
import uniffi.coffeecan.NewLot
import uniffi.coffeecan.PortfolioView
import uniffi.coffeecan.PriceInput
import uniffi.coffeecan.importAccountsIn
import uniffi.coffeecan.importActions
import uniffi.coffeecan.importExtract
import uniffi.coffeecan.importGather
import uniffi.coffeecan.importHeadings
import uniffi.coffeecan.importHeldNow
import uniffi.coffeecan.importIncome
import uniffi.coffeecan.importMerge
import uniffi.coffeecan.importOnlyAccount
import uniffi.coffeecan.importPlaceLots
import uniffi.coffeecan.importPreset
import uniffi.coffeecan.importRead
import uniffi.coffeecan.importReconcile
import uniffi.coffeecan.importScrub
import uniffi.coffeecan.importScrubAbout
import uniffi.coffeecan.importSetupFor
import uniffi.coffeecan.importSteps
import uniffi.coffeecan.importSuggest
import java.io.File
import java.time.LocalDate
import java.time.format.DateTimeFormatter
import java.util.Locale

/** A file as it was chosen: its name, what is in it, and when it was last saved, where the device says. */
class Picked(val name: String, val bytes: ByteArray, val modified: Long? = null)

class ImportState(private val model: AppModel) {
    private val scope get() = model.viewModelScope

    /** The whole portfolio, whoever is picked in the menu: accounts and setups are everybody's. */
    val view: PortfolioView get() = model.view!!

    enum class Step { File, Columns, Review, Working, Done }

    var stage by mutableStateOf(Step.File)
    var account by mutableStateOf("")
    var newAccount by mutableStateOf("")
    var fileName by mutableStateOf("")
    var table by mutableStateOf<ImportTable?>(null)
    var mapping by mutableStateOf<ImportMapping?>(null)

    /** A lot details file given on the list of changes: read as it comes, and put in where its lots fit. */
    data class Attached(
        val name: String,
        val file: Picked? = null,
        /** Its first lines, to know it by when its name and title do not say what it is of. */
        val preview: List<String> = emptyList(),
        val rows: List<FileRow> = emptyList(),
        /** Why it is not used, or what it gave, in a line. */
        val note: String = "",
        val used: Boolean = false,
        /** A date of the file's that reads two ways, when none of its dates says which is the month. */
        val doubt: String? = null,
        /** The holdings whose lots here can be read two ways: the user is asked which. */
        val asks: List<String> = emptyList(),
    )
    var attached by mutableStateOf(listOf<Attached>())

    /** The positions file as read, before any lot details are put into it. */
    var base by mutableStateOf<ImportExtract?>(null)

    /** Lots being typed for a holding that came in without its days, and those already put in, by symbol. */
    data class Draft(val date: String = "", val quantity: String = "", val cost: String = "")
    data class Entered(val bought: String, val quantity: Double, val cost: Double?)
    var drafts by mutableStateOf(mapOf<String, List<Draft>>())
    var entered by mutableStateOf(mapOf<String, List<Entered>>())
    var draftNote by mutableStateOf(mapOf<String, String>())

    /** What the user said of a holding's lot details: a list with known lots in it, or only what was missing. */
    var lotsSaid by mutableStateOf(mapOf<String, LotsReading>())
    /** Which way round doubtful dates are, once the user has said: for every lot details file of this import. */
    var saidDayFirst by mutableStateOf<Boolean?>(null)

    /** True when the columns came from a setup kept earlier, not from a guess. */
    var remembered by mutableStateOf(false)
    /** The day the file is of, year-month-day: from the file when it says, else the day the file was saved. */
    var statement by mutableStateOf("")
    var column by mutableStateOf<Int?>(null)
    var moreOptions by mutableStateOf(false)
    /** For a bank's balance: the holding it is the balance of, or the name of a new one, and its kind. */
    var balanceOf by mutableStateOf("")
    var newBalanceName by mutableStateOf("")
    var bankKind by mutableStateOf("Checking")
    var proposals by mutableStateOf(listOf<ImportProposal>())
    var extract by mutableStateOf<ImportExtract?>(null)
    var ticked by mutableStateOf(setOf<Int>())
    /** The kind each new holding comes in as, where the user has said: by its symbol, or its name without one. */
    var presets by mutableStateOf(mapOf<String, ImportPreset>())
    var choosingKind by mutableStateOf<Int?>(null)
    /** The symbol typed for a row whose own Google has no price for, by the row's key, and what came of it. */
    var symbolText by mutableStateOf(mapOf<String, String>())
    var symbolNote by mutableStateOf(mapOf<String, String>())
    /** The asset type typed for a new holding, in place of the one its kind gives. */
    var assetTypes by mutableStateOf(mapOf<String, String>())
    /** Whether Google has a price for each symbol asked about, kept while the import is open. */
    var answered by mutableStateOf(mapOf<String, Boolean>())
    /** What was typed for a bond's maturity and coupon, by its symbol. */
    data class BondText(val maturity: String, val coupon: String)
    var bondText by mutableStateOf(mapOf<String, BondText>())
    /** How many symbols are still to be asked about. Nothing is taken until all are. */
    var asking by mutableStateOf(0)
    /** The changes still waiting for Google's word on their symbol: not listed until it comes. */
    var waiting by mutableStateOf(setOf<Int>())
    /** Goes up with every new list of changes, so that answers to an old one are dropped. */
    private var round = 0
    var progress by mutableStateOf("")
    var problem by mutableStateOf<String?>(null)
    /** Every file given in this import, as it was: what a copy with nothing of the user's in it is made from. */
    var givenFiles by mutableStateOf(listOf<Picked>())
    var report by mutableStateOf<List<Scrubbed>?>(null)
    var reportNote by mutableStateOf("")
    var taken by mutableStateOf(0)
    var aliasText by mutableStateOf(mapOf<String, String>())
    /** How much of a holding the user says is held, where only transactions say, and what is being typed for it. */
    var heldNow by mutableStateOf(mapOf<String, Double>())
    var heldText by mutableStateOf(mapOf<String, String>())
    /** How much a file given as transactions says is held, in a table of its own: a start for "Held now". */
    var hints by mutableStateOf(mapOf<String, ImportHint>())
    /** Files with rows of several accounts: the accounts, the files as given, and the one being imported. */
    var accountsFound by mutableStateOf(listOf<String>())
    private var allAccounts: ImportGathered? = null
    var pickedAccount by mutableStateOf<String?>(null)
    /** Whether the dividends and interest in the transactions are recorded too, and what was. */
    var withIncome by mutableStateOf(true)
    var recordedPayments by mutableStateOf(0)
    var positionsTable by mutableStateOf<ImportTable?>(null)
    var positionsName by mutableStateOf("")
    var bankInTransactions by mutableStateOf(false)
    var activity by mutableStateOf(listOf<ImportActivity>())
    var activityNames by mutableStateOf(listOf<String>())
    private var instruments = listOf<Instrument>()
    /** The tables of transactions that are not the one on the columns screen. */
    var otherActivity by mutableStateOf(listOf<ImportActivity>())
    /** Which table the columns screen shows: none for the first, else one of the tables read beside it. */
    var shownActivity by mutableStateOf<Int?>(null)

    /** Opened on one holding's lot details, from its editor: its rows are that holding's lots and nothing else's. */
    var forLots by mutableStateOf(false)

    /**
     * Opened from a holding's editor with its lot details file already chosen: straight to the columns, the holding
     * named, its account picked where its lots are all in one. As Import.swift's startFromEditor.
     */
    fun startFromEditor(request: AppModel.LotsRequest) {
        if (table != null) return
        request.account?.let {
            account = it
            forLots = true
        }
        give(listOf(request.file), asTransactions = false)
        val now = mapping ?: return
        if (table == null) return
        // Its rows are this holding's, whatever the file's title says, unless the file names its holdings itself.
        if (now.columns.none { it.field == ImportField.SYMBOL || it.field == ImportField.NAME }) mapping = now.copy(subject = request.holding)
        if (accountName.isNotEmpty()) stage = Step.Columns
    }

    val stepName: String
        get() = when (stage) {
            Step.File -> if (forLots) "lot details" else "1 of 3, the file"
            Step.Columns -> "2 of 3, the columns"
            Step.Review -> "3 of 3, the changes"
            else -> ""
        }

    val accountName: String get() = account.ifEmpty { newAccount.trim() }

    // MARK: 1. The account and the files

    /** Files given in one of the two boxes. Each is looked through for both kinds of thing, whichever box it was given in. */
    fun give(files: List<Picked>, asTransactions: Boolean) {
        problem = null
        val given = mutableListOf<ImportGiven>()
        val saved = mutableMapOf<String, Long?>()
        for (file in files) {
            if (file.bytes.size >= 20_000_000) {
                problem = "${file.name} is larger than an account's file would be."
                return
            }
            given += ImportGiven(file.name, file.bytes, asTransactions)
            givenFiles = givenFiles.filter { it.name != file.name } + file
            saved[file.name] = file.modified
        }
        // The sorting of the files into positions, transactions and hints is the core's (import.rs `gather`).
        // Where an account was picked out of a file of several, more files are added to the files as given.
        val before = allAccounts ?: gathered()
        val now = importGather(before, given, view.importSetups, accountName, view.holdings.map { it.key })
        val held = now.positions
        if (positionsTable == null && held != null) {
            statement = held.statementDate ?: saved[now.positionsName]?.let { iso(it) } ?: Dates.today()
        }
        // Rows of more than one account: asked which, never read together.
        accountsFound = importAccountsIn(now)
        allAccounts = if (accountsFound.size > 1) now else null
        val picked = pickedAccount
        if (picked != null && picked in accountsFound) adopt(importOnlyAccount(now, picked)) else {
            pickedAccount = null
            adopt(now)
        }
        problem = now.problem
        settleFiles()
    }

    private fun iso(millis: Long): String =
        java.time.Instant.ofEpochMilli(millis).atZone(java.time.ZoneId.systemDefault()).toLocalDate().toString()

    private fun gathered() = ImportGathered(positionsTable, positionsName, bankInTransactions, activity, activityNames,
        instruments, hints.values.toList(), null)

    private fun adopt(now: ImportGathered) {
        positionsTable = now.positions
        positionsName = now.positionsName
        bankInTransactions = now.bankInTransactions
        activity = now.activity
        activityNames = now.activityNames
        instruments = now.instruments
        hints = now.hints.associateBy { it.key }
    }

    /** Which of a file's accounts is being imported: only its rows are read from here on. */
    fun pick(name: String) {
        val all = allAccounts ?: return
        pickedAccount = name
        adopt(importOnlyAccount(all, name))
        settleFiles()
    }

    /** What the columns screen shows: the positions where there are any, else the first table of transactions. */
    private fun settleFiles() {
        column = null
        shownActivity = null
        val positions = positionsTable
        val first = activity.firstOrNull()
        if (positions != null) {
            fileName = positionsName
            table = positions
            otherActivity = activity
            settle()
        } else if (first != null) {
            fileName = activityNames.firstOrNull() ?: ""
            table = first.table
            otherActivity = activity.drop(1)
            if (statement.isEmpty()) statement = first.table.statementDate ?: Dates.today()
            settle()
        }
    }

    /** A symbol a file's name begins with: one of the account's holdings, or a word all in capitals. */
    private fun symbolIn(name: String): String? {
        val stem = name.substringBeforeLast('.')
        val word = stem.split(Regex("[^\\p{L}\\p{N}.]+")).firstOrNull { it.isNotEmpty() } ?: return null
        val held = view.holdings.any { it.key.equals(word, true) || it.key.uppercase().endsWith(":" + word.uppercase()) }
        val capitals = word.length <= 6 && word == word.uppercase() && word.any { it.isLetter() }
        return if (held || capitals) word.uppercase() else null
    }

    /** What the files come to, with the columns of the table on screen as they are said. */
    fun reading(table: ImportTable, mapping: ImportMapping): ImportExtract {
        // Transactions alone are fitted to what the app holds in the account; with positions, to those.
        if (mapping.kind == ImportKind.ACTIVITY) {
            return importMerge(view, accountName, null, listOf(ImportActivity(table, mapping)) + otherActivity, instruments)
        }
        val held = importExtract(table, mapping)
        // Positions alone go the same way, so that lots the app already has are not counted as missing their days.
        if (mapping.kind != ImportKind.HOLDINGS || forLots || held.problems.isNotEmpty()) return held
        return importMerge(view, accountName, held, otherActivity, instruments)
    }

    /** The columns for this file and account: as kept before, or else as the headings suggest. */
    private fun settle() {
        val table = table ?: return
        // A setup kept for these headings, unless it is of the other kind of file.
        val kept = importSetupFor(view.importSetups, accountName, table)
        if (kept != null && (kept.kind == ImportKind.ACTIVITY) == (positionsTable == null && activity.isNotEmpty())) {
            mapping = kept
            remembered = true
        } else {
            mapping = importSuggest(table)
            remembered = false
        }
    }

    // MARK: 2. Which column is what

    /** The table on the columns screen and how it is read: the first, or the table of transactions picked. */
    val shown: Pair<ImportTable, ImportMapping>?
        get() {
            val at = shownActivity
            if (at != null && at in otherActivity.indices) return otherActivity[at].table to otherActivity[at].mapping
            val table = table ?: return null
            val mapping = mapping ?: return null
            return table to mapping
        }

    fun heading(column: Int): String {
        val (table, mapping) = shown ?: return ""
        val header = mapping.header?.toInt() ?: return ""
        val row = table.rows.getOrNull(header) ?: return ""
        return row.getOrNull(column) ?: ""
    }

    fun use(column: Int): ImportField? = shown?.second?.columns?.firstOrNull { it.column.toInt() == column }?.field

    fun assign(field: ImportField?, column: Int) {
        // A field is one column's, and a column is one field's.
        fun set(mapping: ImportMapping): ImportMapping {
            val kept = mapping.columns.filter { it.column.toInt() != column && it.field != field }
            return mapping.copy(columns = if (field != null) kept + ColumnUse(column.toUInt(), field) else kept)
        }
        val at = shownActivity
        if (at != null && at in otherActivity.indices) {
            otherActivity = otherActivity.mapIndexed { index, other -> if (index == at) other.copy(mapping = set(other.mapping)) else other }
        } else mapping?.let { mapping = set(it) }
        remembered = false
    }

    fun setKind(kind: ImportKind) {
        val table = table ?: return
        if (mapping?.kind == kind) return
        // The other kind's fields mean nothing here: start from what the headings say for this one.
        var fresh = importSuggest(table)
        if (fresh.kind != kind) fresh = fresh.copy(kind = kind, columns = emptyList())
        mapping = fresh.copy(header = mapping?.header)
        remembered = false
    }

    fun setHeader(row: UInt?) {
        val table = table ?: return
        mapping = mapping?.copy(header = row, headings = importHeadings(table, row))
    }

    fun dated(mapping: ImportMapping) = mapping.columns.any { it.field == ImportField.DATE || it.field == ImportField.PURCHASE_DATE }

    /** The words the transactions use for what a row did: the ones the app does not know, and the ones the user has said. */
    fun wordsFound(): List<ActionFound> {
        val tables = mutableListOf<Pair<ImportTable, ImportMapping>>()
        val table = table
        val mapping = mapping
        if (table != null && mapping != null && mapping.kind == ImportKind.ACTIVITY) tables += table to mapping
        tables += otherActivity.map { it.table to it.mapping }
        val out = mutableListOf<ActionFound>()
        for ((one, how) in tables) {
            for (found in importActions(one, how)) {
                if (!(found.means == null || found.said)) continue
                val at = out.indexOfFirst { it.word == found.word }
                if (at >= 0) out[at] = out[at].copy(rows = out[at].rows + found.rows) else out += found
            }
        }
        return out
    }

    /** What a word means, for every table of the import. */
    fun say(word: String, means: ImportAction) {
        fun set(mapping: ImportMapping) = mapping.copy(actions = mapping.actions.filter { it.word != word } + ActionSaid(word, means))
        mapping?.let { if (it.kind == ImportKind.ACTIVITY) mapping = set(it) }
        otherActivity = otherActivity.map { it.copy(mapping = set(it.mapping)) }
        remembered = false
    }

    /** A symbol for everything the files call by this name, in every table of the import. */
    fun giveSymbol(name: String) {
        val symbol = (aliasText[name] ?: "").trim().uppercase()
        if (symbol.isEmpty()) return
        fun set(mapping: ImportMapping) = mapping.copy(aliases = mapping.aliases.filter { !it.from.equals(name, true) } + Alias(name, symbol))
        mapping = mapping?.let(::set)
        otherActivity = otherActivity.map { it.copy(mapping = set(it.mapping)) }
        aliasText = aliasText - name
        remembered = false
    }

    fun dropSymbol(name: String) {
        fun set(mapping: ImportMapping) = mapping.copy(aliases = mapping.aliases.filter { it.from != name })
        mapping = mapping?.let(::set)
        otherActivity = otherActivity.map { it.copy(mapping = set(it.mapping)) }
        remembered = false
    }

    /** A date of the files on the columns screen that reads two ways with nothing said yet of which. */
    val dateDoubt: String?
        get() {
            val table = table ?: return null
            val mapping = mapping ?: return null
            if (mapping.dayFirst == null) doubtfulDate(table, mapping)?.let { return it }
            for (other in otherActivity) if (other.mapping.dayFirst == null) doubtfulDate(other.table, other.mapping)?.let { return it }
            return null
        }

    /** The answer, for every table of the import whose dates were in doubt. */
    fun settleDates(dayFirst: Boolean) {
        mapping?.let { if (it.dayFirst == null) mapping = it.copy(dayFirst = dayFirst) }
        otherActivity = otherActivity.map { if (it.mapping.dayFirst == null) it.copy(mapping = it.mapping.copy(dayFirst = dayFirst)) else it }
        saidDayFirst = dayFirst
        remembered = false
    }

    // MARK: 3. What would change

    fun review(read: ImportExtract) {
        problem = null
        var found = read
        val mapping = mapping
        if (mapping?.kind == ImportKind.BALANCE) {
            // The balance is one amount held in the account: an existing holding's, or a new one's. Nothing said
            // yet: the account's one such holding, else a new one named as the account.
            if (balanceOf.isEmpty() && newBalanceName.isBlank()) {
                val own = balanceHoldings()
                if (own.size == 1) balanceOf = own[0].key else {
                    newBalanceName = accountName
                    bankKind = if ("$accountName $fileName".contains("sav", true)) "Savings" else "Checking"
                }
            }
            val name = balanceOf.ifEmpty { newBalanceName.trim() }
            found = found.copy(positions = listOf(FileRow(0u, "", name, name, null, null, null, null, found.balance,
                mapping.currency, "Cash, $bankKind", "")))
            // A bank's list is of the day of its last row.
            found.balanceDate?.let { statement = it }
        }
        // Transactions alone: where the file said in a table of its own how much is held, that is the start for
        // "Held now", and its price the holding's.
        if (positionsTable == null && mapping?.kind == ImportKind.ACTIVITY) {
            val held = heldNow.toMutableMap()
            found = found.copy(positions = found.positions.map { row ->
                val key = key(row)
                val hint = hints[key.uppercase()] ?: return@map row
                if (held[key] == null) held[key] = hint.quantity
                hint.price?.let { row.copy(price = it) } ?: row
            })
            heldNow = held
        }
        base = found
        stage = Step.Review
        settleChanges()
    }

    /** Reads the table on screen again and lists the changes: after the balance's holding or kind was said. */
    fun reviewAgain() {
        val table = table ?: return
        val mapping = mapping ?: return
        review(reading(table, mapping))
    }

    /** The list of changes: from the file as read, with any lot details put in where they fit (core place_lots). */
    fun settleChanges() {
        var merged = base ?: return
        // How much is held, where the user said; then lots typed for a holding, then those of files.
        for ((key, quantity) in heldNow.toSortedMap()) merged = importHeldNow(merged, key, quantity)
        val notes = draftNote.toMutableMap()
        for ((symbol, lots) in entered.toSortedMap()) {
            // Typed for what has no date: only what was missing.
            val placed = importPlaceLots(merged, symbol, lots.map { LotGiven(it.bought, it.quantity, it.cost) }, LotsReading.ONLY_MISSING)
            if (placed.fit == LotsFit.PLACED) {
                merged = placed.extract
                notes.remove(symbol)
            } else notes[symbol] = placed.note
        }
        draftNote = notes
        attached = attached.map { file ->
            if (file.rows.isEmpty()) return@map file.copy(used = false, asks = emptyList())
            // A lot details file may be of one holding, or name several in a column: holding by holding.
            val said = mutableListOf<String>()
            val asks = mutableListOf<String>()
            var used = false
            for (symbol in file.rows.map { it.symbol }.toSortedSet()) {
                val lots = file.rows.filter { it.symbol == symbol }.mapNotNull { row ->
                    val bought = row.bought ?: return@mapNotNull null
                    val quantity = row.quantity ?: return@mapNotNull null
                    LotGiven(bought, quantity, row.cost)
                }
                val placed = importPlaceLots(merged, symbol, lots, lotsSaid[symbol])
                said += placed.note
                if (placed.fit == LotsFit.PLACED) {
                    merged = placed.extract
                    used = true
                }
                if (placed.fit == LotsFit.ASK) asks += symbol
            }
            file.copy(used = used, asks = asks, note = said.joinToString(". "))
        }
        extract = merged
        proposals = importReconcile(view, accountName, merged, statement)
        // Ticked to start with: what adds. What takes away, or what the app has later news of, waits to be asked.
        ticked = proposals.indices.filter { !proposals[it].confirm && proposals[it].change != ImportChange.SAME }.toSet()
        choosingKind = null
        askAboutSymbols()
    }

    /** Reads lot details files as they come, with no screen of columns: what the headings say, or a setup kept before. */
    fun attach(files: List<Picked>) {
        var now = attached
        for (file in files.sortedBy { it.name }) now = now.filter { it.name != file.name } + readLots(file, null)
        attached = now
        settleChanges()
    }

    /** One lot details file read. `symbol` says which holding it is of, when the user has; else its title or name does. */
    private fun readLots(file: Picked, symbol: String?): Attached {
        if (file.bytes.size >= 20_000_000) return Attached(file.name, file, note = "could not be opened")
        val table = importRead(file.bytes)
        val preview = table.rows.filter { it.isNotEmpty() }.take(4).map { it.joinToString("   ") }
        var mapping = importSetupFor(view.importSetups, accountName, table) ?: importSuggest(table)
        val named = mapping.columns.any { it.field == ImportField.SYMBOL || it.field == ImportField.NAME }
        if (!named) {
            // Said by the user; else a symbol of the positions found in the file's title lines or its name; else
            // what the title or the name begins with.
            mapping = mapping.copy(subject = symbol ?: positionNamedIn(table, file.name) ?: mapping.subject ?: symbolIn(file.name))
        }
        // Dates that read two ways, and none in the file that says which is the month: the user is asked, once
        // for all the files, and until then the file waits.
        val doubt = doubtfulDate(table, mapping)
        if (doubt != null) {
            val said = saidDayFirst ?: return Attached(file.name, file, preview, note = "its dates can be read two ways", doubt = doubt)
            mapping = mapping.copy(dayFirst = said)
        }
        val found = importExtract(table, mapping)
        found.problems.firstOrNull()?.let { trouble ->
            return Attached(file.name, file, preview, note = if (!named && mapping.subject == null) "does not say which holding it is of" else trouble)
        }
        if (found.positions.any { it.bought == null }) {
            return Attached(file.name, file, preview, note = "has no dates of purchase, so it is not lot details")
        }
        return Attached(file.name, file, preview, found.positions, doubt = doubt)
    }

    /** The user says which way round the doubtful dates are: every lot details file is read again that way. */
    fun sayDayFirst(dayFirst: Boolean) {
        saidDayFirst = dayFirst
        attached = attached.map { file -> if (file.doubt != null && file.file != null) readLots(file.file, null) else file }
        settleChanges()
    }

    /** The one position whose symbol stands, as a word of its own, in the lines above the file's headings or in its name. */
    private fun positionNamedIn(table: ImportTable, name: String): String? {
        val above = table.rows.take(table.header?.toInt() ?: 0).map { it.joinToString(" ") }
        val text = (above + name.substringBeforeLast('.')).joinToString(" ").uppercase()
        val words = text.split(Regex("[^\\p{L}\\p{N}.]+")).toSet()
        val found = (base?.positions ?: emptyList()).map { it.symbol }.filter { symbol ->
            // A symbol kept with its exchange (NASDAQ:AAPL) is looked for without it.
            val bare = symbol.substringAfterLast(':')
            bare.length >= 2 && bare in words
        }.toSet()
        return found.singleOrNull()
    }

    /** The user says which holding a file is the lots of. */
    fun assignLots(index: Int, symbol: String) {
        val file = attached.getOrNull(index)?.file ?: return
        attached = attached.mapIndexed { at, was -> if (at == index) readLots(file, symbol) else was }
        settleChanges()
    }

    data class Undated(val symbol: String, val name: String, val quantity: Double)

    /** The holdings some of which came in without a day of purchase, and how much of each. */
    fun undated(): List<Undated> {
        val found = LinkedHashMap<String, Undated>()
        for (row in extract?.positions ?: emptyList()) {
            if (row.bought != null || isCash(row)) continue
            // By its symbol, or by its name where it has none (a college savings plan's portfolio).
            val key = row.symbol.ifEmpty { row.name }
            val quantity = row.quantity ?: continue
            if (key.isEmpty()) continue
            found[key] = Undated(key, if (row.symbol.isEmpty()) "" else row.name, (found[key]?.quantity ?: 0.0) + quantity)
        }
        return found.values.toList()
    }

    /** Cash has no lots to ask for: a bank account, a deposit, a money market fund, or anything whose asset type is cash. */
    fun isCash(row: FileRow): Boolean {
        val kind = presets[key(row)] ?: importPreset(row)
        return kind in listOf(ImportPreset.BANK, ImportPreset.MONEY_MARKET, ImportPreset.DEPOSIT) || row.assetType.lowercase().contains("cash")
    }

    fun draft(symbol: String, at: Int, change: (Draft) -> Draft) {
        val rows = drafts[symbol] ?: return
        if (at !in rows.indices) return
        drafts = drafts + (symbol to rows.mapIndexed { index, row -> if (index == at) change(row) else row })
    }

    /** Takes the lots typed for a holding, added to any typed for it before. */
    fun useDrafts(symbol: String) {
        fun figure(text: String) = text.replace(",", "").replace("$", "").trim().toDoubleOrNull()
        val lots = mutableListOf<Entered>()
        for (row in drafts[symbol] ?: emptyList()) {
            val day = row.date.trim()
            if (day.isEmpty() && row.quantity.isBlank()) continue
            val bought = Dates.normal(day)
            if (bought == null) {
                draftNote = draftNote + (symbol to "${if (day.isEmpty()) "A lot has no date" else "$day is not a date"}. Write it like ${Dates.show("2021-03-15")}.")
                return
            }
            val quantity = figure(row.quantity)
            if (quantity == null || quantity <= 0) {
                draftNote = draftNote + (symbol to "Each lot needs its quantity.")
                return
            }
            lots += Entered(bought, quantity, figure(row.cost)?.takeIf { it > 0 })
        }
        if (lots.isEmpty()) return
        val open = undated().firstOrNull { it.symbol == symbol }?.quantity ?: 0.0
        val total = lots.sumOf { it.quantity }
        if (total > open + 1e-6 * maxOf(open, 1.0)) {
            draftNote = draftNote + (symbol to "These add up to ${plain(total)}; only ${plain(open)} is without a date.")
            return
        }
        entered = entered + (symbol to ((entered[symbol] ?: emptyList()) + lots))
        drafts = drafts - symbol
        draftNote = draftNote - symbol
        settleChanges()
    }

    fun rowOf(proposal: ImportProposal): FileRow? = proposal.position?.let { extract?.positions?.getOrNull(it.toInt()) }

    /** Asks Google about each new symbol, one after another. One it has no price for starts on the file's price. */
    private fun askAboutSymbols() {
        round += 1
        val now = round
        waiting = emptySet()
        val extract = extract ?: return
        val wanted = proposals.indices.mapNotNull { index ->
            if (proposals[index].change != ImportChange.ADD) return@mapNotNull null
            val row = rowOf(proposals[index]) ?: return@mapNotNull null
            // Only what reads as followed by its symbol: a bond or a money market fund is not Google's to price.
            if (followed(importPreset(row))) index to row.symbol else null
        }
        // Where the file says which exchange a new holding is listed on, the symbol Google most likely has for it
        // is asked about first; one Google prices takes the place of the file's, as if typed under the row.
        val likely = wanted.firstNotNullOfOrNull { (index, symbol) ->
            val google = rowOf(proposals[index])?.google
            if (google != null && google != symbol && answered[google] == null && answered[symbol] != true) symbol to google else null
        }
        if (likely != null) {
            val (symbol, google) = likely
            asking = 1
            waiting = wanted.filter { answered[it.second] == null }.map { it.first }.toSet()
            scope.launch {
                val found = runCatching { model.checkSymbol(google) }.getOrNull()
                if (now != round) return@launch
                asking = 0
                answered = answered + (google to (found?.price != null))
                val read = base
                if (found != null && found.price != null && read != null) {
                    val known = found.symbol.ifEmpty { google }
                    answered = answered + (known to true)
                    val changed = read.copy(positions = read.positions.map { if (it.symbol == symbol) it.copy(symbol = known, label = known) else it })
                    base = changed
                    presets = presets + (known to followedKind(changed.positions.firstOrNull { it.symbol == known }))
                }
                turn()
                if (now != round) return@launch
                settleChanges()
            }
            return
        }
        // What was answered before stands.
        val toAsk = wanted.filter { answered[it.second] == null }
        asking = toAsk.size
        waiting = toAsk.map { it.first }.toSet()
        if (toAsk.isEmpty()) return
        scope.launch {
            for ((index, symbol) in toAsk) {
                // One at a time and unhurried: each asking is several requests of Google's sixty a minute.
                if (symbol != toAsk.first().second) turn()
                if (now != round) return@launch
                var found = runCatching { model.checkSymbol(symbol) }.getOrNull()
                if (found == null) {
                    // Most likely asked too often in a minute: once more after the minute is over.
                    delay(65_000)
                    if (now != round) return@launch
                    found = runCatching { model.checkSymbol(symbol) }.getOrNull()
                }
                if (now != round) return@launch
                // No answer (no connection, say) leaves it to be followed: the user can still change it.
                if (found != null) answered = answered + (symbol to (found.price != null))
                asking -= 1
                waiting = waiting - index
            }
        }
    }

    /** The holdings in the account that are kept at a value typed by hand: what a balance could be the balance of. */
    fun balanceHoldings(): List<HoldingView> =
        view.holdings.filter { holding -> holding.priceSource == "manual" && holding.lots.any { it.account.equals(accountName, true) } }

    /** Asks Google about one symbol, when the user chooses to follow a row that was not asked about. */
    fun ask(symbol: String) {
        asking += 1
        scope.launch {
            runCatching { model.checkSymbol(symbol) }.getOrNull()?.let { answered = answered + (symbol to (it.price != null)) }
            asking -= 1
        }
    }

    /** Looks the typed symbol up. Found, the row takes it and is followed by it; not found, the row stays a plain value. */
    fun lookUp(row: FileRow) {
        val key = key(row)
        val typed = (symbolText[key] ?: "").trim().uppercase()
        if (typed.isEmpty() || asking != 0) return
        symbolNote = symbolNote - key
        asking += 1
        scope.launch {
            val found = runCatching { model.checkSymbol(typed) }.getOrNull()
            asking -= 1
            if (found == null) {
                symbolNote = symbolNote + (key to "Google could not be asked just now. Try again in a moment.")
                return@launch
            }
            if (found.price == null) {
                answered = answered + (typed to false)
                symbolNote = symbolNote + (key to "Google Finance has no price for $typed either.")
                return@launch
            }
            // As Google spells it, for every row of this holding: by its symbol, or by its name where the file gave none.
            val symbol = found.symbol.ifEmpty { typed }
            answered = answered + (symbol to true)
            val read = base ?: return@launch
            val changed = read.copy(positions = read.positions.map { if (key(it) == key) it.copy(symbol = symbol, label = symbol) else it })
            base = changed
            presets = presets + (symbol to followedKind(changed.positions.firstOrNull { it.symbol == symbol }))
            assetTypes[key]?.let { assetTypes = assetTypes + (symbol to it) }
            symbolText = symbolText - key
            settleChanges()
        }
    }

    /** How much of a holding is held, as typed. */
    fun sayHeld(key: String) {
        val quantity = heldText[key]?.replace(",", "")?.trim()?.toDoubleOrNull() ?: return
        if (quantity <= 0) return
        heldNow = heldNow + (key to quantity)
        heldText = heldText - key
        settleChanges()
    }

    /** The kind a proposal's new holding comes in as: what the user said, else what the row reads as. */
    fun kindOf(proposal: ImportProposal): ImportPreset? {
        val row = rowOf(proposal) ?: return null
        val unknown = answered[row.symbol] == false
        // Followed by a symbol Google has no price for is not possible, nor by no symbol at all: a plain value.
        presets[key(row)]?.let { said -> return if (followed(said) && (unknown || row.symbol.isEmpty())) ImportPreset.PLAIN else said }
        val read = importPreset(row)
        return if (followed(read) && unknown) ImportPreset.PLAIN else read
    }

    private fun typedAssetType(proposal: ImportProposal): String? =
        rowOf(proposal)?.let { assetTypes[key(it)]?.trim() }?.takeIf { it.isNotEmpty() }

    /** Asset types to pick from: the common ones, and whatever the portfolio already uses. */
    fun assetTypeChoices(): List<String> {
        val out = mutableListOf("Stocks", "Funds", "Bonds", "Crypto", "Gold", "Cash", "Real estate", "Private equity")
        for (type in view.holdings.map { it.assetType }) if (type.isNotEmpty() && out.none { it.equals(type, true) }) out += type
        return out
    }

    /** Takes what was typed for a bond into the file as read, and works the changes out again. */
    fun sayTerms(key: String) {
        val typed = bondText[key] ?: return
        val read = base ?: return
        val maturity = typed.maturity.trim()
        val day = if (maturity.isEmpty()) null else Dates.normal(maturity)
        if (maturity.isNotEmpty() && day == null) {
            problem = "$maturity is not a date. Write it like ${Dates.show("2030-05-15")}."
            return
        }
        problem = null
        val coupon = typed.coupon.replace("%", "").trim().toDoubleOrNull()
        base = read.copy(positions = read.positions.map { if (key(it) == key) it.copy(maturity = day, coupon = coupon) else it })
        bondText = bondText - key
        settleChanges()
    }

    /** A proposal's lots as lines: "10 bought 2020-01-02 for 1,000". None when its rows have no days. */
    fun lotsOf(proposal: ImportProposal): List<String> {
        val first = rowOf(proposal) ?: return emptyList()
        return (extract?.positions ?: emptyList())
            .filter { it.symbol == first.symbol && it.name == first.name && it.bought != null }
            .sortedBy { it.bought ?: "" }
            .map { row -> "${plain(row.quantity ?: 0.0)} bought ${Dates.show(row.bought ?: "")}${row.cost?.let { " for " + Format.open(it) } ?: ""}" }
    }

    // MARK: 4. Taking the changes

    fun take() {
        val extract = extract ?: return
        val chosen = ticked.sorted()
        val name = accountName
        stage = Step.Working
        problem = null
        scope.launch {
            try {
                // One reading of the history at the end, not one after every change.
                model.together {
                    // A new account has to be there before a lot can be put in it.
                    if (view.accounts.none { it.name.equals(name, true) }) {
                        patiently("Adding the account $name") {
                            if (model.view?.accounts?.any { it.name.equals(name, true) } != true) model.addAccount(name, "", "")
                        }
                    }
                    chosen.forEachIndexed { done, index ->
                        val proposal = proposals[index]
                        patiently("${done + 1} of ${chosen.size}: ${proposal.title}") { again ->
                            // After a pause the change may have been written with its answer lost: look before doing it twice.
                            if (again) model.reread()
                            // Against the portfolio as it is now: each change is written before the next is worked out.
                            val now = model.view ?: return@patiently
                            carryOut(importSteps(now, name, extract, proposal, kindOf(proposal), typedAssetType(proposal), statement))
                        }
                        taken += 1
                        // Unhurried on purpose: Google allows a user about sixty requests a minute and each change is
                        // three or four.
                        if (done + 1 < chosen.size) turn()
                    }
                    // The income, against the portfolio as the changes left it.
                    if (withIncome && extract.payments.isNotEmpty()) {
                        model.reread()
                        model.view?.let { now ->
                            val found = importIncome(now, name, extract)
                            found.holdings.forEachIndexed { done, income ->
                                turn()
                                patiently("Income, ${done + 1} of ${found.holdings.size}: ${income.title}") {
                                    // The whole list of the holding's payments is written: doing it twice changes nothing.
                                    model.saveDistributions(income.holdingId, income.payments)
                                    income.dividend?.let { dividend ->
                                        model.saveHolding(income.holdingId, HoldingChanges(dividend = dividend, payMonths = income.payMonths),
                                            emptyList(), emptyList(), emptyList())
                                    }
                                    // Cash that pays every month: a yearly rate from its latest month.
                                    income.yieldPct?.let { rate ->
                                        model.saveHolding(income.holdingId, HoldingChanges(yieldPct = rate), emptyList(), emptyList(), emptyList())
                                    }
                                }
                                recordedPayments += income.added.toInt()
                            }
                        }
                    }
                    patiently("Keeping this setup for next time") { keepSetup() }
                }
                stage = Step.Done
            } catch (error: Exception) {
                problem = "It stopped after $taken change${if (taken == 1) "" else "s"}: ${words(error)} Nothing is lost: import the same file again and only what is left will be offered."
                stage = Step.Done
            }
        }
    }

    /** When each of the latest changes went to Google. */
    private val paced = mutableListOf<Long>()

    /**
     * Waits until the next change may go, and counts it. Google counts by the minute, so a short import need not
     * wait: the first twelve go a second apart, and only a longer one waits for the minute to move on.
     */
    private suspend fun turn() {
        val now = System.currentTimeMillis()
        paced.removeAll { now - it >= 60_000 }
        var wait = paced.lastOrNull()?.let { (LeastGap - (now - it)).coerceAtLeast(0) } ?: 0L
        if (paced.size >= PerMinute) wait = maxOf(wait, 60_500 - (now - paced[paced.size - PerMinute]))
        if (wait > 0) delay(wait)
        paced.add(System.currentTimeMillis())
    }

    /**
     * Does a piece of the work, and when Google says it has been asked too often in a minute, waits a full minute
     * and does it again, up to five times. `again` is true on every go after the first.
     */
    private suspend fun patiently(what: String, work: suspend (again: Boolean) -> Unit) {
        var goes = 0
        while (true) {
            progress = what
            try {
                return work(goes > 0)
            } catch (limit: CoffeeCanException.RateLimited) {
                if (goes >= 5) throw limit
                goes += 1
                for (left in 65 downTo 5 step 5) {
                    progress = "$what. Google allows only so many requests a minute: going on in $left seconds"
                    delay(5_000)
                }
            }
        }
    }

    /** One proposal's steps: a new holding by itself, anything else as one save of the holding it is about. */
    private suspend fun carryOut(steps: List<ImportStep>) {
        var holding: String? = null
        var changes = HoldingChanges()
        val edits = mutableListOf<LotEdit>()
        val added = mutableListOf<NewLot>()
        val deleted = mutableListOf<String>()
        var valued: String? = null
        for (step in steps) {
            when (step) {
                // Not twice: it may be there from a go whose answer was lost.
                is ImportStep.AddHolding -> if (model.view?.holdings?.any { it.key.equals(step.holding.key, true) } != true) {
                    model.addHolding(step.holding, step.lots)
                }
                is ImportStep.AddLot -> {
                    holding = step.holdingId
                    added += step.lot
                }
                is ImportStep.ShortenLot -> edits += LotEdit(step.lotId, LotChanges(quantity = step.quantity, costBasis = step.cost))
                is ImportStep.DeleteLot -> deleted += step.lotId
                is ImportStep.SetPrice -> {
                    holding = step.holdingId
                    valued = step.holdingId
                    changes = changes.copy(price = PriceInput.Manual(step.price))
                }
                // A plain value becomes a bond: its terms, its kind, and its price for a hundred of face.
                is ImportStep.MakeBond -> {
                    holding = step.holdingId
                    valued = step.holdingId
                    changes = changes.copy(bond = step.terms, assetType = "Bonds")
                    step.price?.let { changes = changes.copy(price = PriceInput.Manual(it)) }
                }
            }
        }
        // A lot's holding, where no step named it.
        if (holding == null) (edits.firstOrNull()?.lotId ?: deleted.firstOrNull())?.let { lot ->
            holding = model.view?.holdings?.firstOrNull { held -> held.lots.any { it.id == lot } }?.id
        }
        val id = holding
        if (id != null && !(edits.isEmpty() && added.isEmpty() && deleted.isEmpty() && valued == null)) {
            model.saveHolding(id, changes, edits, added, deleted)
        }
        // A value typed from a statement is a value looked at today.
        valued?.let { model.reviewedNow(listOf(it)) }
    }

    private suspend fun keepSetup() {
        val mapping = mapping ?: return
        val table = table ?: return
        model.saveImportSetup(ImportSetup(accountName, mapping.copy(headings = importHeadings(table, mapping.header))))
        // The tables of transactions read beside it, where the user said something of them that the headings
        // alone would not give back: what a word means, a symbol, which way round the dates are.
        for (other in otherActivity) {
            if (other.mapping.actions.isEmpty() && other.mapping.aliases.isEmpty() && other.mapping.dayFirst == null) continue
            turn()
            model.saveImportSetup(ImportSetup(accountName, other.mapping.copy(headings = importHeadings(other.table, other.mapping.header))))
        }
    }

    fun finish() {
        stage = Step.Working
        scope.launch {
            runCatching { keepSetup() }.onFailure { problem = words(it) }
            stage = Step.Done
        }
    }

    /** True while some holding of the file has no lot to its name: a row with a quantity and no day or no cost. */
    fun lotsMissing(): Boolean =
        (extract ?: base)?.positions?.any { it.quantity != null && (it.bought == null || it.cost == null) && !isCash(it) } ?: false

    /** Back to the start for more files of the same account. */
    fun again() {
        forLots = false
        positionsTable = null
        positionsName = ""
        shownActivity = null
        bankInTransactions = false
        activity = emptyList()
        activityNames = emptyList()
        instruments = emptyList()
        otherActivity = emptyList()
        statement = ""
        bondText = emptyMap()
        saidDayFirst = null
        attached = emptyList()
        lotsSaid = emptyMap()
        drafts = emptyMap()
        entered = emptyMap()
        draftNote = emptyMap()
        base = null
        table = null
        mapping = null
        fileName = ""
        proposals = emptyList()
        extract = null
        ticked = emptySet()
        presets = emptyMap()
        symbolText = emptyMap()
        symbolNote = emptyMap()
        assetTypes = emptyMap()
        taken = 0
        aliasText = emptyMap()
        hints = emptyMap()
        accountsFound = emptyList()
        allAccounts = null
        pickedAccount = null
        heldNow = emptyMap()
        heldText = emptyMap()
        withIncome = true
        recordedPayments = 0
        problem = null
        givenFiles = emptyList()
        report = null
        reportNote = ""
        round += 1
        asking = 0
        waiting = emptySet()
        stage = Step.File
    }

    // MARK: A file the import does not read

    /** A file's copy with every name, symbol, account and figure replaced (core scrub.rs). */
    class Scrubbed(val name: String, val lines: List<String>, val about: String, val file: File?)

    /**
     * Makes the copies and shows them. They are written to a folder of the app's own, emptied each time, so that
     * there is something to attach; nothing leaves the device unless the user sends it.
     */
    fun makeReport(cache: File) {
        val folder = File(cache, "export/import-report").apply { deleteRecursively(); mkdirs() }
        // The same seed for every file, so that a symbol in one is the same symbol in another.
        val seed = kotlin.random.Random.nextLong().toULong()
        // Columns the user has said hold what each row did: their words stand, as the reader goes by them.
        val words = mutableListOf<String>()
        for ((one, how) in listOfNotNull(table?.let { t -> mapping?.let { t to it } }) + activity.map { it.table to it.mapping }) {
            val header = how.header?.toInt() ?: continue
            val row = one.rows.getOrNull(header) ?: continue
            for (used in how.columns) if (used.field == ImportField.ACTION || used.field == ImportField.ASSET_TYPE) {
                row.getOrNull(used.column.toInt())?.let { words += it }
            }
        }
        report = givenFiles.map { file ->
            var lines = importScrub(file.bytes, seed, words).split(Regex("\r\n|\r|\n"))
            if (lines.lastOrNull() == "") lines = lines.dropLast(1)
            var about = importScrubAbout(file.bytes)
            if (lines.size > ReportLines) {
                lines = lines.take(ReportLines)
                about += ", the first $ReportLines here"
            }
            val copy = File(folder, "${file.name.substringBeforeLast('.')}-scrubbed.csv")
            val written = runCatching { copy.writeText(lines.joinToString("\n")) }.isSuccess
            Scrubbed(file.name, lines, about, copy.takeIf { written })
        }
        reportNote = ""
    }

    /** What goes in the message beside the copies: how the app read the file, and nothing the file held. */
    fun reportWords(): String {
        val lines = mutableListOf("The import did not read this as it should.", "", "What went wrong, in a line or two:", "", "")
        lines += "Coffee Can ${BuildConfig.VERSION_NAME} (${BuildConfig.VERSION_CODE}), Android ${android.os.Build.VERSION.RELEASE}"
        for (file in report ?: emptyList()) lines += "${file.name}: ${file.about}"
        val table = table
        val mapping = mapping
        if (table != null && mapping != null) {
            val header = mapping.header?.toInt()?.let { table.rows.getOrNull(it) } ?: emptyList()
            val columns = mapping.columns.map { used -> "${fieldName(used.field)} = ${header.getOrNull(used.column.toInt()) ?: "column ${used.column + 1u}"}" }
            lines += "Read as ${mapping.kind.name.lowercase()}: " + if (columns.isEmpty()) "no columns found" else columns.joinToString("; ")
        }
        problem?.let { lines += "The app said: $it" }
        return lines.joinToString("\n")
    }

    companion object {
        /** Milliseconds between one change and the next, and between one symbol asked about and the next. */
        /** How many changes, or symbols asked about, go to Google in any one minute, and the least time between two. */
        const val PerMinute = 12
        const val LeastGap = 1_000L
        /** The most lines of a file that go into its copy: the layout is what is wanted, not ten years of rows. */
        const val ReportLines = 3000

        /** What a row of the file is known by in `presets`. */
        fun key(row: FileRow): String = row.symbol.ifEmpty { row.name }

        fun plain(number: Double): String = Format.open(number, 6)

        /** The kinds whose price is Google's, by the symbol: a share, or a fund of bonds. */
        fun followed(preset: ImportPreset?) = preset == ImportPreset.MARKET || preset == ImportPreset.BOND_FUND

        /** What a row is followed as once its symbol is known to Google: a fund of bonds stays one. */
        fun followedKind(row: FileRow?): ImportPreset =
            if (row?.let { importPreset(it) } == ImportPreset.BOND_FUND) ImportPreset.BOND_FUND else ImportPreset.MARKET

        /** The kinds a row can come in as. An amount with no quantity is money held or money owed. */
        fun kinds(row: FileRow): List<ImportPreset> =
            if (row.quantity == null) listOf(ImportPreset.BANK, ImportPreset.DEBT, ImportPreset.MORTGAGE, ImportPreset.REAL_ESTATE, ImportPreset.PERSONAL, ImportPreset.PRIVATE_FUND)
            else listOf(ImportPreset.MARKET, ImportPreset.BOND_FUND, ImportPreset.PLAIN, ImportPreset.BOND, ImportPreset.MONEY_MARKET, ImportPreset.DEPOSIT,
                ImportPreset.BANK, ImportPreset.REAL_ESTATE, ImportPreset.PRIVATE_FUND, ImportPreset.PERSONAL, ImportPreset.DEBT, ImportPreset.MORTGAGE)

        fun presetName(preset: ImportPreset): String = when (preset) {
            ImportPreset.MARKET -> "Market price, by its symbol"
            ImportPreset.BOND_FUND -> "Bond fund or ETF, by its symbol"
            ImportPreset.PLAIN -> "Plain value"
            ImportPreset.BOND -> "Bond or bill"
            ImportPreset.MONEY_MARKET -> "Money market fund"
            ImportPreset.BANK -> "Bank account"
            ImportPreset.DEPOSIT -> "Deposit or CD"
            ImportPreset.REAL_ESTATE -> "Real estate"
            ImportPreset.PRIVATE_FUND -> "Private fund"
            ImportPreset.PERSONAL -> "Personal item"
            ImportPreset.DEBT -> "Debt"
            ImportPreset.MORTGAGE -> "Mortgage"
        }

        fun fieldName(field: ImportField): String = when (field) {
            ImportField.SYMBOL -> "Symbol"
            ImportField.NAME -> "Name"
            ImportField.QUANTITY -> "Quantity"
            ImportField.COST -> "Cost, in all"
            ImportField.UNIT_COST -> "Cost of one"
            ImportField.PURCHASE_DATE -> "Date bought"
            ImportField.PRICE -> "Price of one"
            ImportField.VALUE -> "Value, in all"
            ImportField.CURRENCY -> "Currency"
            ImportField.ASSET_TYPE -> "Kind of asset"
            ImportField.NOTE -> "Note"
            ImportField.DATE -> "Date"
            ImportField.BALANCE -> "Balance"
            ImportField.ACTION -> "Bought or sold"
            ImportField.AMOUNT -> "Money, in all"
            ImportField.FEES -> "Charged"
        }

        val meanings = listOf(ImportAction.BUY to "A purchase", ImportAction.SELL to "A sale", ImportAction.MOVED_IN to "Shares moved in",
            ImportAction.MOVED_OUT to "Shares moved out", ImportAction.INCOME to "Income", ImportAction.IGNORE to "Nothing to keep")

        /** What the file came to, in a line under the table. */
        fun summary(found: ImportExtract, kind: ImportKind): String {
            if (kind == ImportKind.ACTIVITY) {
                val lots = found.positions.size
                val held = found.positions.map { it.symbol }.toSet().size
                return "$lots lot${if (lots == 1) "" else "s"} still held, of $held holding${if (held == 1) "" else "s"}, after every purchase and sale."
            }
            if (kind == ImportKind.BALANCE) {
                return "The latest balance is ${Format.money(found.balance)}${found.balanceDate?.let { ", on " + Dates.show(it) } ?: ""}."
            }
            val rows = found.positions.size
            val read = "$rows row${if (rows == 1) "" else "s"} read"
            return if (found.skipped.isEmpty()) "$read." else "$read, ${found.skipped.size} left out."
        }

        fun rowCount(table: ImportTable?, mapping: ImportMapping): String {
            val rows = maxOf(0, (table?.rows?.size ?: 0) - (mapping.header?.let { it.toInt() + 1 } ?: 0))
            return "$rows row${if (rows == 1) "" else "s"}"
        }

        fun words(proposal: ImportProposal): String {
            fun figure(value: Double?) = value?.let { Format.open(it, 6) } ?: "–"
            fun money(value: Double?) = value?.let { Format.open(it, 2) } ?: "–"
            return when (proposal.change) {
                ImportChange.ADD -> "New in the app" + (proposal.to?.let { ": ${figure(it)}" } ?: "")
                ImportChange.ADD_HERE -> "In the app, and not yet in this account: ${figure(proposal.to)}"
                ImportChange.MORE -> "${figure(proposal.from)} in the app, ${figure(proposal.to)} in the file: a lot for the difference"
                ImportChange.LESS -> "${figure(proposal.from)} in the app, ${figure(proposal.to)} in the file"
                ImportChange.GONE -> "${figure(proposal.from)} in the app, none in the file"
                ImportChange.SET_VALUE -> "Worth ${money(proposal.from)} in the app, ${money(proposal.to)} in the file: its price is brought up to date"
                ImportChange.BOND -> "${figure(proposal.to)} in both: recorded as a bond"
                ImportChange.LOTS -> "${figure(proposal.from)} in the app, ${figure(proposal.to)} in the file, lot by lot"
                ImportChange.SAME -> "The same in both"
            }
        }

        private fun parts(date: String): List<Int?> =
            date.split('/', '-', '.').take(3).map { part -> part.takeWhile { it.isDigit() }.toIntOrNull() }

        /**
         * A date from the file's column of dates that could be either way round, when no date there settles it.
         * None when one does, or when the dates are not written as figures with a mark between.
         */
        fun doubtfulDate(table: ImportTable, mapping: ImportMapping): String? {
            val column = mapping.columns.firstOrNull { it.field == ImportField.PURCHASE_DATE || it.field == ImportField.DATE }?.column?.toInt() ?: return null
            val first = mapping.header?.let { it.toInt() + 1 } ?: 0
            var sample: String? = null
            for (row in table.rows.drop(first)) {
                val cell = row.getOrNull(column) ?: continue
                val found = parts(cell)
                if (found.size != 3) continue
                val a = found[0] ?: continue
                val b = found[1] ?: continue
                if (a > 31 || b > 31 || a.toString().length > 2) continue
                if (a > 12 || b > 12) return null
                if (a != b && sample == null) sample = cell
            }
            return sample
        }

        private val Spelled = DateTimeFormatter.ofPattern("d MMMM yyyy", Locale.getDefault())

        /** A doubtful date written out the one way or the other: "9 May 2025". */
        fun spelled(date: String, dayFirst: Boolean): String {
            val found = parts(date).filterNotNull()
            if (found.size != 3) return date
            val year = if (found[2] < 100) 2000 + found[2] else found[2]
            return runCatching { LocalDate.of(year, if (dayFirst) found[1] else found[0], if (dayFirst) found[0] else found[1]).format(Spelled) }.getOrDefault(date)
        }
    }
}
