// The state of the app: who is signed in, which spreadsheet is open, and what
// was last read from it. The core does the work; this keeps it off the main
// thread and says what the screen should show.

package app.coffeecan

import android.app.Application
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import java.io.File
import java.util.TimeZone
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.coffeecan.AccessTokens
import uniffi.coffeecan.CoffeeCan
import uniffi.coffeecan.History
import uniffi.coffeecan.PortfolioView
import uniffi.coffeecan.SpreadsheetRef

/** Where the app is on the way to showing a portfolio. */
sealed class Stage {
    data object Starting : Stage()
    data object SignedOut : Stage()
    data object SigningIn : Stage()
    data object Finding : Stage()
    data object NeedsSpreadsheet : Stage()
    data class Choosing(val sheets: List<SpreadsheetRef>) : Stage()
    data object Ready : Stage()
}

class AppModel(application: Application) : AndroidViewModel(application) {
    var stage by mutableStateOf<Stage>(Stage.Starting)
        private set
    var view by mutableStateOf<PortfolioView?>(null)
        private set
    /** Net worth over time; arrives a little after the view. */
    var history by mutableStateOf<History?>(null)
        private set
    /** The history could not be read this time: the page goes without its chart. */
    var historyMissing by mutableStateOf(false)
        private set
    /** The page showing, one of Pages. */
    var page by mutableStateOf("Overview")
        private set
    /** Whether the menu is up. */
    var menu by mutableStateOf(false)

    fun show(page: String) {
        this.page = page
        holding = null
        editor = null
        menu = false
    }

    /** The holding whose page is open over the current view, by id. */
    var holding by mutableStateOf<String?>(null)
    var spreadsheet by mutableStateOf<SpreadsheetRef?>(null)
        private set
    var problem by mutableStateOf<String?>(null)
        private set
    var working by mutableStateOf(false)
        private set
    /** Google's consent screen, waiting to be opened by the activity. */
    var consent by mutableStateOf<PendingIntent?>(null)
        private set
    /** A development run: the CLI's sign-in and sheet, copied in by scripts/run-android.sh. */
    var development = false
        private set

    private val context: Context get() = getApplication()
    private val settings get() = context.getSharedPreferences("coffeecan", Context.MODE_PRIVATE)
    private val google by lazy { GoogleSession(context) }
    private var core: CoffeeCan? = null
    private var lastToken: String? = null

    /** Called once when the app opens. */
    fun start() {
        if (stage != Stage.Starting) return
        skippedPayments = settings.getStringSet("skipped_payments", emptySet())?.toSet() ?: emptySet()
        val dev = DevTokens(File(context.filesDir, "dev"))
        val sheet = dev.currentSpreadsheetId()
        if (dev.present && sheet != null) {
            development = true
            adopt(dev)
            open(SpreadsheetRef(sheet, "Coffee Can (dev)", "https://docs.google.com/spreadsheets/d/$sheet/edit"), remember = false)
            return
        }
        // Signed in before: go straight on. Otherwise wait to be asked.
        viewModelScope.launch {
            when (val grant = withContext(Dispatchers.IO) { google.ask() }) {
                is Grant.Granted -> signedIn(grant.token)
                else -> stage = Stage.SignedOut
            }
        }
    }

    // MARK: Sign-in

    fun signIn() {
        stage = Stage.SigningIn
        problem = null
        viewModelScope.launch { settle(withContext(Dispatchers.IO) { google.ask() }) }
    }

    /** The consent screen has been opened: it is not opened twice. */
    fun consentShown() {
        consent = null
    }

    /** Google's consent screen closed, with this answer (none if it was backed out of). */
    fun consentAnswered(data: Intent?) {
        if (data == null) {
            stage = Stage.SignedOut
            problem = "Sign-in was not completed."
            return
        }
        settle(google.answered(data))
    }

    private fun settle(grant: Grant) {
        when (grant) {
            is Grant.Granted -> signedIn(grant.token)
            is Grant.NeedsConsent -> consent = grant.screen
            is Grant.Refused -> {
                stage = Stage.SignedOut
                problem = grant.reason
            }
        }
    }

    private fun signedIn(token: String) {
        lastToken = token
        adopt(google)
        val saved = settings.getString("sheet_id", null)
        if (saved != null) {
            open(SpreadsheetRef(saved, settings.getString("sheet_name", "") ?: "", settings.getString("sheet_url", "") ?: ""))
        } else {
            findSpreadsheet()
        }
    }

