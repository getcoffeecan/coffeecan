// Settings, as a page: how things are shown, the lock, the profiles, the
// accounts and owners, and the Google account with sign-out at the end.
// The accounts have a page of their own.

package app.coffeecan

import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.launch
import uniffi.coffeecan.AccountChanges
import uniffi.coffeecan.AccountView
import uniffi.coffeecan.PortfolioView
import uniffi.coffeecan.ShareRole
import uniffi.coffeecan.Sharing
import uniffi.coffeecan.SpreadsheetRef

/** The colours things are told apart by, in the order they are handed out. */
val Hues = listOf(0xFF2A78D6, 0xFFEB6834, 0xFF1BAF7A, 0xFFEDA100, 0xFFE87BA4, 0xFF008300, 0xFF6250D6, 0xFFE34948).map { Color(it) }
val OtherHue = Color(0xFF9A9A94)

/** A profile's mark: a coloured square with the first letter of its name. The colour comes from the spreadsheet's id. */
@Composable
fun ProfileTile(sheet: SpreadsheetRef?, size: Dp) {
    val hue = sheet?.id?.takeIf { it.isNotEmpty() }?.let { id -> Hues[id.fold(0) { sum, c -> (sum + c.code) % 9973 } % Hues.size] } ?: OtherHue
    Box(Modifier.size(size).clip(RoundedCornerShape(size * 0.24f)).background(hue), contentAlignment = Alignment.Center) {
        Text((sheet?.name?.trim()?.take(1)?.ifEmpty { "?" } ?: "?").uppercase(), color = Color.White, fontSize = (size.value * 0.42f).sp, fontWeight = FontWeight.SemiBold)
    }
}

@Composable
private fun Part(title: String, content: @Composable () -> Unit) {
    // A line above each section, so that one is told from the next (Isaac, 2026-12-05).
    Column(Modifier.padding(bottom = 34.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
        Hairline()
        Spacer(Modifier.height(6.dp))
        Text(title, color = Ink.text, fontSize = 20.sp, fontFamily = Display, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.3).sp)
        content()
    }
}

@Composable
private fun Label(text: String) = Text(text, color = Ink.text, fontSize = 13.sp)

@Composable
private fun Words(text: String) = Text(text, color = Ink.muted, fontSize = 13.sp, lineHeight = 18.sp)

@OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
@Composable
fun SettingsPage(model: AppModel, view: PortfolioView) {
    val context = LocalContext.current
    var confirmingSignOut by remember { mutableStateOf(false) }
    val visit = { address: String -> runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(address))) }; Unit }

    // The page is a list of groups, each opening to its parts, as on the iPhone (Isaac, 2026-12-06: one scroll
    // of every section was "very unruly"). What belongs to the open profile stands apart from what is the app's.
    var group by remember { mutableStateOf<String?>(model.preset["settings"].takeIf { model.development || model.sampleRun }) }
    val groups = listOfNotNull("Profiles", "This profile".takeIf { model.sample || !model.viewOnly }, "Import and export",
        "Display and privacy", "Account", "Help")
    androidx.activity.compose.BackHandler(enabled = group != null) { group = null }
    // The open profile's group goes by the profile's own name: "This profile" did not say which.
    val titled = { entry: String -> if (entry == "This profile") model.spreadsheet?.name?.takeIf { it.isNotEmpty() } ?: entry else entry }

    Screen(model, "Settings") {
        val shown = group
        if (shown == null) {
            Hairline()
            for (entry in groups) {
                Entry(titled(entry), figure = "›", strong = true) { group = entry }
                Hairline()
            }
            return@Screen
        }
        Row(Modifier.offset(x = (-10).dp)) { QuietButton("‹ Settings") { group = null } }
        Text(titled(shown), color = Ink.text, maxLines = 1, fontSize = 24.sp, fontFamily = Display, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.4).sp,
             modifier = Modifier.padding(bottom = 22.dp))
        if (shown == "Profiles") {
        if (model.sample) Part("Sample data") {
            Words("This is a made-up portfolio that comes with the app, so that you can look around before signing in. Nothing in it can be changed, and nothing is sent anywhere.")
            Aside("Sign in with Google to start your own") { model.leaveSample() }
        }
        if (!model.sample) Part("Profiles") {
            Words("Each profile is its own spreadsheet in your Google Drive, with its own holdings and history.")
            Column {
                Hairline()
                for (sheet in model.profiles) {
                    val current = sheet.id == model.spreadsheet?.id
                    Row(Modifier.fillMaxWidth().padding(top = 10.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        ProfileTile(sheet, 32.dp)
                        Column {
                            Text(sheet.name.ifEmpty { "Untitled" }, color = Ink.text, fontSize = 14.sp, fontWeight = FontWeight.Medium)
                            if (current) Text(if (model.viewOnly) "Open now · view only" else "Open now", color = Ink.muted, fontSize = 12.sp)
                        }
                    }
                    Row(Modifier.offset(x = (-10).dp).padding(bottom = 4.dp)) {
                        if (!current) QuietButton("Switch to it", strong = true) { model.open(sheet) }
                        if (current && sheet.url.isNotEmpty()) QuietButton("Open in Google Sheets") { visit(sheet.url) }
                        if (!current) QuietButton("Hide") { model.removeProfile(sheet) }
                    }
                    Hairline()
                }
            }
            if (!model.development) {
                Row(Modifier.offset(x = (-10).dp)) {
                    QuietButton("New profile", strong = true) { model.startNewSpreadsheet() }
                    QuietButton("Look in your Drive for others") { model.refreshProfiles() }
                }
                // A Coffee Can spreadsheet somebody shared in Google Sheets: Google asks the user to choose it, which lets the app open it.
                Row(Modifier.offset(x = (-10).dp)) { QuietButton("Open one shared with you") { model.openShared() } }
                model.sharingProblem?.let { Text(it, color = Ink.alert, fontSize = 13.sp, lineHeight = 18.sp) }
            }
            if (model.removedProfiles.isNotEmpty()) {
                val count = model.removedProfiles.size
                Words("$count profile${if (count == 1) "" else "s"} hidden in this app. The spreadsheet${if (count == 1) " is" else "s are"} still in your Drive.")
                Aside("Show again", strong = false) { model.restoreRemovedProfiles() }
            }
        }
        }
        if (shown == "This profile" && (model.sample || !model.viewOnly)) {
            val name = model.spreadsheet?.name?.takeIf { it.isNotEmpty() } ?: "Untitled"
            Part("Sharing") { SharingPart(model, name) }
            // The sample has sharing alone, to try and to show: nothing of it can be changed or deleted.
            if (!model.sample) {
                Part("Accounts and owners") {
                    Words("Where things are held, who owns them and how they are taxed.")
                    Aside("Manage accounts and owners") { model.show("Accounts") }
                }
                DangerZone(model, name)
            }
        }
        // A copy out of the app, for anyone who can see it: a viewer's too.
        // Bringing an account in from its broker's or bank's file: not a viewer's, and not in the sample.
        if (shown == "Import and export" && !model.viewOnly && !model.sample) Part("Import") {
            Words("Bring an account in line with a CSV file from your broker or bank: its positions, its transactions, or both. Nothing is written until you agree to it.")
            Aside("Import from a CSV file") { model.openImport() }
        }
        if (shown == "Import and export") Part("Export") { ExportPart(model, view) }
        if (shown == "Display and privacy") {
        Part("Display") {
            Label("Appearance")
            Chips { for ((key, title) in Appearance.choices) Chip(title, key == Appearance.choice) { Appearance.set(key, context) } }
            Label("Look")
            // A small picture of each, so that it is seen before it is chosen.
            androidx.compose.foundation.layout.FlowRow(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                for (look in Look.entries) LookPreview(look, look == Look.current) { Look.set(look, context) }
            }
            // Kept in the spreadsheet, so not a viewer's to choose.
            if (!model.viewOnly) {
                Label("Show amounts in")
                Chips { for (code in CommonCurrencies) Chip(code, code == view.viewCurrency) { model.setViewCurrency(code) } }
            }
            Label("Dates in the app")
            Chips {
                for (style in Dates.Style.entries) Chip(style.example, model.dateStyle == style) { model.setDates(style) }
            }
            Label("Balances")
            Chips {
                Chip("Shown", !model.hideBalances) { model.hideBalances = false }
                Chip("Hidden", model.hideBalances) { model.hideBalances = true }
            }
            Words("Hidden, amounts and quantities are written as dots; percentages stay.")
        }
        Part("Privacy") {
            Label("Lock the app")
            Chips {
                Chip("Off", !Lock.enabled) { Lock.set(false, context) }
                Chip("Fingerprint, face or screen lock", Lock.enabled) { Lock.set(true, context) }
            }
            if (Lock.enabled) Aside("Lock now", strong = false) { Lock.lock() }
            Words("Asked for when the app opens and after five minutes in the background.")
            Lock.problem?.let { Text(it, color = Ink.alert, fontSize = 12.sp) }
        }
        Part("Review") {
            Label("Ask me about payments I have not recorded")
            Chips {
                Chip("On", model.paymentPrompts) { model.setPrompts(true) }
                Chip("Off", !model.paymentPrompts) { model.setPrompts(false) }
            }
            Words("The Review page asks what arrived of the dividends, interest and rent that were due. Where a holding's earlier payments come at a regular pace, it asks the day after the next one was due; otherwise once the month is over. The rest of the Review page is not affected.")
        }
        }
        if (shown == "Account") {
        if (License.state is LicenseState.Trial || License.state == LicenseState.Expired) {
            Part("Purchase") {
                Words(if (License.readOnly) "Your free trial has ended. The app is read-only until it is unlocked with a one-time purchase."
                      else "You are on the free trial. A one-time purchase unlocks the app for good, on every Android device on your Google account.")
                Row(Modifier.offset(x = (-10).dp)) {
                    QuietButton("Unlock Coffee Can", strong = true) { License.offering = true }
                    QuietButton("Restore purchase") { License.restore() }
                    QuietButton("Redeem a code") { License.redeemCode(context) }
                }
                License.problem?.let { if (!License.offering) Text(it, color = Ink.alert, fontSize = 12.sp) }
            }
        }
        if (!model.sample) Part("Google account") {
            Words(if (model.development) "A development run, on the command line tool's sign-in." else "Signed in with your Google account.")
            if (!model.development) {
                if (confirmingSignOut) {
                    Label("Sign out on this device? Your spreadsheets stay as they are.")
                    Row(Modifier.offset(x = (-10).dp)) {
                        QuietButton("Sign out", strong = true) { model.signOut() }
                        QuietButton("Stay signed in") { confirmingSignOut = false }
                    }
                } else {
                    Aside("Sign out", strong = false) { confirmingSignOut = true }
                }
            }
            // No account of the app's own: what can be withdrawn is its access, at Google. As on Apple.
            Words("Coffee Can has no account of its own. To take away its access to your Google account, on every device, remove it at Google. Your spreadsheets stay in your Drive.")
            Aside("Remove Coffee Can's access at Google", strong = false) { visit("https://myaccount.google.com/permissions") }
        }
        }
        if (shown == "Help") Part("Help") {
            Words("Found something wrong, or missing something? The support page says where to report a bug, ask for a feature or write to us. It opens in your browser; nothing from your spreadsheet is sent.")
            Row(Modifier.offset(x = (-10).dp)) {
                QuietButton("Help and support", strong = true) { visit("https://getcoffeecan.com/support") }
                QuietButton("Privacy policy") { visit("https://getcoffeecan.com/privacy") }
                QuietButton("Terms") { visit("https://getcoffeecan.com/terms") }
            }
        }
    }
}

