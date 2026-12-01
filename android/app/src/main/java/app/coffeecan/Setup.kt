// Before there is a portfolio to show: sign-in, and making or picking the spreadsheet.

package app.coffeecan

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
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
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import uniffi.coffeecan.SpreadsheetRef

/** The logo, for the ground it is on. */
@Composable
fun BrandMark(size: Dp) {
    Image(
        painterResource(if (isSystemInDarkTheme()) R.drawable.mark_dark else R.drawable.mark_light),
        contentDescription = "Coffee Can",
        modifier = Modifier.size(size),
    )
}

/** A narrow column in the middle of the screen. */
@Composable
private fun Centered(content: @Composable () -> Unit) {
    Box(Modifier.fillMaxSize().padding(32.dp), contentAlignment = Alignment.Center) {
        Column(
            Modifier.widthIn(max = 420.dp).verticalScroll(rememberScrollState()),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(20.dp),
        ) { content() }
    }
}

/** What is shown while the app waits: the mark, with the words under it. */
@Composable
fun Loading(text: String) {
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
        Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(22.dp)) {
            BrandMark(160.dp)
            Text(text, color = Ink.muted, fontSize = 15.sp)
        }
    }
}

@Composable
fun SignInScreen(model: AppModel) {
    Centered {
        BrandMark(96.dp)
        Text("Coffee Can", color = Ink.text, fontSize = 30.sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.6).sp)
        Text(
            "A private net worth tracker. Everything you enter lives in a spreadsheet in your own Google Drive. There is no Coffee Can server, and nobody but you can see what you own.",
            color = Ink.muted, fontSize = 15.sp, lineHeight = 22.sp, textAlign = TextAlign.Center,
        )
        PrimaryButton(if (model.stage == Stage.SigningIn) "Waiting for Google" else "Sign in with Google",
                      enabled = model.stage != Stage.SigningIn) { model.signIn() }
        Text(
            "One permission is requested: to use the spreadsheet Coffee Can creates. It cannot see anything else in your Drive.",
            color = Ink.faint, fontSize = 12.sp, lineHeight = 17.sp, textAlign = TextAlign.Center,
        )
        model.problem?.let { Text(it, color = Ink.alert, fontSize = 13.sp, textAlign = TextAlign.Center) }
    }
}

/** A plain field: a label over a filled box. */
@Composable
fun Field(label: String, text: String, prompt: String = "", change: (String) -> Unit) {
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        if (label.isNotEmpty()) Eyebrow(label)
        Box(Modifier.fillMaxWidth().clip(RoundedCornerShape(8.dp)).background(Ink.surface).padding(horizontal = 12.dp, vertical = 12.dp)) {
            if (text.isEmpty()) Text(prompt, color = Ink.faint, fontSize = 16.sp)
            BasicTextField(
                value = text, onValueChange = change, singleLine = true,
                textStyle = TextStyle(color = Ink.text, fontSize = 16.sp),
                cursorBrush = SolidColor(Ink.text),
                modifier = Modifier.fillMaxWidth(),
            )
        }
    }
}

@Composable
fun CreateSpreadsheetScreen(model: AppModel) {
    var title by remember { mutableStateOf("") }
    var currency by remember { mutableStateOf("USD") }
    val common = listOf("USD", "EUR", "GBP", "CAD", "AUD", "CHF", "JPY", "AED", "INR", "SGD")
    Centered {
        BrandMark(72.dp)
        Text("Set up your spreadsheet", color = Ink.text, fontSize = 24.sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.4).sp)
        Text(
            "Coffee Can will add a spreadsheet to your Google Drive and keep everything there. You can open and edit it in Google Sheets whenever you like.",
            color = Ink.muted, fontSize = 15.sp, lineHeight = 22.sp, textAlign = TextAlign.Center,
        )
        Field("Name", title, prompt = "Coffee Can") { title = it }
        Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Eyebrow("Show amounts in")
            // Two rows of the common ones; any other can be set later in the app.
            for (row in common.chunked(5)) {
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    for (code in row) Chip(code, selected = code == currency) { currency = code }
                }
            }
        }
        PrimaryButton(if (model.working) "Creating" else "Create spreadsheet", enabled = !model.working) {
            model.createSpreadsheet(title, currency)
        }
        model.problem?.let { Text(it, color = Ink.alert, fontSize = 13.sp, textAlign = TextAlign.Center) }
        QuietButton("Sign out") { model.signOut() }
    }
}

@Composable
fun Chip(title: String, selected: Boolean, action: () -> Unit) {
    Text(
        title,
        color = if (selected) Ink.background else Ink.muted,
        fontSize = 13.sp,
        fontWeight = FontWeight.Medium,
        modifier = Modifier.clip(RoundedCornerShape(50)).background(if (selected) Ink.text else Ink.surface)
            .clickable(onClick = action).padding(horizontal = 12.dp, vertical = 7.dp),
    )
}

@Composable
fun ChooseSpreadsheetScreen(model: AppModel, sheets: List<SpreadsheetRef>) {
    Centered {
        BrandMark(72.dp)
        Text("Which spreadsheet?", color = Ink.text, fontSize = 24.sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.4).sp)
        Text("These are the Coffee Can spreadsheets in your Google Drive. Each is its own profile.",
             color = Ink.muted, fontSize = 15.sp, lineHeight = 22.sp, textAlign = TextAlign.Center)
        Column(Modifier.fillMaxWidth()) {
            Hairline()
            for (sheet in sheets) {
                Text(
                    sheet.name.ifEmpty { "Untitled" }, color = Ink.text, fontSize = 17.sp, fontWeight = FontWeight.Medium,
                    modifier = Modifier.fillMaxWidth().clickable { model.open(sheet) }.padding(vertical = 16.dp),
                )
                Hairline()
            }
        }
        Spacer(Modifier.height(4.dp))
        QuietButton("Sign out") { model.signOut() }
    }
}
