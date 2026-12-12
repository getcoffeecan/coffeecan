// Narrowing a view to some of what it shows: by asset type, theme, account,
// owner or tax treatment. Nothing picked means everything; picking a label
// shows only that one, picking more adds them.

package app.coffeecan

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.coffeecan.Cut
import uniffi.coffeecan.HoldingView
import uniffi.coffeecan.PortfolioView
import uniffi.coffeecan.Position

/** A way a portfolio can be cut. */
enum class Dimension(val title: String, val cut: Cut, val unlabelled: String) {
    Type("Asset type", Cut.ASSET_TYPE, "No asset type"),
    Subtype("Subtype", Cut.SUBTYPE, "No subtype"),
    Theme("Theme", Cut.THEME, "No theme"),
    Account("Account", Cut.ACCOUNT, "Not in an account"),
    Owner("Owner", Cut.OWNER, "No owner set"),
    Tax("Tax", Cut.TAX, "Not in an account"),
    Holding("Holding", Cut.HOLDING, "Unnamed");

    companion object {
        /** The ones offered as the first cut. A holding is only a second cut. */
        val primary = listOf(Type, Subtype, Theme, Account, Owner, Tax)
        /** The ones that can be filtered on. */
        val filters = listOf(Type, Subtype, Theme, Account, Owner, Tax)
    }
}

/** One piece of a holding: what one owner has of it in one account. */
class Atom private constructor(val holdingId: String, val value: Double, said: Map<Dimension, String>) {
    private val labels: Map<Dimension, String> = said.mapValues { (dimension, label) -> label.trim().ifEmpty { dimension.unlabelled } }

    constructor(holding: HoldingView, position: Position?, value: Double) : this(holding.id, value, mapOf(
        Dimension.Type to holding.assetType, Dimension.Subtype to holding.subtype, Dimension.Theme to holding.theme,
        Dimension.Holding to holding.rowTitle, Dimension.Account to (position?.account ?: ""),
        Dimension.Owner to (position?.owner ?: ""), Dimension.Tax to (position?.taxTreatment ?: ""),
    ))

    /** A sold lot, for the labels it brings to a filter: it is worth nothing now. */
    constructor(lot: uniffi.coffeecan.ClosedLot) : this("", 0.0, mapOf(
        Dimension.Type to lot.assetType, Dimension.Subtype to lot.subtype, Dimension.Theme to lot.theme,
        Dimension.Holding to lot.name.ifEmpty { lot.holding }, Dimension.Account to lot.account,
        Dimension.Owner to lot.owner, Dimension.Tax to lot.taxTreatment,
    ))

    fun label(dimension: Dimension) = labels[dimension] ?: dimension.unlabelled

    companion object {
        /** Every asset in the view, in pieces. Debts are left out: a tile cannot be smaller than nothing. */
        fun assets(view: PortfolioView): List<Atom> = view.holdings.filter { !it.debt }.flatMap { holding ->
            val parts = view.positions.filter { it.holdingId == holding.id }
            if (parts.isEmpty()) listOfNotNull(holding.value?.takeIf { it > 0 }?.let { Atom(holding, null, it) })
            else parts.mapNotNull { part -> part.value?.takeIf { it > 0 }?.let { Atom(holding, part, it) } }
        }

        /** The labels each filter dimension has among these, sorted. */
        fun labels(atoms: List<Atom>): Map<Dimension, List<String>> =
            Dimension.filters.associateWith { dimension -> atoms.map { it.label(dimension) }.distinct().sorted() }

        /** The subtypes each asset type has among these. */
        fun subtypes(atoms: List<Atom>): Map<String, List<String>> =
            atoms.groupBy { it.label(Dimension.Type) }.mapValues { (_, own) -> own.map { it.label(Dimension.Subtype) }.distinct().sorted() }
    }
}

/** What a view is narrowed to: for each dimension, the labels picked. A dimension with none picked is not narrowed. */
data class Facets(val picked: Map<Dimension, Set<String>> = emptyMap()) {
    val isEmpty get() = picked.values.all { it.isEmpty() }
    fun picked(dimension: Dimension) = picked[dimension] ?: emptySet()

    /** Whether something with these labels is shown. */
    fun shows(atom: Atom) = picked.all { (dimension, labels) -> labels.isEmpty() || atom.label(dimension) in labels }

    /** Picks a label, or lets go of it. A pick of every label narrows nothing, so it is forgotten. */
    fun toggle(dimension: Dimension, label: String, known: List<String>): Facets {
        val labels = picked(dimension).let { if (label in it) it - label else it + label }.intersect(known.toSet())
        return Facets(picked + (dimension to if (labels.size == known.size) emptySet() else labels))
    }

    /**
     * Picks a label or lets go of it, an asset type taking its subtypes with it (Isaac, 2026-12-08): a type picked picks
     * its subtypes, a type let go of lets go of them, and a subtype let go of leaves its type picked, so that "Stocks"
     * less one subtype is one tap. A type whose last subtype goes, goes too.
     */
    fun pick(dimension: Dimension, label: String, labels: Map<Dimension, List<String>>, subtypes: Map<String, List<String>>): Facets {
        val now = toggle(dimension, label, labels[dimension] ?: emptyList())
        if (subtypes.isEmpty()) return now
        var types = now.picked(Dimension.Type)
        var subs = now.picked(Dimension.Subtype)
        if (dimension == Dimension.Type) {
            val own = (subtypes[label] ?: emptyList()).toSet()
            // Not what another picked type has under the same name.
            subs = if (label in types) subs + own else subs - (own - types.flatMap { subtypes[it] ?: emptyList() }.toSet())
            val known = labels[Dimension.Subtype] ?: emptyList()
            if (subs.size == known.size) subs = emptySet()
        } else if (dimension == Dimension.Subtype && label !in subs) {
            types = types.filter { type -> (subtypes[type] ?: emptyList()).let { own -> label !in own || own.any { it in subs } } }.toSet()
        }
        return Facets(now.picked + (Dimension.Type to types) + (Dimension.Subtype to subs))
    }

