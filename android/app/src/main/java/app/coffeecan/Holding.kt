// A holding's page, to read: what it is worth, its price over time, the
// position, its lots and what it has paid. Opened over the Overview.

package app.coffeecan

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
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
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.coffeecan.HoldingView
import uniffi.coffeecan.PortfolioView

@Composable
fun HoldingPage(model: AppModel, view: PortfolioView, holding: HoldingView) {
    BackHandler { model.holding = null }
    var range by remember { mutableStateOf("1Y") }
    val accounts = view.accounts.associate { it.id to it.name }
    fun account(of: String) = accounts[of] ?: of

    Column(Modifier.fillMaxSize()) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 10.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            QuietButton("‹ Back", strong = true) { model.holding = null }
        }
        Hairline()
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp, vertical = 18.dp)) {
            Eyebrow(listOf(holding.assetType, holding.subtype).filter { it.isNotBlank() }.joinToString(" · ").ifEmpty { "Holding" })
            Spacer(Modifier.height(4.dp))
            Text(holding.name.ifEmpty { holding.key }, color = Ink.text, fontSize = 24.sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.4).sp)
            if (holding.name.isNotEmpty() && holding.key.isNotEmpty() && holding.key != holding.name) {
                Text(holding.key, color = Ink.muted, fontSize = 14.sp)
            }
            Spacer(Modifier.height(14.dp))
            Row(verticalAlignment = Alignment.Bottom) {
                Text(Format.money(holding.value), color = Ink.text, fontSize = 40.sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-1.2).sp)
                Text(view.viewCurrency, color = Ink.faint, fontSize = 16.sp, fontWeight = FontWeight.Medium,
                     modifier = Modifier.padding(start = 8.dp, bottom = 8.dp))
            }
            holding.problem?.let { Text(it, color = Ink.alert, fontSize = 13.sp, modifier = Modifier.padding(top = 6.dp)) }
            Spacer(Modifier.height(14.dp))
            Halves(
                { Stat("Today", Format.signedMoney(holding.dayChange), Format.percent(holding.dayChangePct), tone(holding.dayChange), it) },
                { Stat(if (holding.debt) "Change" else "Total gain", Format.signedMoney(holding.gain), Format.percent(holding.gainPct), tone(holding.gain), it) },
            )

            // The price over time, where the history has one for this holding.
            val history = model.history
            val prices = history?.unitPrices?.firstOrNull { it.holdingId == holding.id }?.values
            val points = if (history == null || prices == null) emptyList()
                         else history.dates.zip(prices).mapNotNull { (date, price) -> price?.let { Point(date, it) } }
            if (points.size >= 2) {
                Spacer(Modifier.height(26.dp))
                Eyebrow("Price")
                Spacer(Modifier.height(8.dp))
                LineChart(points, range, { range = it }) { Format.number(it) }
            }

            Section("Position")
            if (holding.quantity != 0.0 && holding.price != null) {
                Fact("Quantity", Format.number(holding.quantity, 4))
                Fact("Price", "${Format.number(holding.price)} ${holding.priceCurrency}".trim())
            }
            Fact("Cost", Format.money(holding.cost))
            holding.priceDate?.let { Fact("Priced", day(it)) }
            if (holding.theme.isNotBlank()) Fact("Theme", holding.theme)
            holding.yieldPct?.takeIf { it > 0 }?.let { Fact("Yield", String.format("%.2f%%", it)) }
            holding.incomeMonthly?.let { Fact("Income a month", Format.money(it)) }
            holding.commitment?.let { Fact("Commitment", Format.money(it)) }
            holding.currencyRate?.takeIf { holding.currency != view.viewCurrency }?.let {
                Fact("${holding.currency} to ${view.viewCurrency}", Format.number(it, 4))
            }

            if (holding.lots.isNotEmpty()) {
                Section(if (holding.lots.size == 1) "1 lot" else "${holding.lots.size} lots")
                for (lot in holding.lots.sortedByDescending { it.purchaseDate ?: "" }) {
                    Line(
                        day(lot.purchaseDate).ifEmpty { "No date" },
                        listOf(if (lot.fee) "Fee or tax" else "", account(lot.account), lot.owner, lot.note).filter { it.isNotBlank() }.joinToString(" · "),
                        Format.money(lot.costBasis),
                        lot.quantity?.takeIf { it != 0.0 && it != 1.0 }?.let { Format.number(it, 4) } ?: "",
                    )
                }
            }
            if (holding.scheduled.isNotEmpty()) {
                Section("To come")
                for (lot in holding.scheduled.sortedBy { it.purchaseDate ?: "" }) {
                    Line(day(lot.purchaseDate), listOf(account(lot.account), lot.note).filter { it.isNotBlank() }.joinToString(" · "), Format.money(lot.costBasis), "")
                }
            }
            if (holding.distributions.isNotEmpty()) {
                Section("Payments received")
                for (paid in holding.distributions.sortedByDescending { it.date }) {
                    Line(day(paid.date), listOf(paid.kind, paid.note).filter { it.isNotBlank() }.joinToString(" · "), Format.money(paid.amount), "")
                }
            }
            Spacer(Modifier.height(30.dp))
        }
    }
}

@Composable
private fun Section(title: String) {
    Spacer(Modifier.height(28.dp))
    Eyebrow(title)
    Spacer(Modifier.height(8.dp))
    Hairline()
}

/** A name and its value on one line. */
@Composable
private fun Fact(label: String, value: String) {
    Row(Modifier.fillMaxWidth().padding(vertical = 11.dp), horizontalArrangement = Arrangement.SpaceBetween) {
        Text(label, color = Ink.muted, fontSize = 15.sp)
        Text(value, color = Ink.text, fontSize = 15.sp, textAlign = TextAlign.End, modifier = Modifier.padding(start = 16.dp))
    }
    Hairline()
}

/** A dated row: what and where on the left, the amount on the right. */
@Composable
private fun Line(title: String, detail: String, amount: String, under: String) {
    Row(Modifier.fillMaxWidth().padding(vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f).padding(end = 12.dp)) {
            Text(title, color = Ink.text, fontSize = 15.sp)
            if (detail.isNotEmpty()) Text(detail, color = Ink.muted, fontSize = 12.sp)
        }
        Column(horizontalAlignment = Alignment.End) {
            Text(amount, color = Ink.text, fontSize = 15.sp)
            if (under.isNotEmpty()) Text(under, color = Ink.muted, fontSize = 12.sp)
        }
    }
    Hairline()
}