// MARK: Looks

/**
 * A small picture of a look, to choose it by: its paper, a figure in its type, a few lines in its inks and its button,
 * with its name under it. Drawn in the look's own colours, whichever look the app is in. As LookPreview in Theme.swift.
 */
@OptIn(androidx.compose.foundation.layout.ExperimentalLayoutApi::class)
@Composable
private fun LookPreview(look: Look, selected: Boolean, choose: () -> Unit) {
    val palette = if (Appearance.dark) look.dark else look.light
    Column(Modifier.clickable(onClick = choose), verticalArrangement = Arrangement.spacedBy(7.dp)) {
        Column(Modifier.size(width = 148.dp, height = 108.dp).clip(RoundedCornerShape(10.dp)).background(palette.background)
                .border(if (selected) 2.dp else 1.dp, if (selected) Ink.text else Ink.line, RoundedCornerShape(10.dp)).padding(11.dp)) {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                Box(Modifier.size(width = 34.dp, height = 3.dp).clip(RoundedCornerShape(2.dp)).background(palette.muted))
                Box(Modifier.size(width = 30.dp, height = 12.dp).clip(RoundedCornerShape(50)).background(palette.accent))
            }
            Text("1,552,644", color = palette.text, fontSize = 19.sp, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.5).sp, maxLines = 1,
                 fontFamily = if (look.serif) androidx.compose.ui.text.font.FontFamily.Serif else null)
            Text("+624,510", color = palette.up, fontSize = 9.sp, fontWeight = FontWeight.Medium, lineHeight = 10.sp)
            Spacer(Modifier.height(6.dp))
            for (row in 0..1) {
                Box(Modifier.fillMaxWidth().height(1.dp).background(palette.line))
                Row(Modifier.fillMaxWidth().padding(vertical = 5.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    Box(Modifier.size(11.dp).clip(RoundedCornerShape(3.dp)).background(palette.surface))
                    Box(Modifier.size(width = if (row == 0) 42.dp else 56.dp, height = 3.dp).clip(RoundedCornerShape(2.dp)).background(palette.text))
                    Spacer(Modifier.weight(1f))
                    Box(Modifier.size(width = 26.dp, height = 3.dp).clip(RoundedCornerShape(2.dp)).background(palette.muted))
                }
            }
        }
        Text(look.title + if (selected) "  ✓" else "", color = if (selected) Ink.text else Ink.muted, fontSize = 12.sp, fontWeight = FontWeight.Medium,
             modifier = Modifier.padding(start = 2.dp))
    }
}

