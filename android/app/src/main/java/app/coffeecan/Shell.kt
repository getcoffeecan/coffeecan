// What every page stands in: a fixed bar with the page's name, and the menu
// that moves between pages.

package app.coffeecan

import androidx.compose.foundation.border
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.foundation.layout.Box
import androidx.compose.ui.input.nestedscroll.nestedScroll
import kotlinx.coroutines.flow.first
import android.content.Intent
import android.net.Uri
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Canvas
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Settings
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.size
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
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
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/** What kind of screen the app is on. Set by the root from the window's size. */
object Device {
    /** Wide enough for the menu to stay at the side of the page: a tablet, or a fold opened out. */
    var wide by mutableStateOf(false)
}

val Pages = listOf("Overview", "Review", "Allocation", "Performance", "Income", "Taxes", "Private funds", "Sold", "Settings", "Accounts")

/** A page: its name in a bar that stays put, and what it holds scrolling under it. */
@Composable
fun Screen(model: AppModel, title: String, content: @Composable ColumnScope.() -> Unit) {
    Column(Modifier.fillMaxSize()) {
        Row(Modifier.fillMaxWidth().padding(start = 8.dp, end = 10.dp, top = 8.dp, bottom = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            if (!Device.wide) {
                Text("≡", color = Ink.muted, fontSize = 26.sp,
                     modifier = Modifier.clip(RoundedCornerShape(8.dp)).clickable { model.menu = true }.padding(horizontal = 12.dp, vertical = 2.dp))
            }
            Text(title, color = Ink.text, fontSize = 20.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis,
                 modifier = Modifier.weight(1f).padding(start = if (Device.wide) 20.dp else 2.dp))
            // Fresh prices: faint, and not to be pressed again, while they are being read.
            androidx.compose.material3.Icon(
                Icons.Filled.Refresh, "Get fresh prices", tint = if (model.working) Ink.faint else Ink.muted,
                modifier = Modifier.clip(RoundedCornerShape(8.dp)).clickable(enabled = !model.working) { model.refresh(force = true) }
                    .padding(horizontal = 9.dp, vertical = 8.dp).size(22.dp))
            Eye(model.hideBalances) { model.hideBalances = !model.hideBalances }
            if (model.sample) {
                // In place of Add: the way from the sample to one's own.
                Text("Start yours", color = Ink.onAccent, fontSize = 14.sp, fontWeight = FontWeight.SemiBold,
                     modifier = Modifier.padding(start = 2.dp, end = 6.dp).clip(RoundedCornerShape(50)).background(Ink.accent)
                         .clickable { model.leaveSample() }.padding(horizontal = 16.dp, vertical = 8.dp))
            } else if (model.viewOnly) {
                // In place of Add: what the user may do with this profile, which somebody shared with them to view.
                Text("View only", color = Ink.muted, fontSize = 13.sp, fontWeight = FontWeight.Medium,
                     modifier = Modifier.padding(start = 2.dp, end = 6.dp).clip(RoundedCornerShape(50)).background(Ink.surface).padding(horizontal = 12.dp, vertical = 8.dp))
            } else {
                Text("Add", color = Ink.onAccent, fontSize = 14.sp, fontWeight = FontWeight.SemiBold,
                     modifier = Modifier.padding(start = 2.dp, end = 6.dp).clip(RoundedCornerShape(50)).background(Ink.accent)
                         .clickable { if (License.readOnly) License.offering = true else model.editor = "new" }.padding(horizontal = 16.dp, vertical = 8.dp))
            }
        }
        Hairline()
        // On a wide screen the page keeps to a width that reads well.
        PullRefresh(model) {
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = if (Device.wide) 28.dp else 20.dp, vertical = 18.dp)
                   .widthIn(max = 760.dp)) {
            LicenseLine()
            model.problem?.let {
                Text(it, color = Ink.alert, fontSize = 13.sp)
                Spacer(Modifier.height(14.dp))
            }
            content()
            Spacer(Modifier.height(30.dp))
        }
        }
    }
}

/**
 * Holds a page that scrolls. Pulled down from its top, the page reads fresh prices, as the button in the bar does;
 * the mark stays until they are read.
 */
