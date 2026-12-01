// Development stand-in for real sign-in.
//
// Reads the token file the Rust CLI writes (`coffeecan auth`) and refreshes it
// with the OAuth client in credentials.json. scripts/run-android.sh copies
// both, with current-sheet.json, into the app's own files/dev folder on the
// emulator. The real app signs in itself; nothing here ships to a user.

package app.coffeecan

import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.net.URLEncoder
import org.json.JSONObject
import uniffi.coffeecan.AccessTokens
import uniffi.coffeecan.CoffeeCanException

class DevTokens(private val directory: File) : AccessTokens {
    /** Whether the development files are there at all. */
    val present: Boolean get() = File(directory, "token.json").exists()

    /** The spreadsheet the CLI last created or selected. */
    fun currentSpreadsheetId(): String? =
        runCatching { JSONObject(File(directory, "current-sheet.json").readText()).getString("id") }.getOrNull()

    @Synchronized
    override fun accessToken(): String {
        val file = File(directory, "token.json")
        val stored = runCatching { JSONObject(file.readText()) }.getOrNull()
            ?: throw CoffeeCanException.Auth("Not signed in. Run `coffeecan auth`, then scripts/run-android.sh.")
        if (stored.optLong("expires_at") < System.currentTimeMillis() / 1000 + 60) {
            val (token, lifetime) = refresh(stored.optString("refresh_token"))
            stored.put("access_token", token)
            stored.put("expires_at", System.currentTimeMillis() / 1000 + lifetime)
            file.writeText(stored.toString(2))
        }
        return stored.optString("access_token").ifEmpty {
            throw CoffeeCanException.Auth("The token file has no access token.")
        }
    }

    /** Called by the core from a background thread, so it may wait for the network. */
    private fun refresh(refreshToken: String): Pair<String, Long> {
        // The emulator's network drops a connection now and then: a dropped one is tried again.
        var failure: java.io.IOException? = null
        repeat(3) {
            try {
                return ask(refreshToken)
            } catch (error: java.io.IOException) {
                failure = error
                Thread.sleep(800)
            }
        }
        throw CoffeeCanException.Network("Google could not be reached to renew the sign-in: ${failure?.message}")
    }

    private fun ask(refreshToken: String): Pair<String, Long> {
        val client = runCatching {
            JSONObject(File(directory, "credentials.json").readText()).getJSONObject("installed")
        }.getOrNull() ?: throw CoffeeCanException.Auth("credentials.json is missing or is not a Desktop app client.")
        val form = listOf(
            "client_id" to client.getString("client_id"),
            "client_secret" to client.getString("client_secret"),
            "refresh_token" to refreshToken,
            "grant_type" to "refresh_token",
        ).joinToString("&") { (name, value) -> "$name=${URLEncoder.encode(value, "UTF-8")}" }
        val connection = URL(client.getString("token_uri")).openConnection() as HttpURLConnection
        try {
            connection.requestMethod = "POST"
            connection.doOutput = true
            connection.setRequestProperty("Content-Type", "application/x-www-form-urlencoded")
            connection.outputStream.use { it.write(form.toByteArray()) }
            val ok = connection.responseCode in 200..299
            val body = (if (ok) connection.inputStream else connection.errorStream).bufferedReader().readText()
            val reply = JSONObject(body)
            if (!ok || !reply.has("access_token")) {
                throw CoffeeCanException.Auth(reply.optString("error_description", "The token could not be refreshed."))
            }
            return reply.getString("access_token") to reply.optLong("expires_in", 3600)
        } finally {
            connection.disconnect()
        }
    }
}
