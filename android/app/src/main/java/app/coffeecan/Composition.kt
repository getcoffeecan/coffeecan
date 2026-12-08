// What the assets are made of: a treemap and a table of value and share, cut
// one way and then, if wanted, another, and narrowed by a filter. Debts are
// not in it. The Targets tab sets the same assets against a plan.

package app.coffeecan

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.coffeecan.PortfolioView

/** A part of what is shown, and the parts it is cut into in turn. */
private class Slice(val name: String, val value: Double, val share: Double, val hue: Color, val strength: Float, val children: List<Slice> = emptyList())

private data class Rect(val x: Float, val y: Float, val w: Float, val h: Float)

/** Splits the values in two halves of about equal size, and the box with them, over and over. Largest first. */
private fun layout(values: List<Double>, box: Rect): List<Rect> {
    if (values.isEmpty()) return emptyList()
    if (values.size == 1) return listOf(box)
    val total = values.sum()
    var first = 0
    var sum = 0.0
    while (first < values.size - 1 && sum + values[first] / 2 < total / 2) sum += values[first++]
    first = first.coerceAtLeast(1)
    val share = (values.take(first).sum() / total).toFloat()
    return if (box.w >= box.h) layout(values.take(first), Rect(box.x, box.y, box.w * share, box.h)) +
               layout(values.drop(first), Rect(box.x + box.w * share, box.y, box.w * (1 - share), box.h))
           else layout(values.take(first), Rect(box.x, box.y, box.w, box.h * share)) +
               layout(values.drop(first), Rect(box.x, box.y + box.h * share, box.w, box.h * (1 - share)))
}

private fun groups(atoms: List<Atom>, by: Dimension): List<Triple<String, List<Atom>, Double>> =
    atoms.groupBy { it.label(by) }.map { Triple(it.key, it.value, it.value.sumOf { atom -> atom.value }) }
        .sortedWith(compareByDescending<Triple<String, List<Atom>, Double>> { it.third }.thenBy { it.first })

private fun slices(atoms: List<Atom>, first: Dimension, second: Dimension?): List<Slice> {
    val total = atoms.sumOf { it.value }
    if (total <= 0) return emptyList()
    return groups(atoms, first).mapIndexed { index, (name, members, value) ->
        val hue = Hues.getOrElse(index) { OtherHue }
        val parts = if (second == null) emptyList() else groups(members, second)
        Slice(name, value, value / total, hue, 0.34f, parts.mapIndexed { place, part ->
            // Larger parts are filled more strongly, so neighbours differ.
            val step = if (parts.size > 1) place.toFloat() / (parts.size - 1) else 0f
            Slice(part.first, part.third, part.third / total, hue, 0.46f - 0.30f * step)
        })
    }
}

private fun share(part: Double) = String.format("%.1f%%", part * 100)

@Composable
fun CompositionPage(model: AppModel, view: PortfolioView) {
    var tab by remember { mutableStateOf(model.remembered("composition_tab", "Breakdown")) }
    Screen(model, "Allocation") {
        Row(Modifier.offset(x = (-11).dp)) {
            for (name in listOf("Breakdown", "Targets")) Pill(name, tab == name) { tab = name; model.remember("composition_tab", name) }
        }
        Spacer(Modifier.height(10.dp))
        if (tab == "Targets") Targets(model, view) else Breakdown(model, view)
    }
}

