// The first Android screen: proof that the Rust core runs here and reads the
// spreadsheet. It shows net worth and the groups by asset type, from the
// development sheet. Sign-in and the real interface come after.

package app.coffeecan

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.io.File
import java.text.NumberFormat
import kotlin.math.roundToLong
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import uniffi.coffeecan.CoffeeCan
import uniffi.coffeecan.PortfolioView
import uniffi.coffeecan.coreVersion

/** The app's colours, as in Theme.swift. */
object Ink {
    val background = Color(0xFFFCFCFB)
    val text = Color(0xFF161616)
    val muted = Color(0xFF85857F)
    val faint = Color(0xFFB9B9B3)
    val line = Color(0xFFE9E9E4)
    val up = Color(0xFF15803D)
    val down = Color(0xFFC2410C)
}

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContent { Root(File(filesDir, "dev"), File(cacheDir, "core")) }
    }
}

@Composable
private fun Root(dev: File, cache: File) {
    var view by remember { mutableStateOf<PortfolioView?>(null) }
    var problem by remember { mutableStateOf<String?>(null) }

    LaunchedEffect(Unit) {
        val tokens = DevTokens(dev)
        val sheet = tokens.currentSpreadsheetId()
        if (!tokens.present || sheet == null) {
            problem = "No development sign-in on this device. Run scripts/run-android.sh."
            return@LaunchedEffect
        }
        try {
            // The core waits for the network: off the main thread.
            view = withContext(Dispatchers.IO) {
                cache.mkdirs()
                CoffeeCan(cache.path, tokens).sync(sheet, false).view
            }
        } catch (error: Exception) {
            problem = error.message ?: error.toString()
        }
    }

    Box(Modifier.fillMaxSize().background(Ink.background).safeDrawingPadding()) {
        val shown = view
        when {
            shown != null -> Overview(shown)
            else -> Text(
                problem ?: "Reading your spreadsheet",
                color = if (problem == null) Ink.muted else Ink.down,
                fontSize = 15.sp,
                modifier = Modifier.align(Alignment.Center).padding(32.dp),
            )
        }
    }
}

private fun money(value: Double): String = NumberFormat.getIntegerInstance().format(value.roundToLong())

private fun signed(value: Double): String = (if (value > 0) "+" else "") + money(value)

@Composable
private fun Eyebrow(text: String) {
    Text(text.uppercase(), color = Ink.muted, fontSize = 11.sp, fontWeight = FontWeight.Medium, letterSpacing = 1.1.sp)
}

@Composable
private fun Overview(view: PortfolioView) {
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp, vertical = 18.dp)) {
        Eyebrow("Net worth")
        Row(verticalAlignment = Alignment.Bottom) {
            Text(money(view.total.value), color = Ink.text, fontSize = 48.sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-1.6).sp)
            Text(view.viewCurrency, color = Ink.faint, fontSize = 18.sp, fontWeight = FontWeight.Medium,
                 modifier = Modifier.padding(start = 10.dp, bottom = 9.dp))
        }
        view.total.gain?.let { gain ->
            Spacer(Modifier.height(10.dp))
            Eyebrow("Total gain")
            Text(signed(gain), color = if (gain >= 0) Ink.up else Ink.down, fontSize = 17.sp, fontWeight = FontWeight.Medium)
        }
        Spacer(Modifier.height(30.dp))
        Eyebrow("Asset type")
        Spacer(Modifier.height(8.dp))
        Box(Modifier.fillMaxWidth().height(1.dp).background(Ink.line))
        for (line in view.byType) {
            Row(Modifier.fillMaxWidth().padding(vertical = 14.dp), horizontalArrangement = Arrangement.SpaceBetween) {
                Text(line.label.ifEmpty { "No asset type" }, color = Ink.text, fontSize = 17.sp, fontWeight = FontWeight.Medium)
                Text(money(line.value), color = Ink.text, fontSize = 16.sp)
            }
            Box(Modifier.fillMaxWidth().height(1.dp).background(Ink.line))
        }
        Spacer(Modifier.height(26.dp))
        Text("Coffee Can core ${coreVersion()} on Android", color = Ink.faint, fontSize = 12.sp)
    }
}
