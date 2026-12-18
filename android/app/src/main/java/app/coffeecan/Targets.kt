// Target plans: what share of the assets each group should be, how far it
// has drifted, and what to buy or sell to be back on target.

package app.coffeecan

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.abs
import kotlinx.coroutines.launch
import uniffi.coffeecan.AllocationRow
import uniffi.coffeecan.PortfolioView
import uniffi.coffeecan.TargetGroup
import uniffi.coffeecan.TargetPlan
import uniffi.coffeecan.allocation
import uniffi.coffeecan.SalePick
import uniffi.coffeecan.SalePosition
import uniffi.coffeecan.allocationAfter
import uniffi.coffeecan.allocationTotalAfter
import uniffi.coffeecan.leastMove
import uniffi.coffeecan.proposeRebalance
import uniffi.coffeecan.rebalanceSale
import uniffi.coffeecan.salePositions
import uniffi.coffeecan.starterPlan

private var groupSerial = 0L

/** A group of a plan while it is being typed. */
private class GroupDraft(group: TargetGroup? = null) {
    val id = groupSerial++
    var name by mutableStateOf(group?.name ?: "")
    var target by mutableStateOf(group?.let { plain(it.targetPct) } ?: "")
    var band by mutableStateOf(group?.let { plain(it.bandPct) } ?: "20")
    var includes by mutableStateOf(group?.includes ?: emptyList())
}

private fun percent(text: String): Double? = parseNumber(text.replace("%", ""))
private fun pct(value: Double) = "${Format.open(value, 1)}%"