// MARK: Sharing

/** What Google's email to the person carries, so that they know where to open it. */
private const val ShareNote = "I'm sharing my Coffee Can portfolio with you. To open it in the app: get Coffee Can at getcoffeecan.com, sign in with this Google account, and choose \"Open one shared with you\"."

/**
 * Sharing the open profile's spreadsheet from the app, as Sharing.swift does: the app adds a person as a viewer
 * or an editor, Google emails them in the user's name. Only people are added here, never a link for anyone.
 */
@Composable
private fun SharingPart(model: AppModel, profile: String) {
    val scope = rememberCoroutineScope()
    var sharing by remember { mutableStateOf<Sharing?>(null) }
    var email by remember { mutableStateOf("") }
    var role by remember { mutableStateOf(ShareRole.VIEWER) }
    var working by remember { mutableStateOf(false) }
    var problem by remember { mutableStateOf<String?>(null) }
    var said by remember { mutableStateOf<String?>(null) }

    LaunchedEffect(model.spreadsheet?.id) {
        sharing = null; problem = null; said = null
        try { sharing = model.sharing() } catch (error: Throwable) { problem = words(error) }
    }
    fun change(then: String? = null, work: suspend () -> Sharing) {
        if (working) return
        working = true; problem = null; said = null
        scope.launch {
            try { sharing = work(); said = then } catch (error: Throwable) { problem = words(error) }
            working = false
        }
    }
    val invite = {
        val address = email.trim()
        val picked = role
        if (address.isNotEmpty()) change(if (model.sample) "Sample data: nobody was emailed. With your own portfolio Google emails $address, and in Coffee Can they choose \"Open one shared with you\"."
                                         else "Google has emailed $address. In Coffee Can they choose \"Open one shared with you\".") {
            model.share(address, picked, ShareNote).also { email = "" }
        }
    }

    val now = sharing
    Words(if (now?.canShare == false) "Only somebody who may share $profile can change who sees it."
          else "Share $profile with somebody's Google account. They see the whole spreadsheet, every owner's holdings, in their own Coffee Can.")
    if (now != null && now.people.isNotEmpty()) Column {
        Hairline()
        for (person in now.people) {
            val name = person.name.ifEmpty { person.email }
            val what = when (person.role) {
                ShareRole.OWNER -> "Owner"
                ShareRole.EDITOR -> "Editor: can change it"
                ShareRole.VIEWER -> "Viewer: can only look"
            }
            Column(Modifier.fillMaxWidth().padding(top = 10.dp, bottom = 4.dp)) {
                Text(if (person.me) "$name (you)" else name, color = Ink.text, fontSize = 14.sp, fontWeight = FontWeight.Medium)
                Text(if (person.email.isEmpty() || person.email == person.name) what else "${person.email}  ·  $what", color = Ink.muted, fontSize = 12.sp)
                if (now.canShare && person.role != ShareRole.OWNER && !person.me) Row(Modifier.offset(x = (-10).dp)) {
                    if (person.person) QuietButton(if (person.role == ShareRole.VIEWER) "Make editor" else "Make viewer") {
                        change { model.setShareRole(person.id, if (person.role == ShareRole.VIEWER) ShareRole.EDITOR else ShareRole.VIEWER) }
                    }
                    QuietButton("Remove") { change { model.unshare(person.id) } }
                }
            }
            Hairline()
        }
    }
    if (now?.canShare == true) {
        Field("", email, prompt = "Their Google account's email") { email = it }
        Chips {
            Chip("Viewer", role == ShareRole.VIEWER) { role = ShareRole.VIEWER }
            Chip("Editor", role == ShareRole.EDITOR) { role = ShareRole.EDITOR }
        }
        PrimaryButton(if (working) "Sharing" else "Share", enabled = !working && email.isNotBlank(), action = invite)
    }
    problem?.let { Text(it, color = Ink.alert, fontSize = 12.sp, lineHeight = 17.sp) }
        ?: said?.let { Text(it, color = Ink.muted, fontSize = 12.sp, lineHeight = 17.sp) }
}

