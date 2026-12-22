// Role: single activity — hosts the Compose UI and the view-model that owns the virtual device; edge-to-edge window, hardware keyboard bridge.
package dev.kiteos.runner

import android.os.Build
import android.os.Bundle
import android.view.KeyEvent
import android.view.WindowManager
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.viewModels
import androidx.core.view.WindowCompat

class MainActivity : ComponentActivity() {
    private val vm: RunnerViewModel by viewModels()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        WindowCompat.setDecorFitsSystemWindows(window, false)
        if (Build.VERSION.SDK_INT >= 28) {
            val lp = window.attributes
            lp.layoutInDisplayCutoutMode = WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES
            window.attributes = lp
        }
        setContent {
            KiteTheme {
                KiteApp(vm)
            }
        }
    }

    /** Hardware keyboards type straight into the virtual device while it runs. */
    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        if (vm.showRunner && vm.runState == RunState.RUNNING && event.action == KeyEvent.ACTION_DOWN) {
            when (event.keyCode) {
                KeyEvent.KEYCODE_DEL -> { vm.engine.tapKey(0, 67); return true }
                KeyEvent.KEYCODE_ENTER -> { vm.engine.tapKey(0, 66); return true }
                KeyEvent.KEYCODE_BACK, KeyEvent.KEYCODE_VOLUME_UP, KeyEvent.KEYCODE_VOLUME_DOWN -> {}
                else -> {
                    val ch = event.unicodeChar
                    if (ch > 0 && event.isPrintingKey && !event.isCtrlPressed) {
                        vm.engine.tapKey(1, ch)
                        return true
                    }
                }
            }
        }
        return super.dispatchKeyEvent(event)
    }
}
