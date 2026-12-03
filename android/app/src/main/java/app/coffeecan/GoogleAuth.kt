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

    /** Asks for access without showing anything, where it was granted before. */
    fun ask(): Grant = try {
        read(Tasks.await(client.authorize(request), 30, TimeUnit.SECONDS))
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

    /** Called by the core from a background thread. Play services refresh the token as needed. */
    override fun accessToken(): String = when (val grant = ask()) {
        is Grant.Granted -> grant.token
        is Grant.NeedsConsent -> throw CoffeeCanException.Auth("Your Google sign-in has expired. Sign in again.")
        is Grant.Refused -> throw CoffeeCanException.Auth(grant.reason)
    }

    /** Asks Google to revoke the grant, as the other apps do: the next sign-in asks again. */
    fun signOut(token: String?) {
        if (token == null) return
        runCatching {
            val connection = java.net.URL("https://oauth2.googleapis.com/revoke").openConnection() as java.net.HttpURLConnection
            connection.requestMethod = "POST"
            connection.doOutput = true
            connection.setRequestProperty("Content-Type", "application/x-www-form-urlencoded")
            connection.outputStream.use { it.write("token=${java.net.URLEncoder.encode(token, "UTF-8")}".toByteArray()) }
            connection.responseCode
            connection.disconnect()
        }
    }

    companion object {
        const val SCOPE = "https://www.googleapis.com/auth/drive.file"
    }
}
