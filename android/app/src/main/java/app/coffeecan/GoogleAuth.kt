// Google sign-in on Android.
//
// The app asks Google Play services for one permission, `drive.file`: the
// files this app created, nothing else in the user's Drive. Play services
// keep the grant and hand out access tokens; the app stores no token itself.
// Which app is asking is settled by its package name and signing key, which
// the Android OAuth client in the Google Cloud project names, so no client id
// or secret is in the code.

package app.coffeecan

import android.app.PendingIntent
import android.content.Context
import com.google.android.gms.auth.api.identity.AuthorizationRequest
import com.google.android.gms.auth.api.identity.AuthorizationResult
import com.google.android.gms.auth.api.identity.Identity
import com.google.android.gms.common.api.ApiException
import com.google.android.gms.common.api.Scope
import com.google.android.gms.tasks.Tasks
import java.util.concurrent.TimeUnit
import uniffi.coffeecan.AccessTokens
import uniffi.coffeecan.CoffeeCanException

/** What asking Google came to. */
sealed class Grant {
    /** Access is granted: the app can go on. */
    data class Granted(val token: String) : Grant()
    /** The user has to say yes on Google's own screen, which this opens. */
    data class NeedsConsent(val screen: PendingIntent) : Grant()
    data class Refused(val reason: String) : Grant()
}

class GoogleSession(context: Context) : AccessTokens {
    private val client = Identity.getAuthorizationClient(context.applicationContext)
    private val request = AuthorizationRequest.builder()
        .setRequestedScopes(listOf(Scope(SCOPE)))
        .build()

    // Google's file picker: the consent screen, followed by a list of the user's spreadsheets to choose from.
    // What is chosen comes within the app's reach, which is how a spreadsheet that somebody else shared with
    // the user can be opened: the permission covers only files the app made or was handed like this.
    private val pickRequest = AuthorizationRequest.builder()
        .setRequestedScopes(listOf(Scope(SCOPE)))
        .setOptOutIncludingGrantedScopes(true)
        .setPrompt(AuthorizationRequest.Prompt.CONSENT)
        .addResourceParameter(AuthorizationRequest.ResourceParameter.PICKER_OAUTH_TRIGGER, "true")
        .addResourceParameter(AuthorizationRequest.ResourceParameter.PICKER_MIMETYPES, "application/vnd.google-apps.spreadsheet")
        .build()

    /** Asks for the picker. Granted with nothing to open means Google showed no list. */
    fun pick(): Grant = try {
        read(Tasks.await(client.authorize(pickRequest), 30, TimeUnit.SECONDS))
    } catch (error: Exception) {
        Grant.Refused(explain(error))
    }

    /** The ids of the spreadsheets chosen in the picker, from what its screen sent back. */
    fun picked(data: android.content.Intent?): List<String> {
        val result = client.getAuthorizationResultFromIntent(data)
        return (result.tokenResponseParams?.getString("picked_file_ids") ?: "").split(",").map { it.trim() }.filter { it.isNotEmpty() }
    }

    // After signing out, which only forgets the sign-in on this device: Google is asked to let the user say which
    // account, or the same one would come straight back and there would be no way to change it.
    private val chooseRequest = AuthorizationRequest.builder()
        .setRequestedScopes(listOf(Scope(SCOPE)))
        .setPrompt(AuthorizationRequest.Prompt.SELECT_ACCOUNT)
        .build()

    /** Asks for access without showing anything, where it was granted before. With `choose`, Google asks which account. */
    fun ask(choose: Boolean = false): Grant = try {
        read(Tasks.await(client.authorize(if (choose) chooseRequest else request), 30, TimeUnit.SECONDS))
    } catch (error: Exception) {
        Grant.Refused(explain(error))
    }

    /** What Google's consent screen sent back when it closed. */
    fun answered(data: android.content.Intent?): Grant = try {
        read(client.getAuthorizationResultFromIntent(data))
    } catch (error: Exception) {
        Grant.Refused(explain(error))
    }

    private fun read(result: AuthorizationResult): Grant {
        val screen = result.pendingIntent
        val token = result.accessToken
        return when {
            result.hasResolution() && screen != null -> Grant.NeedsConsent(screen)
            // Google lets the user untick the permission and still finish.
            !result.grantedScopes.contains(SCOPE) ->
                Grant.Refused("Coffee Can needs permission to use the spreadsheet it creates. Sign in again and leave that box ticked.")
            token != null -> Grant.Granted(token)
            else -> Grant.Refused("Google returned no access.")
        }
    }

    private fun explain(error: Exception): String {
        val cause = (error.cause as? ApiException) ?: (error as? ApiException)
        return when (cause?.statusCode) {
            // 10: the Cloud project has no Android client for this package and signing key.
            10 -> "This build is not registered with Google (developer error 10). It needs an Android OAuth client for its package and signing key."
            7 -> "No connection to Google. Check the network and try again."
            16 -> "Sign-in was not completed."
            null -> error.message ?: "Sign-in failed."
            else -> "Google did not complete the sign-in (${cause.statusCode})."
        }
    }

    /** The token last handed to the core, to be dropped if Google turns it away. */
    @Volatile private var handed: String? = null

    /**
     * Drops the token Play services keep. They hand the same one out until it is an hour old, even after Google has
     * stopped taking it (the permission was withdrawn somewhere else, or given again through the picker): asking
     * again after this gets a new one, or Google's screen where there is no permission any more.
     */
    fun forget() {
        val token = handed ?: return
        handed = null
        runCatching {
            Tasks.await(client.clearToken(com.google.android.gms.auth.api.identity.ClearTokenRequest.builder().setToken(token).build()), 15, TimeUnit.SECONDS)
        }
    }

    /** Called by the core from a background thread. Play services refresh the token as needed. */
    override fun accessToken(): String = when (val grant = ask()) {
        is Grant.Granted -> grant.token.also { handed = it }
        is Grant.NeedsConsent -> throw CoffeeCanException.Auth("Your Google sign-in has expired. Sign in again.")
        is Grant.Refused -> throw CoffeeCanException.Auth(grant.reason)
    }

    /**
     * Signing out is of this device only: the token is dropped here, and Google is not asked to withdraw the
     * permission. That would withdraw it for every device signed in with the same account (a household's other
     * phones and Macs), and with it the spreadsheets other people shared. Withdrawing it altogether is done at
     * myaccount.google.com/permissions.
     */
    fun signOut() {
        forget()
    }

    companion object {
        const val SCOPE = "https://www.googleapis.com/auth/drive.file"
    }
}
