// The Overview: net worth and what it is made of. A first cut of the page the
// Mac and iPhone apps open on.

package app.coffeecan

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.coffeecan.PortfolioView

@Composable
fun Problem(model: AppModel) {
    Box(Modifier.fillMaxSize().padding(32.dp), contentAlignment = Alignment.Center) {
        Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(16.dp)) {
            Text(model.problem ?: "", color = Ink.alert, fontSize = 15.sp, textAlign = TextAlign.Center)
            QuietButton("Try again", strong = true) { model.refresh() }
            if (!model.development) QuietButton("Sign out") { model.signOut() }
        }
    }
}

@Composable
private fun Stat(label: String, value: String, detail: String, color: androidx.compose.ui.graphics.Color) {
    Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
        Eyebrow(label)
        Row(verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            Text(value, color = color, fontSize = 17.sp, fontWeight = FontWeight.Medium)
            if (detail.isNotEmpty()) Text(detail, color = Ink.muted, fontSize = 13.sp, modifier = Modifier.padding(bottom = 1.dp))
        }
    }
}

@Composable
fun Overview(model: AppModel, view: PortfolioView) {
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp, vertical = 18.dp)) {
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
            Text(model.spreadsheet?.name?.ifEmpty { "Coffee Can" } ?: "Coffee Can", color = Ink.text, fontSize = 17.sp, fontWeight = FontWeight.SemiBold)
            QuietButton(if (model.working) "Updating" else "Refresh") { model.refresh(force = true) }
        }
        Spacer(Modifier.height(18.dp))
        Eyebrow("Net worth")
        Row(verticalAlignment = Alignment.Bottom) {
            Text(Format.money(view.total.value), color = Ink.text, fontSize = 48.sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-1.6).sp)
            Text(view.viewCurrency, color = Ink.faint, fontSize = 18.sp, fontWeight = FontWeight.Medium,
                 modifier = Modifier.padding(start = 10.dp, bottom = 9.dp))
        }
        Spacer(Modifier.height(12.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(34.dp)) {
            view.total.dayChange?.let { Stat("Today", Format.signedMoney(it), Format.percent(view.total.dayChangePct), if (it >= 0) Ink.up else Ink.down) }
            view.total.gain?.let { Stat("Total gain", Format.signedMoney(it), Format.percent(view.total.gainPct), if (it >= 0) Ink.up else Ink.down) }
        }
        Spacer(Modifier.height(30.dp))
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            Eyebrow("Asset type")
            Eyebrow("Value · Gain")
        }
        Spacer(Modifier.height(8.dp))
        Hairline()
        for (line in view.byType) {
            Row(Modifier.fillMaxWidth().padding(vertical = 13.dp), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
                Text(line.label.ifEmpty { "No asset type" }, color = Ink.text, fontSize = 17.sp, fontWeight = FontWeight.Medium)
                Column(horizontalAlignment = Alignment.End) {
                    Text(Format.money(line.value), color = Ink.text, fontSize = 16.sp)
                    line.gain?.let { Text("${Format.signedMoney(it)}  ${Format.percent(line.gainPct)}", color = if (it >= 0) Ink.up else Ink.down, fontSize = 12.sp) }
                }
            }
            Hairline()
        }
        model.problem?.let {
            Spacer(Modifier.height(18.dp))
            Text(it, color = Ink.alert, fontSize = 13.sp)
        }
        Spacer(Modifier.height(26.dp))
        if (!model.development) QuietButton("Sign out") { model.signOut() }
    }
}