    private fun adopt(tokens: AccessTokens) {
        val cache = File(context.cacheDir, if (development) "core-dev" else "core")
        cache.mkdirs()
        core = CoffeeCan(cache.path, tokens)
    }

    fun signOut() {
        val token = lastToken
        viewModelScope.launch(Dispatchers.IO) { google.signOut(token) }
        // What was last read from the spreadsheets goes with the sign-in.
        File(context.cacheDir, "core").deleteRecursively()
        settings.edit().clear().apply()
        core = null
        view = null
        history = null
        holding = null
        spreadsheet = null
        problem = null
        stage = Stage.SignedOut
    }

    // MARK: Spreadsheets

    /** Looks in the user's Drive for spreadsheets this app made: opens the only one, or asks. */
    fun findSpreadsheet() {
        val core = core ?: return
        stage = Stage.Finding
        run({ core.findSpreadsheets() }) { found ->
            when (found.size) {
                0 -> stage = Stage.NeedsSpreadsheet
                1 -> open(found[0])
                else -> stage = Stage.Choosing(found)
            }
        }
    }

    fun createSpreadsheet(title: String, currency: String) {
        val core = core ?: return
        val name = title.trim().ifEmpty { "Coffee Can" }
        run({ core.createSpreadsheet(name, currency, TimeZone.getDefault().id) }) { open(it) }
    }

    fun open(sheet: SpreadsheetRef, remember: Boolean = true) {
        val core = core ?: return
        spreadsheet = sheet
        if (remember) {
            settings.edit().putString("sheet_id", sheet.id).putString("sheet_name", sheet.name)
                .putString("sheet_url", sheet.url).apply()
        }
        stage = Stage.Ready
        // What was read last time shows at once; the fresh read replaces it.
        view = runCatching { core.cachedView(sheet.id) }.getOrNull()
        openAsked()
        refresh()
    }

    fun refresh(force: Boolean = false) {
        val core = core ?: return
        val sheet = spreadsheet ?: return
        run({ core.sync(sheet.id, force).view }) {
            view = it
            openAsked()
            updateHistory()
        }
    }

    /** Logs today and reads the history. Quiet: the page is already up, and a failure leaves it without a chart. */
    private fun updateHistory() {
        val core = core ?: return
        val sheet = spreadsheet ?: return
        viewModelScope.launch {
            historyMissing = false
            runCatching { withContext(Dispatchers.IO) { core.updateHistory(sheet.id) } }.onSuccess {
                if (spreadsheet?.id != sheet.id) return@onSuccess
                history = it.history
                view = it.view
            }.onFailure { historyMissing = history == null }
        }
    }

    /**
     * The month payments are asked about from, `YYYY-MM`: the month this device first showed them, so that
     * a new install does not ask about the past. A development run looks one month back.
     */
    val promptsSince: String
        get() {
            val now = java.time.YearMonth.now()
            if (development) return now.minusMonths(1).toString()
            return settings.getString("prompts_since", null) ?: now.toString().also { settings.edit().putString("prompts_since", it).apply() }
        }

    // MARK: Changes

    /** Development only: a holding to open the editor on once the portfolio is read, by name or symbol; "new" for the add form. */
    var editing: String? = null

    private fun openAsked() {
        val asked = editing ?: return
        val holdings = view?.holdings ?: return
        editor = if (asked == "new") "new" else holdings.firstOrNull { it.name.equals(asked, true) || it.key.equals(asked, true) }?.id
        editing = null
    }

    /** The holding editor: "new", a holding's id, or none when it is closed. */
    var editor by mutableStateOf<String?>(null)

    private suspend fun <T> call(work: (CoffeeCan, String) -> T): T {
        val core = core ?: throw IllegalStateException("Not signed in.")
        val sheet = spreadsheet ?: throw IllegalStateException("No spreadsheet is open.")
        return withContext(Dispatchers.IO) { work(core, sheet.id) }
    }

    /** Shows the portfolio as a change left it. The history is read again where the change can move the past. */
    private fun took(result: uniffi.coffeecan.SyncResult, history: Boolean = true) {
        view = result.view
        if (history) updateHistory()
    }

    suspend fun checkSymbol(symbol: String) = call { core, sheet -> core.checkSymbol(sheet, symbol) }

    suspend fun addHolding(holding: uniffi.coffeecan.NewHolding, lots: List<uniffi.coffeecan.NewLot>) =
        took(call { core, sheet -> core.addHolding(sheet, holding, lots) }.result)