/** Deleting the open profile for good: its name typed first, so that it is meant. In a light red border. */
@Composable
private fun DangerZone(model: AppModel, name: String) {
    val scope = rememberCoroutineScope()
    var typed by remember { mutableStateOf("") }
    var deleting by remember { mutableStateOf(false) }
    var problem by remember { mutableStateOf<String?>(null) }
    val meant = !deleting && typed.trim() == name
    Column(Modifier.fillMaxWidth().padding(bottom = 34.dp).border(1.dp, Ink.alert.copy(alpha = 0.35f), RoundedCornerShape(10.dp)).padding(16.dp),
           verticalArrangement = Arrangement.spacedBy(14.dp)) {
        Text("Danger zone", color = Ink.text, fontSize = 20.sp, fontFamily = Display, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.3).sp)
        // The name in bold: it is what has to be typed.
        Text(buildAnnotatedString {
            append("Delete ")
            withStyle(SpanStyle(color = Ink.text, fontWeight = FontWeight.Bold)) { append(name) }
            append(": its spreadsheet, with every holding and all its history, goes to the trash of your Google Drive, for everybody it is shared with too. Google keeps it there for 30 days.")
        }, color = Ink.muted, fontSize = 13.sp, lineHeight = 18.sp)
        Field("", typed, prompt = "Type $name to delete it") { typed = it }
        Text(if (deleting) "Deleting" else "Delete this profile", color = if (meant) Ink.alert else Ink.faint, fontSize = 14.sp, fontWeight = FontWeight.Medium,
             modifier = Modifier.offset(x = (-10).dp).clip(RoundedCornerShape(8.dp)).clickable(enabled = meant) {
                 deleting = true; problem = null
                 scope.launch {
                     try { model.deleteOpenProfile(); typed = "" } catch (error: Throwable) { problem = words(error) }
                     deleting = false
                 }
             }.padding(horizontal = 10.dp, vertical = 8.dp))
        problem?.let { Text(it, color = Ink.alert, fontSize = 12.sp, lineHeight = 17.sp) }
    }
}

