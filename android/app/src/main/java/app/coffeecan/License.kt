// The free trial and the one purchase that unlocks the app, as on the iPhone
// and the Mac.
//
// The build on Google Play is free to download and works in full for the
// trial. After it the app still opens and shows everything, and changing
// anything needs the one-time purchase. There is no server: Google Play says
// whether the app has been bought, and the day the trial began is kept on the
// device (and in the device's own backup, so a reinstall does not restart it).
//
// A build from source is not limited: the checks apply only where the build
// sets STORE (the release build type in app/build.gradle.kts).

package app.coffeecan

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.android.billingclient.api.AcknowledgePurchaseParams
import com.android.billingclient.api.BillingClient
import com.android.billingclient.api.BillingClientStateListener
import com.android.billingclient.api.BillingFlowParams
import com.android.billingclient.api.BillingResult
import com.android.billingclient.api.PendingPurchasesParams
import com.android.billingclient.api.ProductDetails
import com.android.billingclient.api.Purchase
import com.android.billingclient.api.QueryProductDetailsParams
import com.android.billingclient.api.QueryPurchasesParams
import java.util.concurrent.TimeUnit

sealed class LicenseState {
    /** Not yet known: nothing is held back while Google Play is being asked. */
    data object Loading : LicenseState()
    data object Unlocked : LicenseState()
    data class Trial(val daysLeft: Int) : LicenseState()
    /** The trial is over and the app has not been bought: read-only. */
    data object Expired : LicenseState()
}

class LicenseError : Exception("Your free trial has ended. Unlock Coffee Can to make changes.")

object License {
    const val productId = "app.coffeecan.unlock"
    const val trialDays = 14

    var state by mutableStateOf<LicenseState>(LicenseState.Unlocked)
        private set
    var product by mutableStateOf<ProductDetails?>(null)
        private set
    /** A purchase or a restore is under way. */
    var busy by mutableStateOf(false)
        private set
    var problem by mutableStateOf<String?>(null)
    /** Whether the purchase screen is up. */
    var offering by mutableStateOf(false)

    /** Whether changes are held back. */
    val readOnly get() = state == LicenseState.Expired

    private var client: BillingClient? = null
    private var context: Context? = null
    /** A state forced for a look at it; Google Play is then left alone. */
    private var forced = false

    /** Called before anything is written. Past the trial it puts up the purchase screen and refuses. */
    fun requireUnlocked() {
        if (!readOnly) return
        offering = true
        throw LicenseError()
    }

    /**
     * Called once when the app opens. `force` is development only: trial, expired or unlocked shows that state,
     * and purchase opens the screen.
     */
    fun start(context: Context, development: Boolean, force: String?) {
        this.context = context.applicationContext
        when (force) {
            "trial", "purchase" -> state = LicenseState.Trial(9)
            "expired" -> state = LicenseState.Expired
            "unlocked" -> state = LicenseState.Unlocked
        }
        if (force != null) {
            forced = true
            offering = force == "purchase"
            return
        }
        // A build from source, and a development run on the dev sheet, is not a customer.
        if (!BuildConfig.STORE || development) return
        state = LicenseState.Loading
        connect { refresh() }
    }

    private fun connect(then: () -> Unit) {
        val context = context ?: return
        val existing = client
        if (existing != null && existing.isReady) return then()
        val made = existing ?: BillingClient.newBuilder(context)
            .setListener { result, purchases -> bought(result, purchases) }
            .enablePendingPurchases(PendingPurchasesParams.newBuilder().enableOneTimeProducts().build())
            .build().also { client = it }
        made.startConnection(object : BillingClientStateListener {
            override fun onBillingSetupFinished(result: BillingResult) {
                if (result.responseCode == BillingClient.BillingResponseCode.OK) then() else unanswered()
            }

            override fun onBillingServiceDisconnected() {}
        })
    }

    /** Google Play gave no answer: the trial clock decides, so nobody is locked out by a dropped connection. */
    private fun unanswered() {
        if (state == LicenseState.Loading) state = byTrial()
    }

    // MARK: State

    /** Asks Google Play what this account has bought, and for the product's price. */
    fun refresh() {
        val client = client ?: return
        val wanted = QueryProductDetailsParams.newBuilder().setProductList(listOf(
            QueryProductDetailsParams.Product.newBuilder().setProductId(productId).setProductType(BillingClient.ProductType.INAPP).build())).build()
        client.queryProductDetailsAsync(wanted) { _, found -> product = found.productDetailsList.firstOrNull() }
        client.queryPurchasesAsync(QueryPurchasesParams.newBuilder().setProductType(BillingClient.ProductType.INAPP).build()) { result, purchases ->
            if (result.responseCode != BillingClient.BillingResponseCode.OK) return@queryPurchasesAsync unanswered()
            settle(purchases)
        }
    }

    private fun settle(purchases: List<Purchase>) {
        val mine = purchases.firstOrNull { productId in it.products && it.purchaseState == Purchase.PurchaseState.PURCHASED }
        if (mine == null) {
            if (purchases.any { productId in it.products && it.purchaseState == Purchase.PurchaseState.PENDING }) {
                problem = "The purchase is waiting for approval. The app unlocks by itself when it goes through."
            }
            state = byTrial()
            return
        }
        // Google refunds a purchase that is not acknowledged within three days.
        if (!mine.isAcknowledged) {
            client?.acknowledgePurchase(AcknowledgePurchaseParams.newBuilder().setPurchaseToken(mine.purchaseToken).build()) {}
        }
        state = LicenseState.Unlocked
        offering = false
        problem = null
    }