    /** Whether an asset type is picked with some of its subtypes left out. */
    fun partly(type: String, subtypes: Map<String, List<String>>): Boolean {
        val subs = picked(Dimension.Subtype)
        return type in picked(Dimension.Type) && subs.isNotEmpty() && !(subtypes[type] ?: emptyList()).all { it in subs }
    }

    /** Lets go of everything picked of a kind; the asset types take their subtypes with them. */
    fun clear(dimension: Dimension, subtypes: Map<String, List<String>>): Facets =
        if (dimension != Dimension.Type) clear(dimension)
        else Facets(picked + (Dimension.Type to emptySet()) +
            (Dimension.Subtype to picked(Dimension.Subtype) - picked(Dimension.Type).flatMap { subtypes[it] ?: emptyList() }.toSet()))

    fun clear(dimension: Dimension) = Facets(picked + (dimension to emptySet()))

    /**
     * Asset types and subtypes picked together, as one choice. A subtype picked narrows its own asset type where that is
     * picked too ("Stocks" and "US stocks": the US stocks), and adds to the others ("Stocks" and "T-bills": every stock,
     * and the T-bills). Without this the two would shut each other out. `subtypes` says which subtypes each asset type has.
     */
    fun together(subtypes: Map<String, List<String>>): Facets {
        val types = picked(Dimension.Type)
        val subs = picked(Dimension.Subtype)
        if (types.isEmpty() || subs.isEmpty()) return this
        val allowedTypes = types.toMutableSet()
        val allowedSubs = subs.toMutableSet()
        // A subtype's name under a picked type is that type's: it brings in no other type that has the name too.
        val claimed = types.flatMap { subtypes[it] ?: emptyList() }.toSet()
        for ((type, own) in subtypes) {
            if (type in types) { if (own.none { it in subs }) allowedSubs += own }
            else if (own.any { it in subs && it !in claimed }) allowedTypes += type
        }
        return Facets(picked + (Dimension.Type to allowedTypes) + (Dimension.Subtype to allowedSubs))
    }

    /** The labels left out, for a calculation that is told what to hide. */
    fun hidden(labels: Map<Dimension, List<String>>): List<uniffi.coffeecan.HiddenLabel> =
        picked.filter { it.value.isNotEmpty() }.flatMap { (dimension, chosen) ->
            ((labels[dimension] ?: emptyList()) - chosen).map { uniffi.coffeecan.HiddenLabel(dimension.cut, if (it == dimension.unlabelled) "" else it) }
        }
}

/** The filter of a view: one quiet line saying what it is narrowed to, which opens to a row of labels for each dimension. */
@Composable
fun FacetFilter(labels: Map<Dimension, List<String>>, facets: Facets, among: List<Dimension> = Dimension.filters,
                subtypes: Map<String, List<String>> = emptyMap(), change: (Facets) -> Unit) {
    var open by remember { mutableStateOf(false) }
    // The labels to pick from: all of them, whatever else is picked (Isaac, 2026-12-08: a subtype of another type is to
    // be picked beside a type).
    fun offered(facets: Facets): Map<Dimension, List<String>> = labels
    val offered = offered(facets)
    // Only a dimension with more than one label is worth narrowing.
    val dimensions = among.filter { (offered[it]?.size ?: 0) > 1 || facets.picked(it).isNotEmpty() }
    if (dimensions.isEmpty()) return
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Column(Modifier.offset(x = (-10).dp)) {
            Chips {
                QuietButton((if (facets.isEmpty) "Filter" else "Filtered") + if (open) "  ⌃" else "  ⌄", strong = !facets.isEmpty) { open = !open }
                // What it is narrowed to stays in sight when the rows are closed.
                for (dimension in dimensions.filter { facets.picked(it).isNotEmpty() }) {
                    Text("${if (dimension == Dimension.Tax) "Tax treatment" else dimension.title}: ${facets.picked(dimension).sorted().joinToString(", ")}  ×",
                         color = Ink.text, fontSize = 12.sp, fontWeight = FontWeight.Medium, maxLines = 1,
                         modifier = Modifier.padding(top = 4.dp).clip(RoundedCornerShape(50)).background(Ink.surface).clickable { change(facets.clear(dimension, subtypes)) }
                             .padding(horizontal = 10.dp, vertical = 6.dp))
                }
                if (!facets.isEmpty) QuietButton("Show everything") { change(Facets()) }
            }
        }
        if (open) {
            for (dimension in dimensions) {
                Column(verticalArrangement = Arrangement.spacedBy(7.dp)) {
                    Eyebrow(if (dimension == Dimension.Tax) "Tax treatment" else dimension.title)
                    Chips {
                        // Filled while the dimension is not narrowed.
                        Chip("All", facets.picked(dimension).isEmpty()) { change(facets.clear(dimension, subtypes)) }
                        for (label in offered[dimension] ?: emptyList()) {
                            Chip(label, label in facets.picked(dimension), partial = dimension == Dimension.Type && facets.partly(label, subtypes)) {
                                change(facets.pick(dimension, label, offered, subtypes))
                            }
                        }
                    }
                }
            }
        }
    }
}