@Composable
fun Targets(model: AppModel, view: PortfolioView) {
    var chosen by remember { mutableStateOf(model.remembered("target_plan", "")) }
    // The plan being edited: its groups, its name, and the name it had (empty for a new one). None while only looking.
    val groups = remember { mutableStateListOf<GroupDraft>() }
    var editing by remember { mutableStateOf(false) }
    var name by remember { mutableStateOf("") }
    var original by remember { mutableStateOf("") }
    var saving by remember { mutableStateOf(false) }
    var problem by remember { mutableStateOf<String?>(null) }
    var open by remember { mutableStateOf(setOf<String>()) }
    var showingLeftOut by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val plan = view.plans.firstOrNull { it.name == chosen } ?: view.plans.firstOrNull()
    // Why a holding could not be left out of the plans. Putting one back is done from the holding itself.
    var fault by remember { mutableStateOf<String?>(null) }
    val leaveOut = { id: String, title: String ->
        fault = null
        scope.launch {
            runCatching { model.saveHolding(id, uniffi.coffeecan.HoldingChanges(notInvestable = true), emptyList(), emptyList(), emptyList()) }
                .onFailure { fault = "$title was not changed: ${it.message}" }
        }
        Unit
    }

    val begin = { from: TargetPlan, new: Boolean ->
        groups.clear()
        groups += from.groups.map { GroupDraft(it) }
        if (groups.isEmpty()) groups += GroupDraft()
        name = from.name
        original = if (new) "" else from.name
        problem = null
        editing = true
    }
    val write = { plans: List<TargetPlan>, then: String ->
        saving = true
        problem = null
        scope.launch {
            try {
                model.savePlans(plans)
                chosen = then
                model.remember("target_plan", then)
                editing = false
            } catch (error: Exception) {
                problem = words(error)
            }
            saving = false
        }
        Unit
    }

    if (editing) {
        // What a group can be made of: the asset types and subtypes in use, and any the plan already names.
        val labels = { kind: String ->
            val found = mutableListOf<String>()
            val add = { label: String -> if (label.isNotBlank() && found.none { it.equals(label, true) }) found += label.trim() }
            for (holding in view.holdings.filter { !it.debt }) add(if (kind == "type") holding.assetType else holding.subtype)
            for (group in groups) for (entry in group.includes) if (entry.startsWith("$kind:")) add(entry.drop(kind.length + 1))
            found.sortedBy { it.lowercase() }
        }
        val has = { group: GroupDraft, kind: String, label: String -> group.includes.any { it.equals("$kind:$label", true) } }
        // A type or subtype can be in one group only, so it leaves any other.
        val toggle = { into: GroupDraft, kind: String, label: String ->
            val entry = "$kind:$label"
            for (group in groups) {
                val had = group.includes.any { it.equals(entry, true) }
                group.includes = group.includes.filter { !it.equals(entry, true) } + if (group === into && !had) listOf(entry) else emptyList()
            }
        }
        val types = labels("type")
        val subtypes = labels("subtype")
        Column(verticalArrangement = Arrangement.spacedBy(20.dp)) {
            Field("Plan name", name, "By asset type, Growth and defensive") { name = it }
            for (group in groups.toList()) {
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Field("Group", group.name, "US stocks, Defensive") { group.name = it }
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.Bottom) {
                        Field("Target %", group.target, "25", Modifier.weight(1f), Typing.Number) { group.target = it }
                        Field("Band %", group.band, "20", Modifier.weight(1f), Typing.Number) { group.band = it }
                        QuietButton("Remove") { groups.remove(group) }
                    }
                    Chips { for (label in types) Chip(label, has(group, "type", label)) { toggle(group, "type", label) } }
                    if (subtypes.isNotEmpty()) Chips { for (label in subtypes) Chip(label, has(group, "subtype", label)) { toggle(group, "subtype", label) } }
                    val single = group.includes.filter { it.startsWith("holding:") }.map { it.drop(8) }
                    if (single.isNotEmpty()) Hint("Also these holdings, set in the spreadsheet: ${single.joinToString(", ")}.")
                    Hairline()
                }
            }
            Aside("Add a group", strong = false) { groups += GroupDraft() }
            val sum = groups.mapNotNull { percent(it.target) }.sum()
            Text("Targets add up to ${pct(sum)}", color = if (abs(sum - 100) < 0.05) Ink.muted else Ink.alert, fontSize = 13.sp)
            Hint("Pick what each group is made of: asset types on the first line, subtypes on the second. A holding goes to the group that names its subtype before one that names its type, so “US stocks” can sit beside a general “Stocks”. The band is how far a group may drift, as a percent of its target, before it is marked.")
            problem?.let { Text(it, color = Ink.alert, fontSize = 13.sp) }
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                PrimaryButton(if (saving) "Saving" else "Save plan", enabled = !saving) {
                    val title = name.trim()
                    val made = mutableListOf<TargetGroup>()
                    var wrong: String? = if (title.isEmpty()) "Give the plan a name." else null
                    for (group in groups) {
                        if (wrong != null) break
                        val label = group.name.trim()
                        val target = percent(group.target)
                        val band = percent(group.band.ifBlank { "20" })
                        wrong = when {
                            label.isEmpty() -> "Every group needs a name."
                            target == null || target < 0 -> "Enter the target of $label as a percent."
                            band == null || band < 0 -> "Enter the band of $label as a percent."
                            else -> null
                        }
                        if (wrong == null) made += TargetGroup(label, target!!, band!!, group.includes)
                    }
                    if (wrong != null) {
                        problem = wrong
                    } else {
                        val made_plan = TargetPlan(title, made)
                        val plans = if (original.isNotEmpty() && view.plans.any { it.name == original }) view.plans.map { if (it.name == original) made_plan else it }
                                    else view.plans + made_plan
                        write(plans, title)
                    }
                }
                QuietButton("Cancel") { if (!saving) editing = false }
                if (original.isNotEmpty()) QuietButton("Delete plan") { if (!saving) write(view.plans.filter { it.name != original }, "") }
            }
        }
        return
    }

    if (plan == null) {
        Note("A plan says what share of your assets each group should be, and how far it may drift before it is worth acting on. You can keep several: one by asset type, one for growth against defensive, and so on.")
        Spacer(Modifier.height(8.dp))
        Aside("Start a plan from what you hold") { begin(starterPlan(view, "By asset type"), true) }
        return
    }

    val result = remember(view, plan) { allocation(view, plan) }
    // While rebalancing: what is typed as the change to each group, by the group's name. A calculation only: nothing is saved.
    var proposed by remember(plan.name, Format.hidden) { mutableStateOf<Map<String, String>?>(null) }
    // And how much to sell of each position (a holding in an account), or with a "+" how much to add to it, as typed.
    // A group with any such amount changes by their sum.
    var picked by remember(plan.name, Format.hidden) { mutableStateOf(mapOf<String, String>()) }
    // The rate the gain on what is sold is taxed at, as typed: an estimate for planning. Kept between launches.
    var taxRate by remember { mutableStateOf(model.remembered("rebalance_tax_rate", "")) }
    val rate = (parseNumber(taxRate.replace("%", "")) ?: 0.0).coerceAtLeast(0.0)
    val typed = { amount: Double -> if (abs(amount) < 0.5) "" else (if (amount > 0) "+" else "") + plain(Math.rint(amount)) }
    val number = { text: String -> parseNumber(text.replace("−", "-")) }
    val positions = remember(view, result, proposed != null) { if (proposed == null) emptyList() else salePositions(view, result) }
    val key = { position: SalePosition -> listOf(position.group, position.holdingId, position.account).joinToString("\u001F") }
    // What is typed on a position: a purchase (positive) when it starts with "+", otherwise a sale (negative).
    val moved = { position: SalePosition ->
        val text = (picked[key(position)] ?: "").trim()
        val amount = abs(number(text) ?: 0.0)
        if (text.startsWith("+")) amount else -amount
    }
    val selling = { position: SalePosition -> (-moved(position)).coerceAtLeast(0.0) }
    val buying = { position: SalePosition -> moved(position).coerceAtLeast(0.0) }
    val hasPicks = { group: String -> positions.any { it.group == group && moved(it) != 0.0 } }
    // The change to a group: what is bought of its positions less what is sold of them when any has an amount, and
    // otherwise what is typed for the group.
    val change = { group: String ->
        if (hasPicks(group)) positions.filter { it.group == group }.sumOf { moved(it) } else number(proposed?.get(group) ?: "") ?: 0.0
    }
    // What a group sells and what it buys: they differ from its change when one position is sold to add to another.
    val turnover = { group: String ->
        if (hasPicks(group)) positions.filter { it.group == group }.let { own -> own.sumOf { selling(it) } to own.sumOf { buying(it) } }
        else change(group).let { (-it).coerceAtLeast(0.0) to it.coerceAtLeast(0.0) }
    }
    val propose = {
        val amounts = proposeRebalance(result)
        proposed = result.rows.map { it.group }.zip(amounts).associate { it.first to typed(it.second) }
        picked = emptyMap()
        // The groups to sell from open: which positions is the user's choice.
        open = open + result.rows.zip(amounts).filter { it.second < 0 }.map { it.first.group }
    }
    // Development: PRESET="rebalance=1;pick=Holding's name|Account=amount" opens on a rebalance with a sale typed.
    if (model.development && model.preset["rebalance"] == "1") {
        androidx.compose.runtime.LaunchedEffect(plan.name) { if (proposed == null) propose() }
        androidx.compose.runtime.LaunchedEffect(positions) {
            val asked = model.preset["pick"]?.split("=", limit = 2)?.takeIf { it.size == 2 }
            val at = asked?.let { pick -> positions.firstOrNull { "${it.name}|${it.account}" == pick[0] } }
            if (asked != null && at != null && picked.isEmpty()) picked = mapOf(key(at) to asked[1])
        }
    }
    val sold = remember(view, result, picked, rate, positions) {
        rebalanceSale(view, result, positions.filter { selling(it) > 0 }.map { SalePick(it.group, it.holdingId, it.account, selling(it)) }, rate)
    }
    // What the sales leave, after the tax on them, that the purchases have not used (positive), or what they ask for beyond it.
    val left = -result.rows.sumOf { change(it.group) } - sold.tax
    val afters = if (proposed == null) emptyList() else allocationAfter(result, result.rows.map { change(it.group) }, sold.tax)
    // What the plan holds once the tax on the sales has left it: the shares are of that.
    val total = if (proposed == null) result.total else allocationTotalAfter(result, sold.tax)
    // Under a figure the amounts typed have changed: what it is today. Nothing when it is the same.
    val was = { today: Double, now: Double -> if (proposed != null && abs(today - now) >= 0.5) "was ${Format.money(today)}" else "" }
    if (view.plans.size > 1) Chips { for (other in view.plans) Chip(other.name, other.name == plan.name) { chosen = other.name; model.remember("target_plan", other.name) } }
    Row(Modifier.offset(x = (-10).dp)) {
        if (proposed != null) {
            QuietButton("Done", strong = true) { proposed = null; picked = emptyMap() }
            QuietButton("Start again") { propose() }
        } else if (!Format.hidden && result.total > 0) {
            QuietButton("Rebalance", strong = true) { propose() }
        }
        if (!model.viewOnly) {
            QuietButton("Edit") { begin(plan, false) }
            QuietButton("New plan") { begin(starterPlan(view, ""), true) }
        }
    }
    Spacer(Modifier.height(8.dp))
    Row(Modifier.fillMaxWidth().padding(vertical = 4.dp), horizontalArrangement = Arrangement.SpaceBetween) {
        Eyebrow("Group")
        Eyebrow("Value · Drift")
    }
    Hairline()
    @Composable fun line(row: AllocationRow, label: String) {
        val shown = label in open
        // While rebalancing the value, the share and the drift are as they would be with the amounts typed.
        val after = afters.getOrNull(result.rows.indexOf(row)).takeIf { row.group.isNotEmpty() }
        val value = after?.value ?: row.value
        val actual = after?.actualPct ?: if (total > 0) row.value / total * 100 else row.actualPct
        val exact = if (after != null) after.driftPct else row.driftPct
        // As it is shown, to one decimal: a drift that rounds to nothing has no sign.
        val drift = exact?.let { Math.rint(it * 10) / 10 + 0.0 }
        val outside = after?.outside ?: row.outside
        // And what the group still needs to be inside its band.
        val still = if (after == null) 0.0 else leastMove(row.copy(value = value, rebalance = row.targetPct / 100 * total - value,
                                                                  actualPct = actual, driftPct = exact, outside = outside), total)
        val third = when {
            proposed != null -> if (still >= 1) "\nneeds ${if ((drift ?: 0.0) < 0) "+" else "−"}${Format.money(still)} to be in its band" else ""
            abs(row.rebalance) >= 0.5 -> "\n${if (row.rebalance > 0) "Buy" else "Sell"} ${Format.money(abs(row.rebalance))} to rebalance"
            else -> ""
        }
        fun words(drift: Double) = if (drift == 0.0) "0%" else "${if (drift > 0) "+" else "−"}${Format.open(abs(drift), 1)}%"
        // While rebalancing, the drift as it is today under the new one, in the colour it has: a group brought back
        // inside its band can then be told from one that never left it.
        val before = row.driftPct?.takeIf { after != null }?.let { Math.rint(it * 10) / 10 + 0.0 }?.takeIf { drift == null || words(it) != words(drift) }
        Entry((if (shown) "⌄  " else "›  ") + label,
              "${pct(actual)}${if (row.targetPct > 0) " of a target ${pct(row.targetPct)}" else ", no target"}" + third,
              Format.money(value),
              when {
                  drift != null -> words(drift)
                  row.value > 0.5 -> "no target"
                  else -> "–"
              },
              if (drift != null && outside) (if (drift >= 0) Ink.up else Ink.alert) else Ink.muted, strong = true, was = was(row.value, value),
              underWas = before?.let { "was ${words(it)}" } ?: "",
              underWasColor = if (before != null && row.outside) (if (before >= 0) Ink.up else Ink.alert) else Ink.muted) { open = if (shown) open - label else open + label }
        if (after != null) {
            Row(Modifier.fillMaxWidth().padding(start = 22.dp, bottom = 10.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                if (hasPicks(row.group)) {
                    // It changes by what is typed on its positions: their sum, which is changed there.
                    Text(typed(change(row.group)), color = Ink.text, fontSize = 16.sp, modifier = Modifier.padding(start = 12.dp, top = 12.dp, bottom = 12.dp))
                } else {
                    Field("", proposed?.get(row.group) ?: "", if (abs(row.rebalance) < 0.5) "0" else typed(row.rebalance), Modifier.width(170.dp), Typing.Number) {
                        proposed = proposed.orEmpty() + (row.group to it)
                    }
                    // Puts what is left to place into this group.
                    if (abs(left) >= 1) QuietButton("Fill") { proposed = proposed.orEmpty() + (row.group to typed(change(row.group) + left)) }
                }
            }
        }
        if (shown && after != null) {
            // While rebalancing a group opens to its positions, account by account: what to sell is chosen there.
            for (position in positions.filter { it.group == row.group }) {
                val lots = sold.lots.filter { it.group == position.group && it.holdingId == position.holdingId && it.account == position.account }
                val gain = lots.sumOf { it.gain }
                val over = selling(position) > position.value + 0.5
                val outcome = when {
                    over -> "more than it holds"
                    lots.isEmpty() -> ""
                    lots.any { it.cost == null } -> "cost not recorded"
                    else -> "${if (gain < 0) "loss" else "gain"} ${Format.money(abs(gain))}"
                }
                // What would be left of it.
                val remaining = (position.value - selling(position)).coerceAtLeast(0.0) + buying(position)
                Entry(position.name, position.account.ifEmpty { "No account" } + if (position.taxed) "" else " · not taxed", Format.money(remaining),
                      outcome, if (over) Ink.alert else Ink.muted, inset = true, was = was(position.value, remaining)) { model.holding = position.holdingId }
                Row(Modifier.padding(start = 22.dp, bottom = 8.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    Field("", picked[key(position)] ?: "", "Sell or +buy", Modifier.width(170.dp), Typing.Signed) { picked = picked + (key(position) to it) }
                    // Puts what is left to place into this position.
                    if (abs(left) >= 1) QuietButton("Fill") { picked = picked + (key(position) to typed(moved(position) + left)) }
                }
            }
        } else if (shown) for (holding in row.holdings) {
            val head = model.view.heading(holding.holdingId, holding.name)
            Entry(head.first, if (holding.partPct < 99.95) "${pct(holding.partPct)} of it counts here" else "", Format.money(holding.value),
                  if (result.total > 0) pct(holding.value / result.total * 100) else "", inset = true, lead = head.second) { model.holding = holding.holdingId }
            // What no group names can be left out of the plans from here.
            if (row.group.isEmpty() && !model.viewOnly) Row(Modifier.padding(start = 12.dp)) { QuietButton("Leave out of target plans") { leaveOut(holding.holdingId, holding.name) } }
        }
        Hairline()
    }
    for (row in result.rows) line(row, row.group)
    if (result.unassigned.value > 0.5 || result.unassigned.holdings.isNotEmpty()) line(result.unassigned, "In no group")
    Entry("Total", "Targets add up to ${pct(result.targetTotalPct)}", Format.money(total), strong = true, was = was(result.total, total))
    if (proposed != null) {
        if (abs(left) < 1) Text(if (rate > 0) "The sales pay for the purchases and the tax" else "The changes add up to zero", color = Ink.muted, fontSize = 13.sp, modifier = Modifier.padding(bottom = 10.dp))
        else Text("Left to place  ${Format.signedMoney(left)}", color = Ink.alert, fontSize = 13.sp, modifier = Modifier.padding(bottom = 10.dp))
    }
    Hairline()
    if (proposed != null) {
        val moves = result.rows.map { turnover(it.group) }
        val sales = moves.sumOf { it.first }
        val bought = moves.sumOf { it.second }
        // Sales typed for a group, with no position chosen: what they would gain is not known.
        val unchosen = (sales - sold.proceeds - sold.short).coerceAtLeast(0.0)
        @Composable fun amount(label: String, value: String) {
            Row(Modifier.fillMaxWidth().padding(vertical = 9.dp)) {
                Text(label, color = Ink.text, fontSize = 14.sp, modifier = Modifier.weight(1f).padding(end = 12.dp))
                Text(value, color = Ink.text, fontSize = 14.sp)
            }
        }
        Section("Sales and tax")
        amount("Sold", Format.money(sales))
        amount(if (sold.gain < 0) "Loss on what is sold" else "Gain on what is sold", Format.money(abs(sold.gain)))
        Row(Modifier.fillMaxWidth().padding(vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            Text("Your tax rate on gains, %", color = Ink.text, fontSize = 14.sp, modifier = Modifier.weight(1f).padding(end = 12.dp))
            Field("", taxRate, "0", Modifier.width(90.dp), Typing.Number) { taxRate = it; model.remember("rebalance_tax_rate", it) }
        }
        amount("Estimated tax", Format.money(sold.tax))
        amount("Left for purchases", Format.money(sales - sold.tax))
        amount("Bought", Format.money(bought))
        Hairline()
        Spacer(Modifier.height(8.dp))
        if (unchosen >= 1) Text("${Format.money(unchosen)} of the sales has no position chosen: no gain is counted for it. Open the group and enter how much to sell of each position.", color = Ink.alert, fontSize = 13.sp, lineHeight = 18.sp)
        if (sold.short >= 1) Text("${Format.money(sold.short)} is more than the positions it is typed on hold.", color = Ink.alert, fontSize = 13.sp, lineHeight = 18.sp)
        Note("An estimate for planning: one rate on the whole gain. Of a position you choose, the lots that cost the most for what they are worth are sold first. A lot with no cost recorded counts as all gain.")
    }
    Spacer(Modifier.height(8.dp))
    if (proposed != null) Note("A calculation only: nothing is saved or traded. Groups beyond their band are brought back just inside it, none past its target, and nothing is bought that the sales do not pay for. Groups inside their band are left alone. Which positions to sell is yours to choose: open a group and enter amounts there. The value, the share and the drift are as they would be with the amounts typed, and the total is less the estimated tax. An empty field of a group shows, in grey, what would bring it to target.")
    if (abs(result.targetTotalPct - 100) > 0.05) Note("The targets add up to ${pct(result.targetTotalPct)}, not 100%. Edit the plan to fix that.")
    fault?.let { Text(it, color = Ink.alert, fontSize = 13.sp) }
    if (result.unassigned.holdings.isNotEmpty()) Note("Some holdings are in no group. Edit the plan to give them one, or open “In no group” to leave them out of target plans.")
    Note("Drift is how far the actual share is from the target, as a percent of the target. Beyond the group's band it is coloured: green when over the target, red when under. To rebalance is what to buy or sell to be back on target.")
    Note("A property counts at what you own of it, its value less the mortgage on it.")
    if (result.unvalued.isNotEmpty()) Note("No value today, so counted nowhere: ${result.unvalued.joinToString(", ")}.")

    Section("Against your net worth")
    @Composable fun sum(label: String, amount: Double, strong: Boolean = false, signed: Boolean = true) {
        Row(Modifier.fillMaxWidth().padding(vertical = 9.dp)) {
            Text(label, color = Ink.text, fontSize = 14.sp, fontWeight = if (strong) FontWeight.Medium else FontWeight.Normal, modifier = Modifier.weight(1f).padding(end = 12.dp))
            Text(if (signed) Format.signedMoney(amount) else Format.money(amount), color = if (amount < 0) Ink.muted else Ink.text, fontSize = 14.sp,
                 fontWeight = if (strong) FontWeight.Medium else FontWeight.Normal)
        }
    }
    sum("In this plan", result.total, signed = false)
    if (abs(result.leftOut) > 0.5 || result.leftOutHoldings.isNotEmpty()) {
        Entry((if (showingLeftOut) "⌄  " else "›  ") + "Left out of target plans", figure = Format.signedMoney(result.leftOut)) { showingLeftOut = !showingLeftOut }
        if (showingLeftOut) for (holding in result.leftOutHoldings) Entry(holding.name, figure = Format.money(holding.value), inset = true) { model.holding = holding.holdingId }
    }
    if (result.debtsNotCounted > 0.5) sum("Debts not secured by anything", -result.debtsNotCounted)
    if (result.owedBeyondValue > 0.5) sum("Owed on property beyond what it is worth", -result.owedBeyondValue)
    Hairline()
    sum("Net worth", result.netWorth, strong = true, signed = false)
}
