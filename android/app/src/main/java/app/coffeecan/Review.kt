// What needs a look: payments to record, hand-typed figures to check,
// maturities, and details worth completing. To read for now: recording and
// confirming come with editing.

package app.coffeecan

import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import java.time.YearMonth
import uniffi.coffeecan.ExpectedPayment
import uniffi.coffeecan.PortfolioView
import uniffi.coffeecan.expectedPayments
import uniffi.coffeecan.review

/** The payments that were due and are not recorded, over the last three months. */
private fun due(view: PortfolioView, since: String): List<ExpectedPayment> = expectedPayments(view, since)

/** How many things Review has to show, for the menu. */
fun dueCount(view: PortfolioView, since: String): Int = review(view).due.toInt() + due(view, since).size

private fun kindName(kind: String) = when (kind) {
    "rent" -> "Rent"
    "interest" -> "Interest"
    else -> "Dividend"
}

@Composable
fun ReviewPage(model: AppModel, view: PortfolioView) {
    val found = remember(view) { review(view) }
    val payments = remember(view) { due(view, model.promptsSince) }
    val count = found.due.toInt() + payments.size
    fun amount(value: Double?, currency: String) = if (value == null) "" else "${Format.number(value)} $currency".trim()

    Screen(model, "Review") {
        Row(verticalAlignment = Alignment.Bottom) {
            Text("$count", color = Ink.text, fontSize = 46.sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-1.6).sp)
            Text(if (count == 1) "thing to look at" else "things to look at", color = Ink.muted, fontSize = 16.sp, fontWeight = FontWeight.Medium,
                 modifier = Modifier.padding(start = 12.dp, bottom = 9.dp))
        }
        Note("Prices from the market look after themselves. What you type by hand comes back here when it has not been updated for a while. Recording and confirming from this page is on its way to Android; for now a tap opens the holding.")

        if (payments.isNotEmpty()) {
            Section("Payments to record")
            for (payment in payments) {
                val month = runCatching { YearMonth.parse(payment.month).month.name.lowercase().replaceFirstChar { it.uppercase() } }.getOrDefault(payment.month)
                val what = "${kindName(payment.kind)} due in $month"
                Entry(payment.name, if (payment.account.isEmpty()) what else "${payment.account}  ·  $what", amount(payment.amount, payment.currency),
                      day(payment.date)) { model.holding = payment.holdingId }
                Hairline()
            }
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
