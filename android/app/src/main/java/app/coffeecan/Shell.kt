// What every page stands in: a fixed bar with the page's name, and the menu
// that moves between pages.

package app.coffeecan

import android.content.Intent
import android.net.Uri
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

val Pages = listOf("Overview", "Review", "Composition", "Performance", "Income")

/** A page: its name in a bar that stays put, and what it holds scrolling under it. */
@Composable
fun Screen(model: AppModel, title: String, content: @Composable ColumnScope.() -> Unit) {
    Column(Modifier.fillMaxSize()) {
        Row(Modifier.fillMaxWidth().padding(start = 8.dp, end = 10.dp, top = 8.dp, bottom = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            Text("≡", color = Ink.muted, fontSize = 26.sp,
                 modifier = Modifier.clip(RoundedCornerShape(8.dp)).clickable { model.menu = true }.padding(horizontal = 12.dp, vertical = 2.dp))
            Text(title, color = Ink.text, fontSize = 20.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.weight(1f).padding(start = 2.dp))
            QuietButton(if (model.working) "Updating" else "Refresh") { model.refresh(force = true) }
            Text("Add", color = Ink.background, fontSize = 14.sp, fontWeight = FontWeight.SemiBold,
                 modifier = Modifier.padding(start = 2.dp, end = 6.dp).clip(RoundedCornerShape(50)).background(Ink.text)
                     .clickable { model.editor = "new" }.padding(horizontal = 16.dp, vertical = 8.dp))
        }
        Hairline()
        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp, vertical = 18.dp)) {
            model.problem?.let {
                Text(it, color = Ink.alert, fontSize = 13.sp)
                Spacer(Modifier.height(14.dp))
            }
            content()
            Spacer(Modifier.height(30.dp))
        }
    }
}

/** The pages, and at the foot the spreadsheet and the ways out. */
@Composable
fun Menu(model: AppModel, due: Int) {
    BackHandler { model.menu = false }
    val context = LocalContext.current
    Column(Modifier.fillMaxSize().background(Ink.background).padding(horizontal = 14.dp, vertical = 14.dp)) {
        Row(Modifier.fillMaxWidth().padding(horizontal = 8.dp), verticalAlignment = Alignment.CenterVertically) {
            BrandMark(30.dp)
            Text("Coffee Can", color = Ink.text, fontSize = 17.sp, fontWeight = FontWeight.SemiBold, modifier = Modifier.weight(1f).padding(start = 10.dp))
            QuietButton("Close") { model.menu = false }
        }
        Spacer(Modifier.height(18.dp))
        for (page in Pages) {
            val here = page == model.page
            Row(Modifier.fillMaxWidth().clip(RoundedCornerShape(10.dp)).background(if (here) Ink.surface else Color.Transparent)
                    .clickable { model.show(page) }.padding(horizontal = 14.dp, vertical = 13.dp),
                verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(page, color = if (here) Ink.text else Ink.muted, fontSize = 17.sp, fontWeight = FontWeight.Medium)
                if (page == "Review" && due > 0) Text("$due", color = Ink.muted, fontSize = 13.sp)
            }
        }
        Spacer(Modifier.weight(1f))
        Hairline()
        Spacer(Modifier.height(10.dp))
        Text(model.spreadsheet?.name?.ifEmpty { "Coffee Can" } ?: "", color = Ink.text, fontSize = 15.sp, fontWeight = FontWeight.Medium,
             maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(horizontal = 10.dp))
        Row {
            QuietButton("Help and support") {
                runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("https://getcoffeecan.com/support"))) }
            }
            if (!model.development) QuietButton("Sign out") { model.signOut() }
        }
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

/** A row of a list: a name over a detail on the left, a figure over a smaller one on the right. */
@Composable
fun Entry(title: String, detail: String = "", figure: String = "", under: String = "", underColor: Color = Ink.muted,
          inset: Boolean = false, strong: Boolean = false, open: (() -> Unit)? = null) {
    Row(Modifier.fillMaxWidth().then(if (open != null) Modifier.clickable(onClick = open) else Modifier)
            .padding(start = if (inset) 22.dp else 0.dp, top = 11.dp, bottom = 11.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f).padding(end = 12.dp)) {
            Text(title, color = Ink.text, fontSize = if (strong) 17.sp else 15.sp, fontWeight = if (strong) FontWeight.Medium else FontWeight.Normal,
                 maxLines = 1, overflow = TextOverflow.Ellipsis)
            if (detail.isNotEmpty()) Text(detail, color = Ink.muted, fontSize = 12.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
        }
        Column(horizontalAlignment = Alignment.End) {
            if (figure.isNotEmpty()) Text(figure, color = Ink.text, fontSize = 15.sp, maxLines = 1)
            if (under.isNotEmpty()) Text(under, color = underColor, fontSize = 12.sp, maxLines = 1)
        }
    }
}

/** The ways a page can be cut, as the core names them. */
val Cuts = listOf(
    "Holding" to uniffi.coffeecan.Cut.HOLDING, "Asset type" to uniffi.coffeecan.Cut.ASSET_TYPE, "Subtype" to uniffi.coffeecan.Cut.SUBTYPE,
    "Theme" to uniffi.coffeecan.Cut.THEME, "Account" to uniffi.coffeecan.Cut.ACCOUNT, "Owner" to uniffi.coffeecan.Cut.OWNER,
    "Tax" to uniffi.coffeecan.Cut.TAX,
)
