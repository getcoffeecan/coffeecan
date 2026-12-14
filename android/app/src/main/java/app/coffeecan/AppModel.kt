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
    /** Why, in the core's own words, for the line that says so. */
    var historyProblem by mutableStateOf("")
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
        closeImport()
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

    /** A debug build asked to start in the sample portfolio: PRESET="sample=1", or "sample=Household" to name it so for a picture. */
    val sampleRun get() = BuildConfig.DEBUG && preset["sample"] != null

    private val context: Context get() = getApplication()
    private val settings get() = context.getSharedPreferences("coffeecan", Context.MODE_PRIVATE)
    private val google by lazy { GoogleSession(context) }
    private var core: CoffeeCan? = null
    private var lastToken: String? = null

    /** Called once when the app opens. */
    fun start() {
        if (stage != Stage.Starting) return
        skippedPayments = settings.getStringSet("skipped_payments", emptySet())?.toSet() ?: emptySet()
        loadProfiles()
        Format.hidden = settings.getBoolean("hide_balances", false)
        // What was chosen: by its own key, else by the older one that only knew two formats, else by the region.
        dateStyle = Dates.Style.of(settings.getString("date_style", null))
            ?: if (settings.contains("us_dates")) (if (settings.getBoolean("us_dates", false)) Dates.Style.Us else Dates.Style.Iso) else Dates.Style.regional
        Dates.style = dateStyle
        paymentPrompts = settings.getBoolean("payment_prompts", true)
        val dev = DevTokens(File(context.filesDir, "dev"))
        val sheet = dev.currentSpreadsheetId()
        if (dev.present && sheet != null) {
            development = true
            adopt(dev)
            // A name for the profile, for screenshots (run-android.sh PROFILE=).
            val name = File(context.filesDir, "dev/profile.txt").takeIf { it.exists() }?.readText()?.trim()?.ifEmpty { null } ?: "Coffee Can (dev)"
            open(SpreadsheetRef(sheet, name, "https://docs.google.com/spreadsheets/d/$sheet/edit"), remember = false)
            return
        }
        // A debug build can start in the sample, for a picture of it: PRESET="sample=1" with SIGNIN=1.
        if (sampleRun) {
            stage = Stage.SignedOut
            openSample()
            return
        }
        // Signed out on this device: Google would still say yes without asking, so it is not asked.
        if (settings.getBoolean("signed_out", false)) {
            stage = Stage.SignedOut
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
        val choose = settings.getBoolean("signed_out", false)
        viewModelScope.launch { settle(withContext(Dispatchers.IO) { google.ask(choose) }) }
    }

    /**
     * True when the open spreadsheet is shared with the user to view only: it is shown, and nothing in the app offers
     * to change it. Known from the last reading, and kept for each profile so that the copy on the device opens the
     * same way before Google has answered.
     */
    var viewOnly by mutableStateOf(false)
        private set

    private fun noteAccess(viewOnly: Boolean, id: String) {
        val known = settings.getStringSet("view_only_profiles", emptySet()) ?: emptySet()
        if (!development && !sample) settings.edit().putStringSet("view_only_profiles", if (viewOnly) known + id else known - id).apply()
        if (id == spreadsheet?.id) this.viewOnly = viewOnly
    }

    /** Why a shared spreadsheet could not be opened, for the Profiles part of Settings and the first screen. */
    var sharingProblem by mutableStateOf<String?>(null)
        private set
    // Google's screen, when it is open, is the picker and not the sign-in.
    private var picking = false

    /**
     * Opens a spreadsheet that somebody else shared with the user: Google's picker hands it to the app, which
     * could not reach it otherwise.
     */
    fun openShared() {
        if (development || core == null) return
        sharingProblem = null
        viewModelScope.launch {
            when (val grant = withContext(Dispatchers.IO) { google.pick() }) {
                is Grant.NeedsConsent -> { picking = true; consent = grant.screen }
                is Grant.Granted -> sharingProblem = "Google did not show its list of spreadsheets. Try again."
                is Grant.Refused -> sharingProblem = grant.reason
            }
        }
    }

    private fun pickAnswered(data: Intent?) {
        // Backed out of: nothing to say.
        if (data == null) return
        val core = core ?: return
        val id = try {
            google.picked(data).firstOrNull()
        } catch (error: Exception) {
            sharingProblem = "Google did not complete it (${error.message ?: "no reason given"})."
            return
        }
        if (id == null) {
            sharingProblem = "No spreadsheet was chosen."
            return
        }
        // Not through `run`: a spreadsheet that cannot be opened here must leave the open one as it is.
        viewModelScope.launch {
            try {
                val sheet = withContext(Dispatchers.IO) { core.pickedSpreadsheet(id) }
                settings.edit().putStringSet("shared_profiles", (settings.getStringSet("shared_profiles", emptySet()) ?: emptySet()) + sheet.id).apply()
                open(sheet)
                // To the portfolio itself, not the list it was chosen from.
                show("Overview")
            } catch (error: uniffi.coffeecan.CoffeeCanException.InvalidInput) {
                sharingProblem = "That is not a Coffee Can spreadsheet. Choose one that Coffee Can made."
            } catch (error: Exception) {
                sharingProblem = "The spreadsheet could not be opened: ${error.message ?: "no reason given"}"
            }
        }
    }

    /** The consent screen has been opened: it is not opened twice. */
    fun consentShown() {
        consent = null
    }

    /** Google's consent screen closed, with this answer (none if it was backed out of). */
    fun consentAnswered(data: Intent?) {
        if (picking) {
            picking = false
            return pickAnswered(data)
        }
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
        settings.edit().remove("signed_out").apply()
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

    // MARK: The sample portfolio

    /**
     * True while the sample portfolio is on screen: a made-up household carried in the app, shown before anybody signs
     * in (Isaac, 2026-12-04, for people who want a look before they give Google's permission). Nothing is asked of
     * Google for it, nothing is kept, and nothing in it can be changed.
     */
    var sample by mutableStateOf(false)
        private set

    /**
     * What was ticked, typed or dismissed on the sample's Review page: those rows leave the list and nothing is
     * written. Forgotten when the sample is left.
     */
    var sampleDone by mutableStateOf(setOf<String>())
        private set

    fun openSample() {
        if (stage != Stage.SignedOut) return
        problem = null
        sample = true
        val cache = File(context.cacheDir, "core-sample")
        cache.mkdirs()
        core = CoffeeCan(cache.path, object : AccessTokens {
            override fun accessToken(): String = throw uniffi.coffeecan.CoffeeCanException.Auth("The sample portfolio is not signed in to Google.")
        })
        val sheet = SpreadsheetRef("sample", preset["sample"]?.takeIf { sampleRun && it != "1" } ?: "Sample portfolio", "")
        // In memory only: it is not one of the user's profiles.
        profiles = listOf(sheet)
        open(sheet, remember = false)
    }

    /** Back to the sign-in screen, where the user's own begins. */
    fun leaveSample() {
        if (!sample) return
        sample = false
        sampleDone = emptySet()
        sampleShared = sampleSharedAtFirst
        core = null
        view = null
        history = null
        shownHistory = null
        owner = null
        holding = null
        editor = null
        spreadsheet = null
        viewOnly = false
        menu = false
        problem = null
        page = "Overview"
        loadProfiles()
        stage = Stage.SignedOut
    }

    fun signOut() {
        // The sample has no sign-in to end, and nothing of the user's may be cleared for it.
        if (sample) return leaveSample()
        viewModelScope.launch(Dispatchers.IO) { google.signOut() }
        // What was last read from the spreadsheets goes with the sign-in.
        File(context.cacheDir, "core").deleteRecursively()
        settings.edit().clear().putBoolean("signed_out", true).apply()
        core = null
        view = null
        history = null
        shownHistory = null
        owner = null
        profiles = emptyList()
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
        if (sheet.id != spreadsheet?.id) {
            // From one profile to another: the new one opens on its Overview, not on the page the last was left on.
            if (spreadsheet != null) page = "Overview"
            // Nothing from the previous spreadsheet may stay on screen.
            history = null
            shownHistory = null
            holding = null
            editor = null
            owner = null
            // An import that was open belongs to the profile that was left.
            closeImport()
        }
        spreadsheet = sheet
        if (!sample) rememberProfile(sheet)
        menu = false
        if (remember && !development) {
            settings.edit().putString("sheet_id", sheet.id).putString("sheet_name", sheet.name)
                .putString("sheet_url", sheet.url).apply()
        }
        stage = Stage.Ready
        viewOnly = sample || sheet.id in (settings.getStringSet("view_only_profiles", emptySet()) ?: emptySet())
        // What was read last time shows at once; the fresh read replaces it.
        view = runCatching { core.cachedView(sheet.id) }.getOrNull()
        openAsked()
        refresh()
    }

    fun refresh(force: Boolean = false) {
        val core = core ?: return
        val sheet = spreadsheet ?: return
        // Development only: PRESET="frozen=1" keeps what was read last time, so that a set of screenshots agrees to the dollar.
        if (frozen && view != null) return updateHistory()
        run({ core.sync(sheet.id, force) }) { synced ->
            // The profile was changed while this was reading: what came back belongs to the one that was left,
            // and must not be put on screen under the new one's name.
            if (spreadsheet?.id != sheet.id) return@run
            noteAccess(synced.viewOnly, sheet.id)
            view = synced.view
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
                scopeHistory()
                if (!(frozen && view != null)) view = it.view
                openAsked()
            }.onFailure {
                historyMissing = history == null
                historyProblem = it.message.orEmpty()
            }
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

    // MARK: Profiles

    /** The spreadsheets this device has opened, to switch between: each one is a profile. Only name, id and address are kept. */
    var profiles by mutableStateOf(listOf<SpreadsheetRef>())
        private set

    /** Ids of spreadsheets taken off the profiles here. They stay in the user's Drive. */
    var removedProfiles by mutableStateOf(setOf<String>())
        private set

    private fun loadProfiles() {
        removedProfiles = settings.getStringSet("removed_profiles", emptySet())?.toSet() ?: emptySet()
        profiles = (settings.getString("profiles", "") ?: "").lines().mapNotNull { line ->
            val parts = line.split("\t")
            if (parts.size == 3 && parts[0].isNotEmpty()) SpreadsheetRef(parts[0], parts[1], parts[2]) else null
        }
    }

    private fun saveProfiles() {
        if (development) return
        settings.edit().putString("profiles", profiles.joinToString("\n") { "${it.id}\t${it.name.replace("\t", " ").replace("\n", " ")}\t${it.url}" })
            .putStringSet("removed_profiles", removedProfiles).apply()
    }

    /** Adds a spreadsheet to the profiles, or brings its name up to date. Opening one that was removed puts it back. */
    private fun rememberProfile(sheet: SpreadsheetRef) {
        profiles = if (profiles.any { it.id == sheet.id }) profiles.map { if (it.id == sheet.id && sheet.name.isNotEmpty()) sheet else it } else profiles + sheet
        removedProfiles = removedProfiles - sheet.id
        saveProfiles()
    }

    /** Takes a spreadsheet off the profiles. The spreadsheet itself is not touched; the one that is open stays. */
    fun removeProfile(sheet: SpreadsheetRef) {
        if (sheet.id == spreadsheet?.id) return
        profiles = profiles.filter { it.id != sheet.id }
        removedProfiles = removedProfiles + sheet.id
        saveProfiles()
    }

    // MARK: Sharing and deleting the open profile

    private suspend fun <T> drive(work: (CoffeeCan, String) -> T): T {
        val core = core ?: throw IllegalStateException("Not signed in.")
        val sheet = spreadsheet ?: throw IllegalStateException("No spreadsheet is open.")
        return withContext(Dispatchers.IO) { work(core, sheet.id) }
    }

    /** Who the open profile's spreadsheet is shared with. Google's own list: nothing of it is kept. */
    suspend fun sharing(): uniffi.coffeecan.Sharing =
        if (sample) uniffi.coffeecan.Sharing(sampleShared, true) else drive { core, sheet -> core.sharing(sheet) }

    /**
     * Who the sample portfolio is "shared" with: made up, kept only while the sample is open, so that sharing can
     * be tried and shown (Isaac, 2026-12-09). Nothing is asked of Google and nobody is emailed.
     */
    private val sampleSharedAtFirst = listOf(
        uniffi.coffeecan.SharedWith("sample-owner", "sam@example.com", "Sam", uniffi.coffeecan.ShareRole.OWNER, true, true),
        uniffi.coffeecan.SharedWith("sample-riley", "riley@example.com", "Riley", uniffi.coffeecan.ShareRole.EDITOR, false, true))
    private var sampleShared = sampleSharedAtFirst

    suspend fun share(email: String, role: uniffi.coffeecan.ShareRole, note: String): uniffi.coffeecan.Sharing {
        if (!sample) return drive { core, sheet -> core.share(sheet, email, role, note) }
        if ("@" !in email || " " in email) throw IllegalArgumentException("$email is not an email address.")
        val known = sampleShared.firstOrNull { it.email.equals(email, ignoreCase = true) }
        sampleShared = when {
            known == null -> sampleShared + uniffi.coffeecan.SharedWith("sample-${email.lowercase()}", email, email, role, false, true)
            known.role == uniffi.coffeecan.ShareRole.OWNER -> sampleShared
            else -> sampleShared.map { if (it.id == known.id) it.copy(role = role) else it }
        }
        return uniffi.coffeecan.Sharing(sampleShared, true)
    }

    suspend fun setShareRole(entry: String, role: uniffi.coffeecan.ShareRole): uniffi.coffeecan.Sharing {
        if (!sample) return drive { core, sheet -> core.setShareRole(sheet, entry, role) }
        sampleShared = sampleShared.map { if (it.id == entry) it.copy(role = role) else it }
        return uniffi.coffeecan.Sharing(sampleShared, true)
    }

    suspend fun unshare(entry: String): uniffi.coffeecan.Sharing {
        if (!sample) return drive { core, sheet -> core.unshare(sheet, entry) }
        sampleShared = sampleShared.filter { it.id != entry }
        return uniffi.coffeecan.Sharing(sampleShared, true)
    }

    /**
     * Deletes the open profile: its spreadsheet goes to the trash of the user's Google Drive (Isaac, 2026-12-06:
     * a danger zone, the name typed first). The next profile opens, or the screen that makes one.
     */
    suspend fun deleteOpenProfile() {
        val sheet = spreadsheet ?: return
        if (sample) return
        // A development run is on the dev sheet, which is not to be thrown away from a screen.
        if (development) throw IllegalStateException("A development run does not delete its spreadsheet.")
        drive { core, id -> core.deleteSpreadsheet(id) }
        profiles = profiles.filter { it.id != sheet.id }
        removedProfiles = removedProfiles - sheet.id
        settings.edit().putStringSet("shared_profiles", (settings.getStringSet("shared_profiles", emptySet()) ?: emptySet()) - sheet.id).apply()
        saveProfiles()
        closeImport()
        spreadsheet = null
        view = null
        history = null
        shownHistory = null
        holding = null
        editor = null
        owner = null
        viewOnly = false
        page = "Overview"
        val next = profiles.firstOrNull()
        if (next != null) open(next) else {
            settings.edit().remove("sheet_id").remove("sheet_name").remove("sheet_url").apply()
            stage = Stage.NeedsSpreadsheet
        }
    }

    fun restoreRemovedProfiles() {
        removedProfiles = emptySet()
        saveProfiles()
        refreshProfiles()
    }

    /** Asks Google for the Coffee Can spreadsheets in the user's Drive and makes them the profiles. */
    fun refreshProfiles() {
        val core = core ?: return
        if (development) return
        run({ core.findSpreadsheets() }) { found ->
            val all = found.filter { it.id !in removedProfiles }.toMutableList()
            spreadsheet?.let { open -> if (all.none { it.id == open.id }) all.add(0, open) }
            // Those opened through Google's picker are somebody else's: a look in the user's Drive may not list them.
            val shared = settings.getStringSet("shared_profiles", emptySet()) ?: emptySet()
            for (kept in profiles) if (kept.id in shared && kept.id !in removedProfiles && all.none { it.id == kept.id }) all.add(kept)
            profiles = all
            saveProfiles()
        }
    }

    /** Shows the create screen while a spreadsheet is already open, so a second one can be started. */
    fun startNewSpreadsheet() {
        if (License.readOnly) {
            License.offering = true
            return
        }
        problem = null
        menu = false
        stage = Stage.NeedsSpreadsheet
    }

    val canGoBack: Boolean get() = spreadsheet != null

    fun backToPortfolio() {
        if (spreadsheet == null) return
        problem = null
        stage = Stage.Ready
    }

    // MARK: How things are shown

    /** One owner's holdings alone, or everyone's. */
    var owner by mutableStateOf<String?>(null)
        private set

    /** When what is on screen was read from the spreadsheet: "Updated 14:02", or with the day when it was not today. */
    fun updatedText(): String? {
        val sheet = spreadsheet ?: return null
        val seconds = runCatching { core?.cachedAt(sheet.id) }.getOrNull() ?: return null
        val read = java.time.Instant.ofEpochSecond(seconds).atZone(java.time.ZoneId.systemDefault())
        val time = read.format(java.time.format.DateTimeFormatter.ofLocalizedTime(java.time.format.FormatStyle.SHORT))
        if (read.toLocalDate() == java.time.LocalDate.now()) return "Updated $time"
        return "Updated ${read.format(java.time.format.DateTimeFormatter.ofPattern("d MMM"))}, $time"
    }

    /** The history as the chosen owner's. */
    var shownHistory by mutableStateOf<History?>(null)
        private set

    fun showOwner(owner: String?) {
        this.owner = owner
        menu = false
        scopeHistory()
    }

    private fun scopeHistory() {
        val all = history
        val who = owner
        shownHistory = if (all == null || who == null) all else uniffi.coffeecan.historyForOwner(all, who)
    }

    /** Amounts are written as dots while this is on. Remembered between launches. */
    var hideBalances: Boolean
        get() = Format.hidden
        set(value) {
            Format.hidden = value
            if (!development) settings.edit().putBoolean("hide_balances", value).apply()
        }

    /** How dates are typed and shown. */
    var dateStyle by mutableStateOf(Dates.Style.Iso)
        private set

    fun setDates(style: Dates.Style) {
        dateStyle = style
        Dates.style = style
        if (!development) settings.edit().putString("date_style", style.key).apply()
    }

    /** Whether Review asks about payments that were due. */
    var paymentPrompts by mutableStateOf(true)
        private set

    fun setPrompts(on: Boolean) {
        paymentPrompts = on
        settings.edit().putBoolean("payment_prompts", on).apply()
    }

    fun setViewCurrency(code: String) {
        val core = core ?: return
        val sheet = spreadsheet ?: return
        // The currency is kept in the spreadsheet, which a viewer cannot change.
        if (viewOnly) return
        if (License.readOnly) {
            License.offering = true
            return
        }
        run({ core.setViewCurrency(sheet.id, code).view }) {
            view = it
            updateHistory()
        }
    }

    // MARK: Changes

    /** Development only: a holding to open the editor on once the portfolio is read, by name or symbol; "new" for the add form. */
    var editing: String? = null

    /** Development only: a holding whose page to open once the portfolio is read. */
    var opening: String? = null

    private fun openAsked() {
        val holdings = view?.holdings ?: return
        val named = { asked: String -> holdings.firstOrNull { it.name.equals(asked, true) || it.key.equals(asked, true) }?.id }
        editing?.let { editor = if (it == "new") "new" else named(it) }
        opening?.let { holding = named(it) }
        editing = null
        opening = null
    }

    /** The holding editor: "new", a holding's id, or none when it is closed. */
    var editor by mutableStateOf<String?>(null)

    /** Asks Google about a symbol. Reading is never held back. */
    suspend fun checkSymbol(symbol: String): uniffi.coffeecan.SymbolCheck {
        val core = core ?: throw IllegalStateException("Not signed in.")
        val sheet = spreadsheet ?: throw IllegalStateException("No spreadsheet is open.")
        return withContext(Dispatchers.IO) { core.checkSymbol(sheet.id, symbol) }
    }

    /** Makes a change in the spreadsheet. Past the free trial, changes wait for the app to be unlocked. */
    private suspend fun <T> call(work: (CoffeeCan, String) -> T): T {
        if (viewOnly) throw IllegalStateException("This spreadsheet is shared with you to view. Ask its owner to make you an editor to change it.")
        License.requireUnlocked()
        val core = core ?: throw IllegalStateException("Not signed in.")
        val sheet = spreadsheet ?: throw IllegalStateException("No spreadsheet is open.")
        return withContext(Dispatchers.IO) { work(core, sheet.id) }
    }

    /** Shows the portfolio as a change left it. The history is read again where the change can move the past. */
    private fun took(result: uniffi.coffeecan.SyncResult, history: Boolean = true) {
        spreadsheet?.let { noteAccess(result.viewOnly, it.id) }
        view = result.view
        if (history && !gathering) updateHistory()
    }

    // MARK: Import

    /** The import from a file is open: a page of its own, over whatever page was there. */
    var importing by mutableStateOf(false)

    /** What the open import has been told so far. Kept here so that turning the device does not lose it. */
    var importer: ImportState? = null

    fun openImport() {
        if (viewOnly || sample) return
        if (License.readOnly) {
            License.offering = true
            return
        }
        importer = null
        menu = false
        holding = null
        importing = true
    }

    fun closeImport() {
        importing = false
        importer = null
        lotsRequest = null
    }

    /** A holding's lot details file, chosen from its editor: the import opens on it with the holding named. */
    class LotsRequest(val holding: String, val account: String?, val file: Picked)

    var lotsRequest: LotsRequest? = null

    /** Opens the import on a holding's lots, from its editor, which closes (Isaac, 2026-12-04, on the Mac first). */
    fun importLots(of: uniffi.coffeecan.HoldingView, file: Picked) {
        if (viewOnly || sample) return
        if (License.readOnly) {
            License.offering = true
            return
        }
        val accounts = of.lots.map { it.account }.filter { it.isNotEmpty() }.toSet()
        importer = null
        lotsRequest = LotsRequest(of.key, accounts.singleOrNull(), file)
        editor = null
        holding = null
        menu = false
        importing = true
    }

    /** True while a run of changes is made that reads the history once at its end. */
    private var gathering = false

    /** A run of changes with one reading of the history at the end, not one after every change. */
    suspend fun together(work: suspend () -> Unit) {
        gathering = true
        try {
            work()
        } finally {
            gathering = false
            updateHistory()
        }
    }

    /** Reads the portfolio again, to see what a change whose answer was lost has left. */
    suspend fun reread() {
        val core = core ?: return
        val sheet = spreadsheet ?: return
        val synced = withContext(Dispatchers.IO) { core.sync(sheet.id, false) }
        noteAccess(synced.viewOnly, sheet.id)
        view = synced.view
    }

    suspend fun saveImportSetup(setup: uniffi.coffeecan.ImportSetup) =
        took(call { core, sheet -> core.saveImportSetup(sheet, setup) }, history = false)

    /** Says hand-typed values stand as of today, and waits for it. */
    suspend fun reviewedNow(holdingIds: List<String>) =
        took(call { core, sheet -> core.markReviewed(sheet, holdingIds) }, history = false)

    suspend fun addHolding(holding: uniffi.coffeecan.NewHolding, lots: List<uniffi.coffeecan.NewLot>) =
        took(call { core, sheet -> core.addHolding(sheet, holding, lots) }.result)

    suspend fun saveHolding(id: String, changes: uniffi.coffeecan.HoldingChanges, edits: List<uniffi.coffeecan.LotEdit>,
                            added: List<uniffi.coffeecan.NewLot>, deleted: List<String>) =
        took(call { core, sheet -> core.saveHolding(sheet, id, changes, edits, added, deleted) })

    suspend fun saveDistributions(id: String, payments: List<uniffi.coffeecan.Distribution>) =
        took(call { core, sheet -> core.saveDistributions(sheet, id, payments) }, history = false)

    suspend fun closeLots(id: String, date: String, sales: List<uniffi.coffeecan.Sale>, note: String) =
        took(call { core, sheet -> core.closeLots(sheet, id, date, sales, note) })

    /** Records something bought and sold before the app knew of it: no holding, no history. */
    suspend fun addClosed(lot: uniffi.coffeecan.ClosedLot) =
        took(call { core, sheet -> core.addClosed(sheet, lot) }, history = false)

    /** Puts right a sold lot: `was` is the lot as it is shown. */
    suspend fun updateClosed(was: uniffi.coffeecan.ClosedLot, now: uniffi.coffeecan.ClosedEdit) =
        took(call { core, sheet -> core.updateClosed(sheet, was, now) }, history = false)

    /** Takes the record of a sale out. What was sold is not put back. */
    suspend fun setClosedTax(was: uniffi.coffeecan.ClosedLot, kind: String) =
        took(call { core, sheet -> core.setClosedTax(sheet, was, kind) }, history = false)

    suspend fun deleteClosed(was: uniffi.coffeecan.ClosedLot) =
        took(call { core, sheet -> core.deleteClosed(sheet, was) }, history = false)

    /**
     * Whether the holding was entered today: the app first logged it on the latest date of the history, or has not
     * logged it yet. Deleted the same day, it was most likely a mistake, and its past is offered for removal.
     */
    fun enteredToday(id: String): Boolean {
        val all = history ?: return false
        val latest = all.dates.lastOrNull() ?: return false
        val first = all.firstLogged.firstOrNull { it.holdingId == id } ?: return true
        return first.date == latest
    }

    /** `withHistory` also takes the holding's rows out of the history log: for something entered by mistake. */
    suspend fun deleteHolding(id: String, withHistory: Boolean = false) {
        took(call { core, sheet -> core.deleteHolding(sheet, id, withHistory) })
        if (holding == id) holding = null
    }

    suspend fun addAccount(name: String, owner: String, taxTreatment: String) =
        took(call { core, sheet -> core.addAccount(sheet, uniffi.coffeecan.NewAccount(name, owner, taxTreatment)) }.result, history = false)

    suspend fun updateAccount(id: String, changes: uniffi.coffeecan.AccountChanges) =
        took(call { core, sheet -> core.updateAccount(sheet, id, changes) })

    suspend fun setTaxInputs(inputs: uniffi.coffeecan.TaxInputs) = took(call { core, sheet -> core.setTaxInputs(sheet, inputs) }, history = false)

    suspend fun savePlans(plans: List<uniffi.coffeecan.TargetPlan>) = took(call { core, sheet -> core.savePlans(sheet, plans) }, history = false)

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
        if (viewOnly) return
        if (License.readOnly) {
            License.offering = true
            return
        }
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
    fun markReviewed(holdingId: String) = if (sample) sampleDone = sampleDone + holdingId else change(holdingId) { core, sheet -> core.markReviewed(sheet, listOf(holdingId)).view }

    /** Says several hand-typed values still stand. */
    fun markReviewed(holdingIds: List<String>) = if (sample) sampleDone = sampleDone + holdingIds else change("all") { core, sheet -> core.markReviewed(sheet, holdingIds).view }

    /** Types a new figure over a hand-typed value. */
    fun updateValue(holdingId: String, value: Double) = if (sample) sampleDone = sampleDone + holdingId else change(holdingId) { core, sheet ->
        core.saveHolding(sheet, holdingId, uniffi.coffeecan.HoldingChanges(price = uniffi.coffeecan.PriceInput.Manual(value)), emptyList(), emptyList(), emptyList()).view
    }

    /**
     * Says what was paid of a scheduled payment whose day has come, and when: its rows take the date and their
     * share of the amount, and stop being a plan unless the day is still ahead.
     */
    fun confirmPayment(payment: uniffi.coffeecan.UpcomingPayment, amount: Double, date: String) {
        if (sample) {
            sampleDone = sampleDone + "confirm|${payment.holdingId}|${payment.date}"
            return
        }
        val holding = view?.holdings?.firstOrNull { it.id == payment.holdingId } ?: return
        val rows = holding.lots.filter { it.planned && it.purchaseDate == payment.date }
        val before = rows.mapNotNull { it.costBasis }.sum()
        val later = date > java.time.LocalDate.now().toString()
        val edits = rows.map { row ->
            val cost = row.costBasis
            uniffi.coffeecan.LotEdit(row.id, uniffi.coffeecan.LotChanges(
                purchaseDate = if (date != row.purchaseDate) date else null,
                costBasis = if (before > 0 && kotlin.math.abs(amount - before) > 0.005 && cost != null) Math.round(cost * amount / before * 100) / 100.0 else null,
                planned = if (later) null else false))
        }
        change("confirm|${payment.holdingId}|${payment.date}") { core, sheet ->
            core.saveHolding(sheet, holding.id, uniffi.coffeecan.HoldingChanges(), edits, emptyList(), emptyList()).view
        }
    }

    /**
     * Records a payment that arrived. Its account goes in the note where the holding has a line for each
     * account: that is how the next look knows this part is done.
     */
    fun recordPayment(payment: uniffi.coffeecan.ExpectedPayment, amount: Double, date: String) {
        if (sample) {
            sampleDone = sampleDone + paymentKey(payment)
            return
        }
        val current = view?.holdings?.firstOrNull { it.id == payment.holdingId }?.distributions ?: return
        val all = current + uniffi.coffeecan.Distribution(date, amount, payment.kind, payment.account)
        change(paymentKey(payment)) { core, sheet -> core.saveDistributions(sheet, payment.holdingId, all).view }
    }

    fun skipPayment(payment: uniffi.coffeecan.ExpectedPayment) {
        if (sample) {
            sampleDone = sampleDone + paymentKey(payment)
            return
        }
        skippedPayments = skippedPayments + paymentKey(payment)
        if (!development) settings.edit().putStringSet("skipped_payments", skippedPayments).apply()
    }

    /** A choice the app remembers between launches (a development run starts from the defaults). */
    private val frozen get() = development && preset["frozen"] == "1"

    /** Whether a page's opening explanation has been shown before; asking marks it as shown. A development run has always seen it. */
    fun introSeen(page: String): Boolean {
        if (development) return true
        val seen = settings.getBoolean("intro_$page", false)
        if (!seen) settings.edit().putBoolean("intro_$page", true).apply()
        return seen
    }

    /** Development only: choices to start from in place of the defaults, by the names `remembered` is asked for. */
    var preset: Map<String, String> = emptyMap()

    fun remembered(key: String, fallback: String): String =
        if (development) preset[key] ?: fallback else settings.getString("choice_$key", fallback) ?: fallback

    fun remember(key: String, value: String) {
        if (!development) settings.edit().putString("choice_$key", value).apply()
    }

    /** Does the work off the main thread and hands the result back on it. */
    private fun <T> run(work: () -> T, then: (T) -> Unit) {
        working = true
        problem = null
        viewModelScope.launch {
            try {
                val answer = try {
                    withContext(Dispatchers.IO) { work() }
                } catch (refused: uniffi.coffeecan.CoffeeCanException.Auth) {
                    // Google turned the token away. Play services may only be holding a stale one: drop it and try
                    // once more. Where the permission itself is gone, the second try says so, and the user signs in.
                    if (development) throw refused
                    withContext(Dispatchers.IO) { google.forget(); work() }
                }
                then(answer)
            } catch (error: uniffi.coffeecan.CoffeeCanException.Auth) {
                if (development) {
                    problem = (error.message ?: error.toString()).lineSequence().first()
                } else {
                    problem = "Your Google sign-in has expired. Sign in again."
                    stage = Stage.SignedOut
                }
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
