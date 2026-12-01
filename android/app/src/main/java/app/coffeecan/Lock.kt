// The app's lock: the device's fingerprint, face or screen lock is asked for
// when the app opens and after five minutes in the background.

package app.coffeecan

import android.content.Context
import androidx.biometric.BiometricManager
import androidx.biometric.BiometricPrompt
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.ContextCompat
import androidx.fragment.app.FragmentActivity

object Lock {
    private const val allowed = BiometricManager.Authenticators.BIOMETRIC_WEAK or BiometricManager.Authenticators.DEVICE_CREDENTIAL
    private const val grace = 5 * 60 * 1000L

    var enabled by mutableStateOf(false)
        private set
    var locked by mutableStateOf(false)
        private set
    var problem by mutableStateOf<String?>(null)
        private set
    private var asking = false
    private var left = 0L

    private fun settings(context: Context) = context.getSharedPreferences("lock", Context.MODE_PRIVATE)

    /** Called when the app opens: a lock that is on starts shut. */
    fun start(context: Context) {
        enabled = settings(context).getBoolean("enabled", false)
        locked = enabled
    }

    fun set(on: Boolean, context: Context) {
        problem = null
        if (on && BiometricManager.from(context).canAuthenticate(allowed) != BiometricManager.BIOMETRIC_SUCCESS) {
            problem = "This device has no screen lock set up. Set one in the device's settings first."
            return
        }
        enabled = on
        settings(context).edit().putBoolean("enabled", on).apply()
    }

    fun lock() {
        if (enabled) locked = true
    }

    /** The app went to the background. */
    fun away() {
        left = System.currentTimeMillis()
    }

    /** The app came back: it locks after five minutes away. */
    fun back() {
        if (enabled && left != 0L && System.currentTimeMillis() - left > grace) locked = true
    }

    fun unlock(activity: FragmentActivity) {
        if (asking) return
        asking = true
        problem = null
        val prompt = BiometricPrompt(activity, ContextCompat.getMainExecutor(activity), object : BiometricPrompt.AuthenticationCallback() {
            override fun onAuthenticationSucceeded(result: BiometricPrompt.AuthenticationResult) {
                asking = false
                locked = false
                left = 0L
            }

            override fun onAuthenticationError(code: Int, message: CharSequence) {
                asking = false
                if (code != BiometricPrompt.ERROR_USER_CANCELED && code != BiometricPrompt.ERROR_CANCELED && code != BiometricPrompt.ERROR_NEGATIVE_BUTTON) {
                    problem = message.toString()
                }
            }
        })
        prompt.authenticate(BiometricPrompt.PromptInfo.Builder().setTitle("Unlock Coffee Can").setAllowedAuthenticators(allowed).build())
    }
}

/** What is shown in place of the app while it is locked. */
@Composable
fun Locked(unlock: () -> Unit) {
    Box(Modifier.fillMaxSize().padding(32.dp), contentAlignment = Alignment.Center) {
        Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(18.dp)) {
            BrandMark(96.dp)
            Text("Coffee Can is locked", color = Ink.text, fontSize = 17.sp)
            PrimaryButton("Unlock", action = unlock)
            Lock.problem?.let { Text(it, color = Ink.alert, fontSize = 13.sp, textAlign = TextAlign.Center) }
        }
    }
}
