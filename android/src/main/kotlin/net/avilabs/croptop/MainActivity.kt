package net.avilabs.croptop

import android.content.Intent
import android.content.res.Configuration
import android.os.Bundle
import android.view.KeyEvent
import android.view.KeyboardShortcutGroup
import android.view.KeyboardShortcutInfo
import android.view.Menu
import android.view.View
import android.view.ViewTreeObserver
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect

class MainActivity : ComponentActivity() {
    private val app get() = application as CropTopApp

    /** What the screen does with Ctrl and a key, once it's there. */
    var shortcuts = emptyList<Shortcut>()

    /** What another app opened or shared with this one, until it's taken. */
    private var untaken: Intent? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        // Android gives an old one again to a screen that comes back.
        if (savedInstanceState == null && intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY == 0) untaken = intent
        setContent {
            val model = app.model ?: return@setContent
            // Runs before anything in the screen does.
            DisposableEffect(model) {
                model.begin(savedInstanceState?.getBundle(KEPT))
                onDispose { }
            }
            Look { Screen(model, this) }
            LaunchedEffect(model) {
                takeIntent()
                model.reports.lookForCrash()
            }
        }
        waitForModel()
    }

    /** Android shows the icon until something is drawn, which is better than an empty screen. */
    private fun waitForModel() {
        val content = findViewById<View>(android.R.id.content)
        content.viewTreeObserver.addOnPreDrawListener(object : ViewTreeObserver.OnPreDrawListener {
            override fun onPreDraw(): Boolean {
                if (app.model == null) return false
                content.viewTreeObserver.removeOnPreDrawListener(this)
                return true
            }
        })
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        untaken = intent
        takeIntent()
    }

    /** Once by the first screen, if the model isn't there yet. */
    private fun takeIntent() {
        val model = app.model ?: return
        untaken?.let { take(it, model) }
        untaken = null
    }

    /** The system's icons have to be seen on the light and on the dark. */
    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        enableEdgeToEdge()
    }

    override fun onStart() {
        super.onStart()
        app.model?.reports?.cameToFront()
    }

    override fun onStop() {
        super.onStop()
        app.model?.core?.rest()
    }

    override fun onSaveInstanceState(outState: Bundle) {
        super.onSaveInstanceState(outState)
        app.model?.let { model -> outState.putBundle(KEPT, Bundle().also(model::keep)) }
    }

    // Keyboards

    override fun onKeyShortcut(keyCode: Int, event: KeyEvent): Boolean {
        val shortcut = shortcuts.find { it.key == keyCode && event.hasModifiers(KeyEvent.META_CTRL_ON) }
        shortcut?.act?.invoke()
        return shortcut != null || super.onKeyShortcut(keyCode, event)
    }

    /** The list that Android shows for the key with its sign and "/". */
    override fun onProvideKeyboardShortcuts(data: MutableList<KeyboardShortcutGroup>, menu: Menu?, deviceId: Int) {
        super.onProvideKeyboardShortcuts(data, menu, deviceId)
        data += KeyboardShortcutGroup(BuildConfig.APP_NAME, shortcuts.map { KeyboardShortcutInfo(it.name, it.key, KeyEvent.META_CTRL_ON) })
    }

    private companion object {
        const val KEPT = "kept"
    }
}

class Shortcut(val key: Int, val name: String, val act: () -> Unit)