@OptIn(androidx.compose.material3.ExperimentalMaterial3Api::class)
@Composable
fun PullRefresh(model: AppModel, content: @Composable () -> Unit) {
    // Not while something is already being read: that read is the fresh one.
    val pull = androidx.compose.material3.pulltorefresh.rememberPullToRefreshState(enabled = { !model.working })
    if (pull.isRefreshing) {
        androidx.compose.runtime.LaunchedEffect(Unit) {
            model.refresh(force = true)
            androidx.compose.runtime.snapshotFlow { model.working }.first { !it }
            pull.endRefresh()
        }
    }
    // Clipped: at rest the mark waits above the page, and would otherwise show over the bar.
    Box(Modifier.fillMaxSize().clipToBounds().nestedScroll(pull.nestedScrollConnection)) {
        content()
        // The mark, flat as the rest of the app: a ring that fills as the page is pulled and turns while prices are read.
        Box(Modifier.align(Alignment.TopCenter).graphicsLayer { translationY = pull.verticalOffset - size.height }
                .padding(top = 10.dp).size(38.dp).clip(RoundedCornerShape(50)).background(Ink.surface)
                .border(1.dp, Ink.line, RoundedCornerShape(50)),
            contentAlignment = Alignment.Center) {
            if (pull.isRefreshing) {
                androidx.compose.material3.CircularProgressIndicator(Modifier.size(18.dp), color = Ink.text, strokeWidth = 2.dp)
            } else {
                androidx.compose.material3.CircularProgressIndicator(
                    progress = { pull.progress.coerceIn(0f, 1f) }, modifier = Modifier.size(18.dp), color = Ink.text, strokeWidth = 2.dp,
                    trackColor = androidx.compose.ui.graphics.Color.Transparent)
            }
        }
    }
}

/** Hides the balances, or shows them again: an eye, struck through while they are hidden. */
@Composable
private fun Eye(hidden: Boolean, action: () -> Unit) {
    val ink = if (hidden) Ink.text else Ink.muted
    Canvas(Modifier.clip(RoundedCornerShape(8.dp)).clickable(onClickLabel = if (hidden) "Show balances" else "Hide balances", onClick = action)
               .padding(horizontal = 9.dp, vertical = 8.dp).size(22.dp)) {
        val stroke = Stroke(1.6.dp.toPx(), cap = StrokeCap.Round)
        val w = size.width
        val h = size.height
        val lid = Path().apply {
            moveTo(w * 0.04f, h * 0.5f)
            quadraticBezierTo(w * 0.5f, h * -0.02f, w * 0.96f, h * 0.5f)
            quadraticBezierTo(w * 0.5f, h * 1.02f, w * 0.04f, h * 0.5f)
            close()
        }
        drawPath(lid, ink, style = stroke)
        drawCircle(ink, radius = w * 0.14f, center = Offset(w * 0.5f, h * 0.5f), style = stroke)
        if (hidden) drawLine(ink, Offset(w * 0.14f, h * 0.9f), Offset(w * 0.86f, h * 0.1f), strokeWidth = 1.6.dp.toPx(), cap = StrokeCap.Round)
    }
}

