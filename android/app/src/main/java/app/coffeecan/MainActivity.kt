// The app's one activity: it holds the model and shows the screen its stage calls for.

package app.coffeecan

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.IntentSenderRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier

class MainActivity : ComponentActivity() {
    private val model: AppModel by viewModels()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        model.start()
        // A development run can open on a page: scripts/run-android.sh with SHOW=Income.
        if (savedInstanceState == null && model.development) {
            intent.getStringExtra("show")?.let { asked -> Pages.firstOrNull { it.equals(asked, ignoreCase = true) }?.let(model::show) }
            // EDIT=<a holding's name or symbol>, or EDIT=new, opens the editor once the portfolio is read.
            model.editing = intent.getStringExtra("edit")
        }
        setContent { Root(model) }
    }
}

@Composable
private fun Root(model: AppModel) {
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

    Box(Modifier.fillMaxSize().background(Ink.background).safeDrawingPadding()) {
        when (val stage = model.stage) {
            Stage.Starting -> Loading("Coffee Can")
            Stage.SignedOut, Stage.SigningIn -> SignInScreen(model)
            Stage.Finding -> Loading("Looking for your spreadsheet")
            Stage.NeedsSpreadsheet -> CreateSpreadsheetScreen(model)
            is Stage.Choosing -> ChooseSpreadsheetScreen(model, stage.sheets)
            Stage.Ready -> {
                val view = model.view
                when {
                    view != null -> {
                        val holding = model.holding?.let { id -> view.holdings.firstOrNull { it.id == id } }
                        when {
                            model.editor != null -> Editor(model, view.holdings.firstOrNull { it.id == model.editor })
                            model.menu -> Menu(model, remember(view, model.skippedPayments) { dueCount(view, model) })
                            holding != null -> HoldingPage(model, view, holding)
                            model.page == "Review" -> ReviewPage(model, view)
                            model.page == "Composition" -> CompositionPage(model, view)
                            model.page == "Performance" -> PerformancePage(model, view)
                            model.page == "Income" -> IncomePage(model, view)
                            else -> Overview(model, view)
                        }
                    }
                    model.problem != null -> Problem(model)
                    else -> Loading("Reading your spreadsheet")
                }
            }
        }
    }
}
