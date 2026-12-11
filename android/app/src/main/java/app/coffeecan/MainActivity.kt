// The app's one activity: it holds the model and shows the screen its stage calls for.

package app.coffeecan

import android.os.Bundle
import androidx.fragment.app.FragmentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.compose.ui.graphics.toArgb
import androidx.activity.result.IntentSenderRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.ui.unit.dp
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier

class MainActivity : FragmentActivity() {
    private val model: AppModel by viewModels()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        Appearance.start(this)
        Look.start(this)
        Lock.start(this)
        // Development only, and read before anything is opened: "range=All;income_by=Owner".
        model.preset = intent.getStringExtra("preset").orEmpty().split(";").mapNotNull { pair ->
            pair.split("=", limit = 2).takeIf { it.size == 2 }?.let { it[0] to it[1] }
        }.toMap()
        model.start()
        License.start(this, model.development, if (model.development) intent.getStringExtra("license") else null)
        // A development run can open on a page: scripts/run-android.sh with SHOW=Income.
        if (savedInstanceState == null && (model.development || model.sampleRun)) {
            intent.getStringExtra("show")?.let { asked -> Pages.firstOrNull { it.equals(asked, ignoreCase = true) }?.let(model::show) }
            // EDIT=<a holding's name or symbol>, or EDIT=new, opens the editor once the portfolio is read.
            Dates.Style.of(model.preset["dates"])?.let(model::setDates)
            model.preset["appearance"]?.let(Appearance::show)
            model.preset["look"]?.let(Look.Companion::show)
            // PRESET="import=..." opens the import (Import.kt startForDevelopment says what it takes).
            if (model.preset["import"] != null) model.importing = true
            model.editing = intent.getStringExtra("edit")
            model.opening = intent.getStringExtra("holding")
        }
        setContent {
            // The system's bars and the ground behind the app follow the appearance chosen in Settings.
            val dark = Appearance.dark
            val ground = Ink.background.toArgb()
            LaunchedEffect(dark) {
                val clear = android.graphics.Color.TRANSPARENT
                val bars = if (dark) SystemBarStyle.dark(clear) else SystemBarStyle.light(clear, clear)
                enableEdgeToEdge(statusBarStyle = bars, navigationBarStyle = bars)
                window.setBackgroundDrawable(android.graphics.drawable.ColorDrawable(ground))
            }
            Root(model, this) { Lock.unlock(this) }
        }
    }

    override fun onStop() {
        super.onStop()
        Lock.away()
    }

    override fun onStart() {
        super.onStart()
        Lock.back()
    }
}

@Composable
private fun Root(model: AppModel, activity: android.app.Activity, unlock: () -> Unit) {
    // Google's own consent screen, opened when the model has one waiting.
    val consent = rememberLauncherForActivityResult(ActivityResultContracts.StartIntentSenderForResult()) { result ->
        model.consentAnswered(result.data)
    }
    LaunchedEffect(model.consent) {
        model.consent?.let { screen ->
            model.consentShown()
            consent.launch(IntentSenderRequest.Builder(screen.intentSender).build())
        }
    }

    BoxWithConstraints(Modifier.fillMaxSize().background(Ink.background).safeDrawingPadding()) {
        Device.wide = maxWidth >= 900.dp && maxHeight >= 500.dp
        if (Lock.locked) {
            LaunchedEffect(Unit) { unlock() }
            Locked(unlock)
            return@BoxWithConstraints
        }
        if (License.offering) {
            PurchaseScreen(activity)
            return@BoxWithConstraints
        }
        when (val stage = model.stage) {
            Stage.Starting -> Loading("Coffee Can")
            Stage.SignedOut, Stage.SigningIn -> SignInScreen(model)
            Stage.Finding -> Loading("Looking for your spreadsheet")
            Stage.NeedsSpreadsheet -> CreateSpreadsheetScreen(model)
            is Stage.Choosing -> ChooseSpreadsheetScreen(model, stage.sheets)
            Stage.Ready -> {
                val all = model.view
                when {
                    all != null -> {
                        // One owner's holdings alone, where one is picked. The editor always works on the whole.
                        val owner = model.owner?.takeIf { it in all.owners }
                        val view = remember(all, owner) { if (owner == null) all else uniffi.coffeecan.scopeToOwner(all, owner) }
                        val holding = model.holding?.let { id -> view.holdings.firstOrNull { it.id == id } }
                        val due = remember(view, model.skippedPayments, model.paymentPrompts) { dueCount(view, model) }
                        val page: @Composable () -> Unit = { when {
                            // The import is a page of its own, on the whole portfolio whoever is picked.
                            model.importing && !model.viewOnly && !model.sample -> ImportPage(model)
                            model.editor != null -> Editor(model, all.holdings.firstOrNull { it.id == model.editor })
                            model.menu && !Device.wide -> Menu(model, all, due)
                            holding != null -> HoldingPage(model, view, holding)
                            model.page == "Review" -> ReviewPage(model, view)
                            model.page == "Allocation" -> CompositionPage(model, view)
                            model.page == "Performance" -> PerformancePage(model, view)
                            model.page == "Income" -> IncomePage(model, view)
                            model.page == "Taxes" -> TaxesPage(model, view)
                            model.page == "Private funds" -> PrivateFundsPage(model, view)
                            model.page == "Sold" -> ClosedPage(model, view)
                            model.page == "Settings" -> SettingsPage(model, all)
                            model.page == "Accounts" -> AccountsPage(model, all)
                            else -> Overview(model, view)
                        } }
                        // On a wide screen the menu stays at the side of the page.
                        if (Device.wide) {
                            Row(Modifier.fillMaxSize()) {
                                Menu(model, all, due, sidebar = true)
                                Box(Modifier.fillMaxHeight().width(1.dp).background(Ink.line))
                                Box(Modifier.weight(1f).fillMaxHeight().widthIn(max = 820.dp)) { page() }
                            }
                        } else {
                            page()
                        }
                    }
                    model.problem != null -> Problem(model)
                    else -> Loading("Reading your spreadsheet")
                }
            }
        }
    }
}