/** The pages, the owner to show, and at the foot the profiles and settings. */
@Composable
fun Menu(model: AppModel, view: uniffi.coffeecan.PortfolioView, due: Int, sidebar: Boolean = false) {
    BackHandler(enabled = !sidebar) { model.menu = false }
    val context = LocalContext.current
    var choosing by remember { mutableStateOf(false) }
    Column((if (sidebar) Modifier.width(280.dp).fillMaxHeight() else Modifier.fillMaxSize()).background(Ink.background).padding(horizontal = 14.dp, vertical = 14.dp)) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            BrandMark(30.dp)
            Text("Coffee Can", color = Ink.text, fontSize = 17.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.weight(1f).padding(start = 10.dp))
            if (!sidebar) {
                QuietButton(if (model.hideBalances) "Show balances" else "Hide balances") { model.hideBalances = !model.hideBalances }
                QuietButton("Close") { model.menu = false }
            }
        }
        if (sidebar) Row(Modifier.padding(top = 4.dp)) { QuietButton(if (model.hideBalances) "Show balances" else "Hide balances") { model.hideBalances = !model.hideBalances } }
        Column(Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(top = 14.dp)) {
            // Settings is reached from the foot, and Private funds has an entry once there is one.
            val funds = view.holdings.any { it.commitment != null }
            // Review is a list of things to update: nothing for somebody who may only look.
            for (page in Pages.filter { it != "Settings" && it != "Accounts" && (it != "Private funds" || funds || model.page == it) && !(it == "Review" && model.viewOnly && !model.sample) }) {
                MenuItem(page, page == model.page, if (page == "Review") due else 0) { model.show(page) }
            }
            if (view.owners.size > 1) {
                Eyebrow("Show", Modifier.padding(start = 14.dp, top = 24.dp, bottom = 8.dp))
                MenuItem("Everyone", model.owner == null) { model.showOwner(null) }
                for (name in view.owners) MenuItem(name, model.owner == name) { model.showOwner(name) }
            }
        }
        Hairline()
        if (choosing) {
            Eyebrow("Profiles", Modifier.padding(start = 10.dp, top = 12.dp, bottom = 4.dp))
            for (sheet in model.profiles) {
                val current = sheet.id == model.spreadsheet?.id
                Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(10.dp)).clickable { if (current) model.menu = false else model.open(sheet) }
                        .padding(horizontal = 10.dp, vertical = 8.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    ProfileTile(sheet, 30.dp)
                    Text(sheet.name.ifEmpty { "Untitled" }, color = if (current) Ink.text else Ink.muted, fontSize = 15.sp,
                         fontWeight = if (current) FontWeight.SemiBold else FontWeight.Normal, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            }
            Row {
                QuietButton("Manage profiles") { model.show("Settings") }
                QuietButton("Help and support") {
                    runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("https://getcoffeecan.com/support"))) }
                }
            }
        }
        Row(Modifier.fillMaxWidth().padding(top = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            Row(Modifier.weight(1f).clip(RoundedCornerShape(10.dp)).clickable { choosing = !choosing }.padding(horizontal = 10.dp, vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                ProfileTile(model.spreadsheet, 30.dp)
                Text(model.spreadsheet?.name?.ifEmpty { "Coffee Can" } ?: "Profile", color = Ink.muted, fontSize = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            // A cog, as on the Mac and the iPhone, not the word (Isaac, 2026-12-06).
            androidx.compose.material3.Icon(
                Icons.Filled.Settings, "Settings", tint = if (model.page == "Settings") Ink.text else Ink.muted,
                modifier = Modifier.clip(RoundedCornerShape(10.dp)).clickable { model.show("Settings") }.padding(9.dp).size(22.dp),
            )
        }
    }
}

@Composable
private fun MenuItem(title: String, here: Boolean, count: Int = 0, action: () -> Unit) {
    Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(10.dp)).background(if (here) Ink.surface else Color.Transparent)
            .clickable(onClick = action).padding(horizontal = 14.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        Text(title, color = if (here) Ink.text else Ink.muted, fontSize = 17.sp, fontWeight = FontWeight.Medium)
        if (count > 0) Text("$count", color = Ink.muted, fontSize = 13.sp)
    }
}

/** A section's heading, with a line under it. */
@Composable
fun Section(title: String) {
    Spacer(Modifier.height(28.dp))
    Eyebrow(title)
    Spacer(Modifier.height(8.dp))
    Hairline()
}

/** A paragraph of explanation, in the quiet colour. */
@Composable
fun Note(text: String) {
    Text(text, color = Ink.muted, fontSize = 13.sp, lineHeight = 18.sp, modifier = Modifier.padding(top = 6.dp))
}

/** How a page's figures are worked out, opened from "How this is calculated": one paragraph to a point, set apart from the next. */
@Composable
fun MethodNotes(lines: List<String>) {
    Column(Modifier.padding(top = 8.dp, bottom = 4.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        for (line in lines) Text(line, color = Ink.muted, fontSize = 13.sp, lineHeight = 19.sp)
    }
}

/** A row of a list: a name over a detail on the left, a figure over a smaller one on the right. */
@Composable
fun Entry(title: String, detail: String = "", figure: String = "", under: String = "", underColor: Color = Ink.muted,
          inset: Boolean = false, strong: Boolean = false, was: String = "", lead: String = "", underWas: String = "",
          underWasColor: Color = Ink.muted, open: (() -> Unit)? = null) {
    Row(Modifier.fillMaxWidth().then(if (open != null) Modifier.clickable(onClick = open) else Modifier)
            .padding(start = if (inset) 22.dp else 0.dp, top = 11.dp, bottom = 11.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f).padding(end = 12.dp)) {
            Text(title, color = Ink.text, fontSize = if (strong) 17.sp else 15.sp, fontWeight = if (strong) FontWeight.Medium else FontWeight.Normal,
                 maxLines = 1, overflow = TextOverflow.Ellipsis)
            // The holding's name, where its symbol heads the row: it is what gets cut short.
            if (lead.isNotEmpty()) Text(lead, color = Ink.muted, fontSize = 12.sp, maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (detail.isNotEmpty()) Text(detail, color = Ink.muted, fontSize = 12.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
        }
        Column(horizontalAlignment = Alignment.End) {
            if (figure.isNotEmpty()) Text(figure, color = Ink.text, fontSize = 15.sp, maxLines = 1)
            // Under a figure that amounts typed on the page have changed: what it is today.
            if (was.isNotEmpty()) Text(was, color = Ink.muted, fontSize = 12.sp, maxLines = 1)
            if (under.isNotEmpty()) Text(under, color = underColor, fontSize = 12.sp, maxLines = 1)
            // Under a smaller figure that amounts typed on the page have changed: what it is today, in the colour it has.
            if (underWas.isNotEmpty()) Text(underWas, color = underWasColor, fontSize = 12.sp, maxLines = 1)
        }
    }
}

/** The ways a page can be cut, as the core names them. */
val Cuts = listOf(
    "Holding" to uniffi.coffeecan.Cut.HOLDING, "Asset type" to uniffi.coffeecan.Cut.ASSET_TYPE, "Subtype" to uniffi.coffeecan.Cut.SUBTYPE,
    "Theme" to uniffi.coffeecan.Cut.THEME, "Account" to uniffi.coffeecan.Cut.ACCOUNT, "Owner" to uniffi.coffeecan.Cut.OWNER,
    "Tax" to uniffi.coffeecan.Cut.TAX,
)