@Composable
private fun Breakdown(model: AppModel, view: PortfolioView) {
    var by by remember { mutableStateOf(Dimension.primary.firstOrNull { it.title == model.remembered("composition_by", "Asset type") } ?: Dimension.Type) }
    var then by remember { mutableStateOf(Dimension.entries.firstOrNull { it.title == model.remembered("composition_then", "") }) }
    var facets by remember { mutableStateOf(Facets()) }
    var open by remember { mutableStateOf(setOf<String>()) }
    // Everything is counted at what is owned of it: a property less the mortgage on it.
    val everything = remember(view) { Atom.assets(uniffi.coffeecan.atEquity(view)) }
    val loose = remember(view) { uniffi.coffeecan.unsecuredDebts(view) }
    val secured = view.debts - loose
    val labels = remember(everything) { Atom.labels(everything) }
    val subtypes = remember(everything) { Atom.subtypes(everything) }
    val shown = remember(everything, facets) { everything.filter(facets.together(Atom.subtypes(everything))::shows) }
    val second = then?.takeIf { it != by }
    val found = remember(shown, by, second) { slices(shown, by, second) }
    val total = found.sumOf { it.value }
    val wash = if (Appearance.dark) 1.3f else 1f

    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), verticalAlignment = Alignment.CenterVertically) {
        Text("By", color = Ink.faint, fontSize = 14.sp, modifier = Modifier.width(44.dp))
        for (each in Dimension.primary) Pill(each.title, each == by) { by = each; open = setOf(); model.remember("composition_by", each.title) }
    }
    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), verticalAlignment = Alignment.CenterVertically) {
        Text("Then", color = Ink.faint, fontSize = 14.sp, modifier = Modifier.width(44.dp))
        Pill("None", second == null) { then = null; model.remember("composition_then", "") }
        for (each in Dimension.entries.filter { it != by }) Pill(each.title, each == second) { then = each; model.remember("composition_then", each.title) }
    }
    Spacer(Modifier.height(6.dp))
    FacetFilter(labels, facets, subtypes = subtypes) { facets = it }
    Spacer(Modifier.height(16.dp))
    Row(verticalAlignment = Alignment.Bottom) {
        // With debt taken off what it is secured by, and no other debt, the whole is the net worth.
        Text(if (secured <= 0.5) "Assets" else if (loose <= 0.5 && facets.isEmpty) "Net worth" else "Assets less debt on them",
             color = Ink.text, fontSize = 16.sp, fontWeight = FontWeight.Medium)
        Text("${Format.money(total)} ${view.viewCurrency}", color = Ink.text, fontSize = 16.sp, modifier = Modifier.padding(start = 12.dp))
    }
    Spacer(Modifier.height(10.dp))
    if (found.isEmpty()) {
        Note("Nothing with a value to show.")
        return
    }
    BoxWithConstraints(Modifier.fillMaxWidth().height(380.dp)) {
        val ground = Ink.background
        @Composable fun tile(slice: Slice, rect: Rect) {
            Box(Modifier.offset(rect.x.dp, rect.y.dp).size(rect.w.dp, rect.h.dp).padding(1.dp).clip(RoundedCornerShape(4.dp))
                    .background(ground).background(slice.hue.copy(alpha = (slice.strength * wash).coerceAtMost(0.7f)))) {
                if (rect.w >= 58 && rect.h >= 26) {
                    Column(Modifier.padding(horizontal = 7.dp, vertical = 5.dp)) {
                        Text(slice.name, color = Ink.text, fontSize = 12.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        if (rect.h >= 46) {
                            Text(if (rect.w >= 132) "${Format.money(slice.value)}  ·  ${share(slice.share)}" else share(slice.share),
                                 color = Ink.text.copy(alpha = 0.7f), fontSize = 11.sp, maxLines = 1)
                        }
                    }
                }
            }
        }
        val rects = layout(found.map { it.value }, Rect(0f, 0f, maxWidth.value, 380f))
        found.forEachIndexed { index, slice ->
            val rect = rects[index]
            if (slice.children.isEmpty()) {
                tile(slice, rect)
            } else {
                // A slice cut a second time: its name on top, its parts beneath.
                val titled = rect.h >= 80 && rect.w >= 100
                val body = if (titled) Rect(rect.x, rect.y + 22, rect.w, rect.h - 22) else rect
                if (titled) {
                    Row(Modifier.offset(rect.x.dp, rect.y.dp).size(rect.w.dp, 22.dp).padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
                        Text(slice.name, color = Ink.text, fontSize = 12.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis,
                             modifier = Modifier.weight(1f, fill = false))
                        Text(share(slice.share), color = Ink.muted, fontSize = 11.sp, maxLines = 1, modifier = Modifier.padding(start = 6.dp))
                    }
                }
                val parts = layout(slice.children.map { it.value }, body)
                slice.children.forEachIndexed { place, child -> tile(child, parts[place]) }
            }
        }
    }
    Spacer(Modifier.height(22.dp))
    Row(Modifier.fillMaxWidth().padding(vertical = 4.dp)) {
        Eyebrow(by.title, Modifier.weight(1f))
        Eyebrow("Value")
        Eyebrow("Share", Modifier.width(64.dp).padding(start = 12.dp))
    }
    Hairline()
    @Composable fun line(slice: Slice, child: Boolean, toggle: (() -> Unit)?) {
        Row(Modifier.fillMaxWidth().then(if (toggle != null) Modifier.clickable(onClick = toggle) else Modifier)
                .padding(start = if (child) 20.dp else 0.dp, top = if (child) 8.dp else 12.dp, bottom = if (child) 8.dp else 12.dp),
            verticalAlignment = Alignment.CenterVertically) {
            Box(Modifier.size(if (child) 8.dp else 10.dp).clip(RoundedCornerShape(3.dp)).background(slice.hue.copy(alpha = if (child) (slice.strength + 0.3f).coerceAtMost(1f) else 1f)))
            Text(slice.name, color = if (child) Ink.muted else Ink.text, fontSize = if (child) 14.sp else 16.sp, maxLines = 1, overflow = TextOverflow.Ellipsis,
                 modifier = Modifier.weight(1f).padding(horizontal = 10.dp))
            Text(Format.money(slice.value), color = if (child) Ink.muted else Ink.text, fontSize = if (child) 14.sp else 15.sp)
            Text(share(slice.share), color = Ink.muted, fontSize = if (child) 14.sp else 15.sp, textAlign = TextAlign.End, modifier = Modifier.width(64.dp))
        }
    }
    for (slice in found) {
        val shownParts = slice.name in open
        line(slice, false, if (slice.children.isEmpty()) null else ({ open = if (shownParts) open - slice.name else open + slice.name }))
        if (shownParts) for (child in slice.children) line(child, true, null)
        Hairline()
    }
    if (second != null) Note("Tap a line to see what it is made of.")
    if (secured > 0.5) Note("A property counts at what you own of it: debt of ${Format.money(secured)} ${view.viewCurrency} secured by property is taken off its value.")
    if (loose > 0.5) Note("Other debts of ${Format.money(loose)} ${view.viewCurrency} are not in this picture.")
}
