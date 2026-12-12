// What needs a look: payments to record, hand-typed figures to check,
// maturities, and details worth completing. A payment is recorded here and
// a figure confirmed; typing a new figure comes with the editor.

package app.coffeecan

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.material.icons.filled.CheckCircle
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.clickable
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
    // In the sample what was ticked or typed leaves the list, and nothing is written.
    val gone = model.sampleDone
    val read = remember(view) { review(view) }
    val found = if (gone.isEmpty()) read else read.copy(
        stale = read.stale.filter { it.holdingId !in gone },
        unconfirmed = read.unconfirmed.filter { "confirm|${it.holdingId}|${it.date}" !in gone })
    val payments = remember(view, model.skippedPayments, model.paymentPrompts, gone) { due(view, model).filter { paymentKey(it) !in gone } }
    val count = found.maturing.size + found.stale.size + found.upcoming.size + found.unconfirmed.size + payments.size
    val introSeen = remember { model.introSeen("review") }
    fun amount(value: Double?, currency: String) = if (value == null) "" else "${Format.number(value)} $currency".trim()

    Screen(model, "Review") {
        if (count == 0) {
            // Nothing to do is said as on the Mac: a tick and "All up to date", not a nought.
            Row(verticalAlignment = Alignment.CenterVertically) {
                androidx.compose.material3.Icon(androidx.compose.material.icons.Icons.Filled.CheckCircle, null, tint = Ink.up, modifier = Modifier.size(44.dp))
                Column(Modifier.padding(start = 12.dp)) {
                    Text("All up to date", color = Ink.text, fontSize = 28.sp, fontFamily = Display, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.5).sp)
                    Text("Nothing needs a look.", color = Ink.faint, fontSize = 13.sp)
                }
            }
            Spacer(Modifier.height(6.dp))
        } else Row(verticalAlignment = Alignment.Bottom) {
            Text("$count", color = Ink.text, fontSize = 46.sp, fontFamily = Display, fontWeight = FontWeight.SemiBold, letterSpacing = (-1.6).sp)
            Text(if (count == 1) "thing to look at" else "things to look at", color = Ink.muted, fontSize = 16.sp, fontWeight = FontWeight.Medium,
                 modifier = Modifier.padding(start = 12.dp, bottom = 9.dp))
        }
        // The paragraph teaches the page: it shows until it has been seen once, and whenever there is nothing to do.
        Note(if (model.sample) "Sample data: try it. What you tick or type here is not kept."
             else if (count == 0 || !introSeen) "Prices from the market look after themselves. What you type by hand comes back here when it has not been updated for a while. Type the new figure, or say there is no change."
             else "Update what you entered by hand, or mark it unchanged.")

        if (payments.isNotEmpty()) {
            Spacer(Modifier.height(28.dp))
            Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                Eyebrow("Payments to record", Modifier.weight(1f))
                if (!model.sample) Text("Turn these off", color = Ink.faint, fontSize = 12.sp, modifier = Modifier.clickable { model.setPrompts(false) }.padding(vertical = 4.dp))
            }
            Spacer(Modifier.height(4.dp))
            Hairline()
            for (payment in payments) PaymentLine(model, payment)
        }
        if (found.unconfirmed.isNotEmpty()) {
            Section("Payments to confirm")
            for (item in found.unconfirmed) ConfirmLine(model, item)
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
            if (found.stale.size > 1) {
                Aside(if ("all" in model.busy) "Saving" else "No change to any", strong = false) { if ("all" !in model.busy) model.markReviewed(found.stale.map { it.holdingId }) }
            }
            for (item in found.stale) StaleLine(model, item)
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
                    "no_maturity" -> "A bond or deposit with no day of maturity: open it and choose what it is"
                    else -> "No income entered: add a yield or mark it as paying none"
                })
                for (holding in gap.holdings) Entry(holding.name) { model.holding = holding.holdingId }
                Hairline()
            }
        }
        if (count == 0 && found.gaps.isEmpty() && found.upcoming.isEmpty()) Note("Nothing needs a look.")
        if (!model.paymentPrompts) Note("Payment prompts are off. You can turn them back on in Settings, under Review.")
    }
}

