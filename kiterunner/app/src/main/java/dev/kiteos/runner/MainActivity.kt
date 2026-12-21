// Role: single activity — hosts the Compose UI and the view-model that owns the virtual device.
package dev.kiteos.runner

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.viewModels

class MainActivity : ComponentActivity() {
    private val vm: RunnerViewModel by viewModels()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContent {
            KiteTheme {
                KiteApp(vm)
            }
        }
    }
}