    /** Where the trial stands: it began the day the app was first opened on this device or one it was restored from. */
    private fun byTrial(): LicenseState {
        val settings = context?.getSharedPreferences("license", Context.MODE_PRIVATE) ?: return LicenseState.Unlocked
        var start = settings.getLong("trial_start", 0L)
        if (start == 0L) {
            start = System.currentTimeMillis()
            settings.edit().putLong("trial_start", start).apply()
        }
        val left = trialDays - TimeUnit.MILLISECONDS.toDays(System.currentTimeMillis() - start).toInt()
        return if (left > 0) LicenseState.Trial(left) else LicenseState.Expired
    }

    // MARK: Buying

    fun purchase(activity: Activity) {
        if (forced) {
            problem = "This is a look at the screen only: nothing can be bought in a development run."
            return
        }
        busy = true
        problem = null
        connect {
            val details = product
            if (details == null) {
                busy = false
                problem = "Google Play could not be reached. Try again in a moment."
                refresh()
                return@connect
            }
            val flow = BillingFlowParams.newBuilder().setProductDetailsParamsList(listOf(
                BillingFlowParams.ProductDetailsParams.newBuilder().setProductDetails(details).build())).build()
            val result = client?.launchBillingFlow(activity, flow)
            if (result?.responseCode != BillingClient.BillingResponseCode.OK) {
                busy = false
                problem = "Google Play could not start the purchase. Try again in a moment."
            }
        }
    }

    /** Google Play's answer to a purchase. */
    private fun bought(result: BillingResult, purchases: List<Purchase>?) {
        busy = false
        when (result.responseCode) {
            BillingClient.BillingResponseCode.OK -> settle(purchases ?: emptyList())
            BillingClient.BillingResponseCode.USER_CANCELED -> {}
            BillingClient.BillingResponseCode.ITEM_ALREADY_OWNED -> refresh()
            else -> problem = "The purchase did not go through. Nothing was charged."
        }
    }

    /** Asks Google Play again what this account has bought. */
    fun restore() {
        if (forced) return
        busy = true
        problem = null
        connect {
            client?.queryPurchasesAsync(QueryPurchasesParams.newBuilder().setProductType(BillingClient.ProductType.INAPP).build()) { result, purchases ->
                busy = false
                if (result.responseCode != BillingClient.BillingResponseCode.OK) {
                    problem = "Google Play could not be reached. Try again in a moment."
                    return@queryPurchasesAsync
                }
                settle(purchases)
                if (state != LicenseState.Unlocked && problem == null) problem = "No purchase of Coffee Can was found for this Google account."
            }
        }
    }

    /** Opens Google Play's own page for redeeming a code: what it grants arrives as a purchase and unlocks the app. */
    fun redeemCode(context: Context) {
        runCatching { context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("https://play.google.com/redeem")).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
    }
}

/** One quiet line at the top of a page while the app is on trial or past it. */
@Composable
fun LicenseLine() {
    val (text, strong) = when (val state = License.state) {
        is LicenseState.Trial -> "Free trial: ${state.daysLeft} day${if (state.daysLeft == 1) "" else "s"} left." to false
        LicenseState.Expired -> "Your free trial has ended. Everything is still here to read; changes need the app unlocked." to true
        else -> return
    }
    Column(Modifier.padding(bottom = 10.dp)) {
        Text(text, color = if (strong) Ink.text else Ink.muted, fontSize = 13.sp)
        Aside("Unlock Coffee Can") { License.offering = true }
    }
}

/** The purchase screen: what is bought, for how much, and a way to restore. */
@Composable
fun PurchaseScreen(activity: Activity) {
    val context = LocalContext.current
    val close = { License.offering = false }
    androidx.activity.compose.BackHandler(onBack = close)
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(24.dp), verticalArrangement = Arrangement.spacedBy(18.dp)) {
        Row {
            BrandMark(44.dp)
            androidx.compose.foundation.layout.Spacer(Modifier.weight(1f))
            QuietButton("Close", action = close)
        }
        Text(when (val state = License.state) {
            LicenseState.Expired -> "Your free trial has ended"
            is LicenseState.Trial -> "${state.daysLeft} day${if (state.daysLeft == 1) "" else "s"} left in your free trial"
            else -> "Unlock Coffee Can"
        }, color = Ink.text, fontSize = 24.sp, fontFamily = Display, fontWeight = FontWeight.SemiBold, letterSpacing = (-0.4).sp)
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            for (point in listOf(
                "One purchase, yours to keep. No subscription.",
                "It covers every Android device on your Google account.",
                if (License.readOnly) "Until then the app is read-only: your figures stay up to date, and adding or changing anything waits."
                else "After the trial the app becomes read-only until it is unlocked.",
                "Your spreadsheet is yours either way. It stays in your Google Drive.")) {
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    Text("·", color = Ink.faint, fontSize = 14.sp)
                    Text(point, color = Ink.muted, fontSize = 14.sp, lineHeight = 20.sp)
                }
            }
        }
        License.problem?.let { Text(it, color = Ink.alert, fontSize = 13.sp) }
        val price = License.product?.oneTimePurchaseOfferDetails?.formattedPrice
        PrimaryButton(if (License.busy) "Working" else if (price != null) "Unlock for $price" else "Unlock Coffee Can", enabled = !License.busy) { License.purchase(activity) }
        Row(Modifier.offset(x = (-10).dp)) {
            QuietButton("Restore purchase") { if (!License.busy) License.restore() }
            QuietButton("Redeem a code") { License.redeemCode(context) }
            QuietButton(if (License.readOnly) "Keep reading" else "Not now", action = close)
        }
    }
}