/** A payment that was due: what arrived, and when. */
@Composable
private fun PaymentLine(model: AppModel, payment: ExpectedPayment) {
    val key = paymentKey(payment)
    val working = key in model.busy
    var amount by remember(key) { mutableStateOf(Format.plain(payment.amount)) }
    var date by remember(key) { mutableStateOf(Dates.show(payment.date)) }
    val month = runCatching { YearMonth.parse(payment.month).month.name.lowercase().replaceFirstChar { it.uppercase() } }.getOrDefault(payment.month)
    val what = "${kindName(payment.kind)} due in $month"
    val paid = amount.replace(",", "").trim().toDoubleOrNull()
    val on = Dates.parse(date)
    Entry(payment.name, if (payment.account.isEmpty()) "$what. How much arrived?" else "${payment.account}  ·  $what", payment.currency)
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Box(Modifier.width(110.dp)) { Field("", amount, Format.plain(payment.amount), typing = Typing.Number) { amount = it } }
        Box(Modifier.width(164.dp)) { Field("", date, Dates.show(payment.date), typing = Typing.Date) { date = it } }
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

/** A hand-typed figure to look at: a new one can be typed over it, or it can be left as it is. */
@Composable
private fun StaleLine(model: AppModel, item: uniffi.coffeecan.ReviewItem) {
    val working = item.holdingId in model.busy || "all" in model.busy
    val current = item.typed
    var typed by remember(item.holdingId, current) { mutableStateOf(current?.let(::plain) ?: "") }
    val entered = parseNumber(typed)
    val changed = entered != null && entered != current
    val what = if (item.kind == "balance") (if (item.debt) "Balance owed" else "Balance") else "Value"
    val age = item.days?.let { "not updated in $it days" } ?: "not checked since it was entered"
    Entry(item.name, "$what $age", if (current == null || model.hideBalances) "${Format.money(item.value)} ${item.currency}" else item.currency)
    if (current != null && !model.hideBalances) Box(Modifier.width(190.dp)) { Field("", typed, plain(current), typing = Typing.Number) { typed = it } }
    Row(Modifier.padding(top = 2.dp, bottom = 6.dp).offset(x = (-10).dp)) {
        if (changed) QuietButton(if (working) "Saving" else "Update", strong = true) { if (!working && entered != null && entered >= 0) model.updateValue(item.holdingId, entered) }
        else QuietButton(if (working) "Saving" else "No change", strong = true) { if (!working) model.markReviewed(item.holdingId) }
        QuietButton("Open") { model.holding = item.holdingId }
    }
    Hairline()
}

/** A scheduled payment whose day has come: what was paid, and when. */
@Composable
private fun ConfirmLine(model: AppModel, payment: uniffi.coffeecan.UpcomingPayment) {
    val key = "confirm|${payment.holdingId}|${payment.date}"
    val working = key in model.busy
    var amount by remember(key) { mutableStateOf(payment.amount?.let(::plain) ?: "") }
    var date by remember(key) { mutableStateOf(Dates.show(payment.date)) }
    val paid = parseNumber(amount)?.takeIf { it > 0 }
    val on = Dates.normal(date)
    Entry(payment.name, "${if (payment.kind == "call") "Capital call" else "Instalment"} planned for ${Dates.show(payment.date)}. What was paid, and when?", payment.currency)
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        if (!model.hideBalances) Box(Modifier.width(130.dp)) { Field("", amount, payment.amount?.let(::plain) ?: "", typing = Typing.Number) { amount = it } }
        Box(Modifier.width(164.dp)) { Field("", date, Dates.show(payment.date), typing = Typing.Date) { date = it } }
    }
    Row(Modifier.padding(top = 2.dp, bottom = 6.dp).offset(x = (-10).dp)) {
        QuietButton(if (working) "Saving" else "Confirm", strong = paid != null && on != null) { if (!working && paid != null && on != null) model.confirmPayment(payment, paid, on) }
        QuietButton("Open") { model.holding = payment.holdingId }
    }
    Hairline()
}
