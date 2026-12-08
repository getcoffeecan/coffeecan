// The import's shape (Isaac, 2026-12-08: it was "a shapeless form with text"): where it stands, a panel round each
// step, and the coin dropping into the can while the changes are written. A port of StepTrail, panel and CoinDrop
// in Theme.swift; keep the two in step.
package app.coffeecan

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlin.math.PI
import kotlin.math.sin

/** Where a run of steps stands: a numbered dot for each, the one in hand filled and named, those done ticked. */
@Composable
fun StepTrail(names: List<String>, current: Int) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        names.forEachIndexed { at, name ->
            if (at > 0) Box(Modifier.width(14.dp).height(1.dp).background(if (at <= current) Ink.text else Ink.line))
            val fill = when {
                at == current -> Ink.accent
                at < current -> Ink.text
                else -> Color.Transparent
            }
            Box(
                Modifier.size(24.dp).background(fill, CircleShape).border(1.2.dp, if (at > current) Ink.line else fill, CircleShape),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    if (at < current) "✓" else "${at + 1}",
                    color = if (at == current) Ink.onAccent else if (at < current) Ink.background else Ink.muted,
                    fontSize = 12.sp, fontWeight = FontWeight.SemiBold,
                )
            }
            if (at == current || Device.wide) {
                Text(name, color = if (at <= current) Ink.text else Ink.muted, fontSize = 13.sp,
                     fontWeight = if (at == current) FontWeight.SemiBold else FontWeight.Normal, maxLines = 1)
            }
        }
    }
}

/** A part of a form with an outline of its own, so that a long page reads as pieces. */
@Composable
fun Panel(spacing: Dp = 22.dp, centred: Boolean = false, modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) {
    val shape = RoundedCornerShape(14.dp)
    Column(
        modifier.fillMaxWidth().background(Ink.surface.copy(alpha = 0.45f), shape).border(1.dp, Ink.line, shape).padding(16.dp),
        // Centred, it stands in the middle of whatever height it is given.
        verticalArrangement = if (centred) Arrangement.spacedBy(spacing, Alignment.CenterVertically) else Arrangement.spacedBy(spacing),
        horizontalAlignment = if (centred) Alignment.CenterHorizontally else Alignment.Start,
        content = content,
    )
}

/**
 * The can with a coin dropping into its slot, over and over: what stands on the screen while something long is
 * written. The can with an empty slot, for the ground it is on, and the
 * coin's own picture, seen down to the front edge of the slot and no further.
 */
@Composable
fun CoinDrop(size: Dp) {
    // Where things are in the mark, as shares of its side: the front edge of the slot, the slot's middle and the
    // coin's width (measured on the masters).
    val slot = 0.158f
    val middle = 0.508f
    val coin = 0.255f
    val headroom = 0.42f
    val turn by rememberInfiniteTransition(label = "coin").animateFloat(
        0f, 1f, infiniteRepeatable(tween(1250, easing = LinearEasing), RepeatMode.Restart), label = "turn")
    // It falls for the first six tenths of a turn, faster as it goes, and the can gives a little as it lands.
    val fall = (turn / 0.6f).coerceAtMost(1f)
    val landed = ((turn - 0.5f) / 0.22f).coerceIn(0f, 1f)
    val width = size * coin
    val top = size * headroom
    val from = -width / 2
    val to = top + size * slot + width / 2 + 2.dp
    val y = from + (to - from) * (fall * fall)
    Box(Modifier.width(size).height(size * (1 + headroom))) {
        Box(Modifier.align(Alignment.BottomCenter).offset(y = size * (0.012f * sin(PI * landed).toFloat()))) {
            Image(painterResource(if (Appearance.dark) R.drawable.can_dark else R.drawable.can_light), contentDescription = null, modifier = Modifier.size(size))
        }
        Box(Modifier.width(size).height(top + size * slot).clipToBounds()) {
            Image(
                painterResource(R.drawable.coin), contentDescription = null,
                modifier = Modifier.size(width).offset(x = size * middle - width / 2, y = y - width / 2).alpha((fall * 5).coerceAtMost(1f)),
            )
        }
    }
}

/** How far something has come, from 0 to 1. */
@Composable
fun Headway(share: Float) {
    Box(Modifier.width(220.dp).height(5.dp).background(Ink.line, CircleShape)) {
        Box(Modifier.fillMaxWidth(share.coerceIn(0.03f, 1f)).height(5.dp).background(Ink.accent, CircleShape))
    }
}