// MARK: Accounts

@Composable
fun AccountsPage(model: AppModel, view: PortfolioView) {
    var adding by remember { mutableStateOf(false) }
    Screen(model, "Accounts and owners") {
        Words("An account is where things are held, such as a brokerage or a pension. Everything in it belongs to its owner and is taxed the same way. Put a lot in an account from the holding it belongs to.")
        Spacer(Modifier.height(18.dp))
        if (view.accounts.isEmpty() && !adding) Text("No accounts yet.", color = Ink.muted, fontSize = 14.sp)
        for (account in view.accounts) {
            AccountRow(model, account, view.byAccount.firstOrNull { it.label == account.name }?.value)
        }
        Spacer(Modifier.height(8.dp))
        if (adding) NewAccountForm(model) { adding = false } else Aside("Add an account") { adding = true }
    }
}

/** One account: a summary line that opens into its fields. */
@Composable
private fun AccountRow(model: AppModel, account: AccountView, value: Double?) {
    val stamp = "${account.id}|${account.name}|${account.owner}|${account.taxTreatment}"
    var open by remember(account.id) { mutableStateOf(false) }
    var name by remember(stamp) { mutableStateOf(account.name) }
    var owner by remember(stamp) { mutableStateOf(account.owner) }
    var treatment by remember(stamp) { mutableStateOf(account.taxTreatment) }
    var saving by remember { mutableStateOf(false) }
    var problem by remember { mutableStateOf<String?>(null) }
    var confirmingDelete by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val changed = name != account.name || owner != account.owner || treatment != account.taxTreatment
    val run = { work: suspend () -> Unit ->
        saving = true
        problem = null
        scope.launch {
            try {
                work()
            } catch (error: Exception) {
                problem = words(error)
            }
            saving = false
            confirmingDelete = false
        }
        Unit
    }
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Row(Modifier.fillMaxWidth().clickable { open = !open }.padding(top = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(account.name, color = Ink.text, fontSize = 15.sp, fontWeight = FontWeight.Medium)
                Text(listOf(account.owner.ifEmpty { "No owner set" }, account.taxTreatment).filter { it.isNotEmpty() }.joinToString("  ·  "), color = Ink.muted, fontSize = 12.sp)
            }
            Text(Format.money(value), color = if (value == null) Ink.faint else Ink.text, fontSize = 15.sp)
        }
        if (open) {
            Field("Account name", name) { name = it }
            Suggesting("Owner", owner, model.view?.owners ?: emptyList(), "Who owns what is in it") { owner = it }
            TaxTreatmentPicker(treatment) { treatment = it }
            problem?.let { Text(it, color = Ink.alert, fontSize = 13.sp) }
            Row(verticalAlignment = Alignment.CenterVertically) {
                Row(Modifier.weight(1f).offset(x = (-10).dp)) {
                    if (confirmingDelete) {
                        QuietButton("Delete this account", strong = true) { run { model.deleteAccount(account.id) } }
                        QuietButton("Keep") { confirmingDelete = false }
                    } else if (!saving) {
                        QuietButton("Delete") { confirmingDelete = true }
                    }
                }
                PrimaryButton(if (saving) "Saving" else "Save", enabled = !saving && changed) {
                    run {
                        model.updateAccount(account.id, AccountChanges(
                            if (name != account.name) name else null, if (owner != account.owner) owner else null,
                            if (treatment != account.taxTreatment) treatment else null))
                    }
                }
            }
        }
        Hairline()
    }
}
