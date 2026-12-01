// What the assets are made of: a treemap and a table of value and share,
// cut any way. Debts are not in it.

package app.coffeecan

import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.isSystemInDarkTheme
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
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.coffeecan.PortfolioView

private val Swatches = listOf(0xFF2A78D6, 0xFFEB6834, 0xFF1BAF7A, 0xFFEDA100, 0xFFE87BA4, 0xFF008300, 0xFF6250D6, 0xFFE34948).map { Color(it) }
private val Other = Color(0xFF9A9A94)

private data class Slice(val label: String, val value: Double, val color: Color)
private data class Tile(val slice: Slice, val x: Float, val y: Float, val w: Float, val h: Float)

/** Splits the slices in two halves of about equal value, and the box with them, over and over. */
private fun tiles(slices: List<Slice>, x: Float, y: Float, w: Float, h: Float): List<Tile> {
    if (slices.isEmpty()) return emptyList()
    if (slices.size == 1) return listOf(Tile(slices[0], x, y, w, h))
    val total = slices.sumOf { it.value }
    var first = 0
    var sum = 0.0
    while (first < slices.size - 1 && sum + slices[first].value / 2 < total / 2) sum += slices[first++].value
    first = first.coerceAtLeast(1)
    val share = (slices.take(first).sumOf { it.value } / total).toFloat()
    return if (w >= h) tiles(slices.take(first), x, y, w * share, h) + tiles(slices.drop(first), x + w * share, y, w * (1 - share), h)
           else tiles(slices.take(first), x, y, w, h * share) + tiles(slices.drop(first), x, y + h * share, w, h * (1 - share))
}

@Composable
fun CompositionPage(model: AppModel, view: PortfolioView) {
    var by by remember { mutableStateOf(model.remembered("composition_by", "Asset type")) }
    val slices = remember(view, by) {
        val lines = when (by) {
            "Holding" -> view.holdings.filter { !it.debt }.map { (it.name.ifEmpty { it.key }) to (it.value ?: 0.0) }
            "Subtype" -> view.bySubtype.map { it.label to it.value }
            "Theme" -> view.byTheme.map { it.label to it.value }
            "Account" -> view.byAccount.map { it.label to it.value }
            "Owner" -> view.byOwner.map { it.label to it.value }
            "Tax" -> view.byTax.map { it.label to it.value }
            else -> view.byType.map { it.label to it.value }
        }
        lines.filter { it.second > 0 }.sortedByDescending { it.second }
            .mapIndexed { i, (label, value) -> Slice(label.ifEmpty { "None" }, value, Swatches.getOrElse(i) { Other }) }
    }
    val total = slices.sumOf { it.value }
    fun share(value: Double) = if (total > 0) String.format("%.1f%%", value / total * 100) else ""
    val wash = if (isSystemInDarkTheme()) 0.45f else 0.34f

    Screen(model, "Composition") {
        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), verticalAlignment = Alignment.CenterVertically) {
            Text("By", color = Ink.faint, fontSize = 14.sp, modifier = Modifier.padding(end = 6.dp))
            for ((name, _) in Cuts.drop(1) + Cuts.take(1)) Pill(name, name == by) { by = name; model.remember("composition_by", name) }
        }
        Spacer(Modifier.height(18.dp))
        Row(verticalAlignment = Alignment.Bottom) {
            Text("Assets", color = Ink.text, fontSize = 16.sp, fontWeight = FontWeight.Medium)
            Text("${Format.money(total)} ${view.viewCurrency}", color = Ink.text, fontSize = 16.sp, modifier = Modifier.padding(start = 12.dp))
        }
        Spacer(Modifier.height(10.dp))
        BoxWithConstraints(Modifier.fillMaxWidth().height(380.dp)) {
            val ground = Ink.background
            for (tile in tiles(slices, 0f, 0f, maxWidth.value, 380f)) {
                Box(Modifier.offset(tile.x.dp, tile.y.dp).size(tile.w.dp, tile.h.dp).padding(1.dp).clip(RoundedCornerShape(5.dp))
                        .background(ground).background(tile.slice.color.copy(alpha = wash))) {
                    if (tile.w > 64 && tile.h > 30) {
                        Column(Modifier.padding(horizontal = 8.dp, vertical = 6.dp)) {
                            Text(tile.slice.label, color = Ink.text, fontSize = 13.sp, fontWeight = FontWeight.Medium, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            if (tile.h > 48) {
                                Text(if (tile.w > 130) "${Format.money(tile.slice.value)}  ·  ${share(tile.slice.value)}" else share(tile.slice.value),
                                     color = Ink.text.copy(alpha = 0.7f), fontSize = 12.sp, maxLines = 1)
                            }
                        }
                    }
                }
            }
        }
        Spacer(Modifier.height(22.dp))
        Row(Modifier.fillMaxWidth().padding(vertical = 4.dp)) {
            Eyebrow(by, Modifier.weight(1f))
            Eyebrow("Value")
            Eyebrow("Share", Modifier.width(64.dp).padding(start = 12.dp))
        }
        Hairline()
        for (slice in slices) {
            Row(Modifier.fillMaxWidth().padding(vertical = 12.dp), verticalAlignment = Alignment.CenterVertically) {
                Box(Modifier.size(10.dp).clip(RoundedCornerShape(3.dp)).background(slice.color))
                Text(slice.label, color = Ink.text, fontSize = 16.sp, maxLines = 1, overflow = TextOverflow.Ellipsis,
                     modifier = Modifier.weight(1f).padding(horizontal = 10.dp))
                Text(Format.money(slice.value), color = Ink.text, fontSize = 15.sp)
                Text(share(slice.value), color = Ink.muted, fontSize = 15.sp, textAlign = androidx.compose.ui.text.style.TextAlign.End,
                     modifier = Modifier.width(64.dp))
            }
            Hairline()
        }
        if (view.debts != 0.0) Note("Debts of ${Format.money(view.debts)} are not shown here.")
    }
}