    suspend fun saveHolding(id: String, changes: uniffi.coffeecan.HoldingChanges, edits: List<uniffi.coffeecan.LotEdit>,
                            added: List<uniffi.coffeecan.NewLot>, deleted: List<String>) =
        took(call { core, sheet -> core.saveHolding(sheet, id, changes, edits, added, deleted) })

    suspend fun saveDistributions(id: String, payments: List<uniffi.coffeecan.Distribution>) =
        took(call { core, sheet -> core.saveDistributions(sheet, id, payments) }, history = false)

    suspend fun closeLots(id: String, date: String, sales: List<uniffi.coffeecan.Sale>, note: String) =
        took(call { core, sheet -> core.closeLots(sheet, id, date, sales, note) })

    suspend fun deleteHolding(id: String) {
        took(call { core, sheet -> core.deleteHolding(sheet, id) })
        if (holding == id) holding = null
    }

    suspend fun addAccount(name: String, owner: String, taxTreatment: String) =
        took(call { core, sheet -> core.addAccount(sheet, uniffi.coffeecan.NewAccount(name, owner, taxTreatment)) }.result, history = false)

    suspend fun updateAccount(id: String, changes: uniffi.coffeecan.AccountChanges) =
        took(call { core, sheet -> core.updateAccount(sheet, id, changes) })

    suspend fun deleteAccount(id: String) = took(call { core, sheet -> core.deleteAccount(sheet, id) })

    /** Payments the user said were not paid or are already in, as ExpectedPayment keys. Kept on this device. */
    var skippedPayments by mutableStateOf(setOf<String>())
        private set

    /** What Review is working on, by the line's key: its buttons wait. */
    var busy by mutableStateOf(setOf<String>())
        private set

    /** Makes a change in the spreadsheet and shows the portfolio as it then stands. */
    private fun change(key: String, work: (CoffeeCan, String) -> PortfolioView) {
        val core = core ?: return
        val sheet = spreadsheet ?: return
        busy = busy + key
        problem = null
        viewModelScope.launch {
            try {
                view = withContext(Dispatchers.IO) { work(core, sheet.id) }
            } catch (error: Exception) {
                problem = (error.message ?: error.toString()).lineSequence().first()
            } finally {
                busy = busy - key
            }
        }
    }

    /** Says a hand-typed value still stands as it is. */
    fun markReviewed(holdingId: String) = change(holdingId) { core, sheet -> core.markReviewed(sheet, listOf(holdingId)).view }

    /**
     * Records a payment that arrived. Its account goes in the note where the holding has a line for each
     * account: that is how the next look knows this part is done.
     */
    fun recordPayment(payment: uniffi.coffeecan.ExpectedPayment, amount: Double, date: String) {
        val current = view?.holdings?.firstOrNull { it.id == payment.holdingId }?.distributions ?: return
        val all = current + uniffi.coffeecan.Distribution(date, amount, payment.kind, payment.account)
        change(paymentKey(payment)) { core, sheet -> core.saveDistributions(sheet, payment.holdingId, all).view }
    }

    fun skipPayment(payment: uniffi.coffeecan.ExpectedPayment) {
        skippedPayments = skippedPayments + paymentKey(payment)
        if (!development) settings.edit().putStringSet("skipped_payments", skippedPayments).apply()
    }

    /** A choice the app remembers between launches (a development run starts from the defaults). */
    fun remembered(key: String, fallback: String): String =
        if (development) fallback else settings.getString("choice_$key", fallback) ?: fallback

    fun remember(key: String, value: String) {
        if (!development) settings.edit().putString("choice_$key", value).apply()
    }

    /** Does the work off the main thread and hands the result back on it. */
    private fun <T> run(work: () -> T, then: (T) -> Unit) {
        working = true
        problem = null
        viewModelScope.launch {
            try {
                then(withContext(Dispatchers.IO) { work() })
            } catch (error: Exception) {
                problem = (error.message ?: error.toString()).lineSequence().first()
                if (stage == Stage.Finding) stage = Stage.SignedOut
            } finally {
                working = false
            }
        }
    }
}

/** One payment Review asks about: the holding and month, and the account where there is a line for each. */
fun paymentKey(payment: uniffi.coffeecan.ExpectedPayment): String =
    if (payment.account.isEmpty()) "${payment.holdingId}|${payment.month}" else "${payment.holdingId}|${payment.month}|${payment.account}"
