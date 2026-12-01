// What needs a look: payments to record, hand-typed figures to check,
// maturities, and details worth completing. A payment is recorded here and
// a figure confirmed; typing a new figure comes with the editor.

package app.coffeecan

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.time.LocalDate
import java.time.YearMonth
import uniffi.coffeecan.ExpectedPayment
import uniffi.coffeecan.PortfolioView
import uniffi.coffeecan.expectedPayments
import uniffi.coffeecan.review

/** The payments that were due and are not recorded, over the last three months. */
private fun due(view: PortfolioView, model: AppModel): List<ExpectedPayment> =
    if (!model.paymentPrompts) emptyList() else expectedPayments(view, model.promptsSince).filter {
        paymentKey(it) !in model.skippedPayments && "${it.holdingId}|${it.month}" !in model.skippedPayments
    }

/** How many things Review has to show, for the menu. */
fun dueCount(view: PortfolioView, model: AppModel): Int = review(view).due.toInt() + due(view, model).size

private fun kindName(kind: String) = when (kind) {
    "rent" -> "Rent"
    "interest" -> "Interest"
    else -> "Dividend"
}

@Composable
fun ReviewPage(model: AppModel, view: PortfolioView) {
    val found = remember(view) { review(view) }
    val payments = remember(view, model.skippedPayments, model.paymentPrompts) { due(view, model) }
    val count = found.due.toInt() + payments.size
    fun amount(value: Double?, currency: String) = if (value == null) "" else "${Format.number(value)} $currency".trim()

    Screen(model, "Review") {
        Row(verticalAlignment = Alignment.Bottom) {
            Text("$count", color = Ink.text, fontSize = 46.sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-1.6).sp)
            Text(if (count == 1) "thing to look at" else "things to look at", color = Ink.muted, fontSize = 16.sp, fontWeight = FontWeight.Medium,
                 modifier = Modifier.padding(start = 12.dp, bottom = 9.dp))
        }
        Note("Prices from the market look after themselves. What you type by hand comes back here when it has not been updated for a while. Say there is no change, or open the holding to see it.")

        if (payments.isNotEmpty()) {
            Section("Payments to record")
            for (payment in payments) PaymentLine(model, payment)
        }
        if (found.unconfirmed.isNotEmpty()) {
            Section("Scheduled payments to confirm")
            for (item in found.unconfirmed) {
                Entry(item.name, listOf(item.owner, "due ${day(item.date)}").filter { it.isNotBlank() }.joinToString("  ·  "),
                      amount(item.amount, item.currency)) { model.holding = item.holdingId }
                Hairline()
            }
        }
        if (found.maturing.isNotEmpty()) {
            Section("Maturing")
            for (item in found.maturing) {
                val days = item.days ?: 0
                Entry(item.name, if (item.kind == "matured") "Matured ${day(item.date)}" else "Matures ${day(item.date)}, in $days day${if (days == 1L) "" else "s"}",
                      Format.money(item.value)) { model.holding = item.holdingId }
                Hairline()
            }
        }
        if (found.stale.isNotEmpty()) {
            Section("Balances and values to check")
            for (item in found.stale) {
                val what = if (item.kind == "balance") (if (item.debt) "Balance owed" else "Balance") else "Value"
                val age = item.days?.let { "not updated in $it days" } ?: "not checked since it was entered"
                Entry(item.name, "$what $age", amount(item.typed ?: item.value, item.currency)) { model.holding = item.holdingId }
                Row(Modifier.padding(start = 0.dp, bottom = 6.dp).offset(x = (-10).dp)) {
                    val working = item.holdingId in model.busy
                    QuietButton(if (working) "Saving" else "No change", strong = true) { if (!working) model.markReviewed(item.holdingId) }
                    QuietButton("Open") { model.holding = item.holdingId }
                }
                Hairline()
            }
        }
        if (found.upcoming.isNotEmpty()) {
            Section("Coming up")
            for (item in found.upcoming) {
                Entry(item.name, listOf(item.owner, "${day(item.date)}, in ${item.days} day${if (item.days == 1L) "" else "s"}").filter { it.isNotBlank() }.joinToString("  ·  "),
                      amount(item.amount, item.currency)) { model.holding = item.holdingId }
                Hairline()
            }
        }
        if (found.gaps.isNotEmpty()) {
            Section("Worth completing")
            for (gap in found.gaps) {
                Note(when (gap.kind) {
                    "no_price" -> "No price today, so not counted anywhere"
                    "no_cost_or_date" -> "A purchase with no cost or no date, so left out of the returns"
                    else -> "No income entered: add a yield or mark it as paying none"
                })
                for (holding in gap.holdings) Entry(holding.name) { model.holding = holding.holdingId }
                Hairline()
            }
        }
        if (count == 0 && found.gaps.isEmpty() && found.upcoming.isEmpty()) Note("Nothing needs a look.")
    }
}

/** A payment that was due: what arrived, and when. */
@Composable
private fun PaymentLine(model: AppModel, payment: ExpectedPayment) {
    val key = paymentKey(payment)
    val working = key in model.busy
    var amount by remember(key) { mutableStateOf(Format.plain(payment.amount)) }
    var date by remember(key) { mutableStateOf(payment.date) }
    val month = runCatching { YearMonth.parse(payment.month).month.name.lowercase().replaceFirstChar { it.uppercase() } }.getOrDefault(payment.month)
    val what = "${kindName(payment.kind)} due in $month"
    val paid = amount.replace(",", "").trim().toDoubleOrNull()
    val on = runCatching { LocalDate.parse(date.trim()) }.getOrNull()
    Entry(payment.name, if (payment.account.isEmpty()) "$what. How much arrived?" else "${payment.account}  ·  $what", payment.currency)
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Box(Modifier.width(110.dp)) { Field("", amount, Format.plain(payment.amount)) { amount = it } }
        Box(Modifier.width(132.dp)) { Field("", date, "YYYY-MM-DD") { date = it } }
    }
    Row(Modifier.padding(top = 2.dp, bottom = 6.dp).offset(x = (-10).dp)) {
        QuietButton(if (working) "Saving" else "Record", strong = paid != null && on != null) {
            if (!working && paid != null && on != null) model.recordPayment(payment, paid, on.toString())
        }
        QuietButton("Dismiss") { if (!working) model.skipPayment(payment) }
        QuietButton("Open") { model.holding = payment.holdingId }
    }
    Hairline()
}
