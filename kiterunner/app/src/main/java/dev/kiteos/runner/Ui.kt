// Role: Jetpack Compose UI — ROM library screen, full-screen virtual device, device profiles menu, host controls, log console.
@file:OptIn(androidx.compose.ui.ExperimentalComposeUiApi::class)

package dev.kiteos.runner

import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.WindowManager
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.systemBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.pointerInteropFilter
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import java.text.DateFormat
import java.util.Date

private val Ink = Color(0xFF12131F)
private val Panel = Color(0xFF1B1C2E)
private val PanelHi = Color(0xFF26283F)
private val Kite = Color(0xFFF2A33A)
private val Soft = Color(0xFFB9BBD6)

@Composable
fun KiteTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = darkColorScheme(
            primary = Kite,
            onPrimary = Color(0xFF1B1C2E),
            background = Ink,
            surface = Panel,
            surfaceVariant = PanelHi,
            onSurface = Color(0xFFE8E9F5),
            onBackground = Color(0xFFE8E9F5),
            secondary = Color(0xFF6C7BFF),
        ),
        content = content,
    )
}

@Composable
fun KiteApp(vm: RunnerViewModel) {
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri -> if (uri != null) vm.importUri(uri) }
    Box(Modifier.fillMaxSize().background(if (vm.showRunner) Color.Black else Ink).then(if (vm.showRunner) Modifier else Modifier.systemBarsPadding())) {
        if (vm.showRunner) RunnerScreen(vm) else HomeScreen(vm) { picker.launch(arrayOf("application/zip", "application/octet-stream", "*/*")) }
        vm.notice?.let { n ->
            Card(
                Modifier.align(Alignment.BottomCenter).padding(16.dp).fillMaxWidth().clickable { vm.notice = null },
                colors = CardDefaults.cardColors(containerColor = PanelHi),
                border = BorderStroke(1.dp, Kite),
            ) { Text(n + "\n(tap to dismiss)", Modifier.padding(14.dp), fontSize = 13.sp) }
        }
    }
}

// =============================================================== library

@Composable
fun HomeScreen(vm: RunnerViewModel, onPick: () -> Unit) {
    var pathDialog by remember { mutableStateOf(false) }
    LazyColumn(Modifier.fillMaxSize(), contentPadding = PaddingValues(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        item {
            Text("KiteRunner", fontSize = 30.sp, fontWeight = FontWeight.Bold, color = Kite)
            Text("A universal virtual device for KiteOS: pick a ROM, pick a screen profile, boot full-screen.", color = Soft, fontSize = 14.sp)
        }
        item {
            Card(colors = CardDefaults.cardColors(containerColor = Panel), shape = RoundedCornerShape(22.dp)) {
                Column(Modifier.padding(18.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Text("Load a ROM", fontWeight = FontWeight.SemiBold, fontSize = 18.sp)
                    Text(
                        "Pick the kiteos-<version>.zip built by CI. It is validated (manifest, SHA-256, system image) before anything runs. Both full and userland ROMs boot here.",
                        fontSize = 13.sp, color = Soft,
                    )
                    Button(onClick = onPick, modifier = Modifier.fillMaxWidth()) { Text("Choose KiteOS ZIP…") }
                    OutlinedButton(onClick = { pathDialog = true }, modifier = Modifier.fillMaxWidth()) { Text("Open from path (root)…") }
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        val r = vm.rootAvailable
                        Text(
                            when (r) {
                                null -> "Root: not checked"
                                true -> "Root: available"
                                false -> "Root: not available"
                            },
                            color = Soft, fontSize = 13.sp, modifier = Modifier.weight(1f),
                        )
                        TextButton(onClick = { vm.checkRoot() }) { Text("Check root") }
                    }
                }
            }
        }
        if (vm.roms.isEmpty()) {
            item { Text("No ROM imported yet.", color = Soft, modifier = Modifier.padding(8.dp)) }
        }
        items(vm.roms, key = { it.id }) { rom -> RomCard(vm, rom) }
    }
    if (pathDialog) PathDialog(onDismiss = { pathDialog = false }) { vm.importPath(it); pathDialog = false }
}

@Composable
private fun PathDialog(onDismiss: () -> Unit, onOk: (String) -> Unit) {
    var p by remember { mutableStateOf("/sdcard/Download/") }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("ROM path") },
        text = {
            Column {
                Text("Absolute path of the ZIP. If the app cannot read it, it asks for root (su).", fontSize = 13.sp, color = Soft)
                OutlinedTextField(value = p, onValueChange = { p = it }, singleLine = true, modifier = Modifier.fillMaxWidth().padding(top = 8.dp))
            }
        },
        confirmButton = { TextButton(onClick = { onOk(p) }) { Text("Import") } },
        dismissButton = { TextButton(onClick = onDismiss) { Text("Cancel") } },
    )
}

@Composable
private fun RomCard(vm: RunnerViewModel, e: RomEntry) {
    Card(colors = CardDefaults.cardColors(containerColor = Panel), shape = RoundedCornerShape(22.dp)) {
        Column(Modifier.padding(18.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Text("KiteOS ${e.info.version}", fontWeight = FontWeight.Bold, fontSize = 18.sp)
            Text(e.name, color = Soft, fontSize = 12.sp)
            val kind = if (e.info.kind == "full") "full ROM" else "userland ROM"
            Text("$kind · ${e.info.apps} apps · ${e.size / 1024} KiB" + if (e.info.hasKernel) " · aarch64 kernel included" else "", fontSize = 13.sp)
            Text("Imported ${DateFormat.getDateTimeInstance(DateFormat.MEDIUM, DateFormat.SHORT).format(Date(e.addedAt))}", color = Soft, fontSize = 12.sp)
            Row(horizontalArrangement = Arrangement.spacedBy(4.dp), modifier = Modifier.horizontalScroll(rememberScrollState())) {
                Button(onClick = { vm.boot(e) }) { Text("Boot") }
                TextButton(onClick = { vm.stage(e) }) { Text("Stage to /data (root)") }
                TextButton(onClick = { vm.delete(e) }) { Text("Delete") }
            }
        }
    }
}

// =============================================================== runner

/** Full-screen virtual device. The OS draws edge to edge; host controls live behind a small handle. */
@Composable
fun RunnerScreen(vm: RunnerViewModel) {
    val ctx = LocalContext.current
    val activity = ctx as? android.app.Activity
    DisposableEffect(Unit) {
        val w = activity?.window
        w?.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        val ctl = w?.let { WindowCompat.getInsetsController(it, it.decorView) }
        ctl?.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        ctl?.hide(WindowInsetsCompat.Type.systemBars())
        onDispose {
            w?.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
            ctl?.show(WindowInsetsCompat.Type.systemBars())
        }
    }
    LaunchedEffect(vm.orientation) { activity?.requestedOrientation = vm.orientation }
    val owner = LocalLifecycleOwner.current
    DisposableEffect(owner) {
        val obs = LifecycleEventObserver { _, ev ->
            if (ev == Lifecycle.Event.ON_PAUSE) vm.autoPause()
            if (ev == Lifecycle.Event.ON_RESUME) vm.autoResume()
        }
        owner.lifecycle.addObserver(obs)
        onDispose { owner.lifecycle.removeObserver(obs) }
    }
    BackHandler { vm.sendBack() }

    var menu by remember { mutableStateOf(false) }
    var snapDialog by remember { mutableStateOf(false) }
    var vp by remember { mutableStateOf(IntSize.Zero) }
    val density = LocalDensity.current
    val layout = LocalLayoutDirection.current
    val cut = WindowInsets.displayCutout
    val ins = DisplayInsets(
        cut.getTop(density).toFloat(),
        cut.getRight(density, layout).toFloat(),
        cut.getBottom(density).toFloat(),
        cut.getLeft(density, layout).toFloat(),
    )
    LaunchedEffect(vp, ins) { if (vp.width > 0) vm.onViewport(vp.width, vp.height, ins) }

    Box(Modifier.fillMaxSize().background(Color.Black).onSizeChanged { vp = it }, contentAlignment = Alignment.Center) {
        val prof = vm.activeProfile
        val ratio = if (prof != null) prof.w.toFloat() / prof.h else if (vp.height > 0) vp.width.toFloat() / vp.height else 1f
        DisplayView(vm, Modifier.aspectRatio(ratio))
        if (vm.showFps && vm.runState == RunState.RUNNING) {
            Text(
                "${vm.fps} fps  ${vm.perf}",
                Modifier.align(Alignment.BottomStart).padding(6.dp).background(Color(0x99000000), RoundedCornerShape(6.dp)).padding(horizontal = 6.dp, vertical = 2.dp),
                color = Color.White, fontSize = 10.sp, fontFamily = FontFamily.Monospace,
            )
        }
        if (vm.runState != RunState.RUNNING) {
            Text(vm.statusMessage.ifEmpty { vm.runState.name.lowercase() }, color = Soft, fontSize = 14.sp, modifier = Modifier.align(Alignment.Center).padding(24.dp), textAlign = TextAlign.Center)
        }
        // Host-controls handle, parked in the bottom-centre safe area.
        Box(
            Modifier.align(Alignment.BottomEnd).padding(end = 10.dp, bottom = 3.dp).width(44.dp).height(18.dp).clickable { menu = true },
            contentAlignment = Alignment.Center,
        ) { Box(Modifier.width(28.dp).height(4.dp).clip(RoundedCornerShape(2.dp)).background(Color(0x66FFFFFF))) }
    }
    if (menu) DeviceMenu(vm, onClose = { menu = false }, onSnap = { menu = false; snapDialog = true })
    if (snapDialog) SnapshotDialog(vm) { snapDialog = false }
}

@Composable
private fun DisplayView(vm: RunnerViewModel, modifier: Modifier) {
    var size by remember { mutableStateOf(IntSize.Zero) }
    Box(
        modifier
            .onSizeChanged { size = it }
            .pointerInteropFilter { ev ->
                vm.handleTouch(ev, size.width.toFloat(), size.height.toFloat())
                true
            },
    ) {
        AndroidView(
            factory = { c ->
                SurfaceView(c).also { sv ->
                    sv.holder.addCallback(object : SurfaceHolder.Callback {
                        override fun surfaceCreated(holder: SurfaceHolder) = vm.engine.attach(holder)
                        override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) = vm.engine.attach(holder)
                        override fun surfaceDestroyed(holder: SurfaceHolder) = vm.engine.detach()
                    })
                }
            },
            modifier = Modifier.fillMaxSize(),
        )
    }
}

@Composable
private fun DeviceMenu(vm: RunnerViewModel, onClose: () -> Unit, onSnap: () -> Unit) {
    val sendPicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri -> if (uri != null) vm.sendFileToOs(uri) }
    var exportPath by remember { mutableStateOf("/home/Downloads/") }
    var exportAsk by remember { mutableStateOf(false) }
    val exportPicker = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/octet-stream")) { uri -> if (uri != null) vm.exportFromOs(exportPath.trim(), uri) }
    if (exportAsk) {
        AlertDialog(
            onDismissRequest = { exportAsk = false },
            title = { Text("Export from KiteOS") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text("Path of the file inside KiteOS", fontSize = 12.sp, color = Soft)
                    OutlinedTextField(value = exportPath, onValueChange = { exportPath = it }, singleLine = true)
                }
            },
            confirmButton = { TextButton(onClick = { exportAsk = false; exportPicker.launch(exportPath.trim().substringAfterLast('/').ifBlank { "export.bin" }) }) { Text("Choose destination") } },
            dismissButton = { TextButton(onClick = { exportAsk = false }) { Text("Cancel") } },
        )
    }
    AlertDialog(
        onDismissRequest = onClose,
        title = { Text("Virtual device") },
        text = {
            Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                StatusLine(vm)
                Controls(vm, onSnap = onSnap)
                Text("Display profile", fontWeight = FontWeight.SemiBold, fontSize = 14.sp, modifier = Modifier.padding(top = 6.dp))
                Text("Changing it reboots KiteOS at the new size (your data is kept).", fontSize = 12.sp, color = Soft)
                PRESETS.forEach { pr ->
                    val sel = pr.id == vm.profileId
                    Row(
                        Modifier.fillMaxWidth().clip(RoundedCornerShape(10.dp))
                            .background(if (sel) Kite.copy(alpha = 0.18f) else Color.Transparent)
                            .clickable { vm.chooseProfile(pr.id) }.padding(8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column(Modifier.weight(1f)) {
                            Text(pr.label, fontSize = 13.sp)
                            Text(pr.note, fontSize = 11.sp, color = Soft)
                        }
                        if (sel) Text("●", color = Kite)
                    }
                }
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.horizontalScroll(rememberScrollState())) {
                    OutlinedButton(onClick = { vm.rotate(); onClose() }) { Text("Rotate") }
                    OutlinedButton(onClick = { sendPicker.launch(arrayOf("*/*")) }) { Text("Send file to OS") }
                    OutlinedButton(onClick = { exportAsk = true }) { Text("Export from OS") }
                    OutlinedButton(onClick = { vm.toggleFps() }) { Text(if (vm.showFps) "Hide FPS" else "Show FPS") }
                    OutlinedButton(onClick = { vm.showConsole = !vm.showConsole }) { Text(if (vm.showConsole) "Hide log" else "Log") }
                }
                if (vm.showConsole) Box(Modifier.fillMaxWidth().height(180.dp)) { Console(vm) }
            }
        },
        confirmButton = { TextButton(onClick = onClose) { Text("Close") } },
    )
}

@Composable
private fun StatusLine(vm: RunnerViewModel) {
    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        val c = when (vm.runState) {
            RunState.RUNNING -> Color(0xFF2FBF8F)
            RunState.PAUSED -> Kite
            RunState.ERROR -> Color(0xFFE5484D)
            else -> Soft
        }
        Box(Modifier.width(10.dp).height(10.dp).clip(CircleShape).background(c))
        val p = vm.activeProfile
        Text(
            "KiteOS ${vm.current?.info?.version ?: ""} · ${vm.statusMessage.ifEmpty { vm.runState.name.lowercase() }}" + (if (p != null) " · ${p.w}×${p.h}" else ""),
            fontSize = 13.sp, modifier = Modifier.weight(1f), maxLines = 2,
        )
        if (vm.runState == RunState.RUNNING) Text("${vm.fps} fps  ${vm.perf}", fontSize = 13.sp, color = Soft, fontFamily = FontFamily.Monospace)
    }
}

@Composable
private fun Controls(vm: RunnerViewModel, onSnap: () -> Unit) {
    val pad = PaddingValues(horizontal = 10.dp, vertical = 4.dp)
    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        OutlinedButton(onClick = { vm.pauseResume() }, contentPadding = pad) { Text(if (vm.runState == RunState.PAUSED) "Resume" else "Pause") }
        OutlinedButton(onClick = { vm.reset() }, contentPadding = pad) { Text("Reboot") }
        OutlinedButton(onClick = onSnap, contentPadding = pad) { Text("Snapshots") }
        OutlinedButton(onClick = { vm.engine.screenshot() }, contentPadding = pad) { Text("Screenshot") }
        OutlinedButton(onClick = { vm.engine.lock() }, contentPadding = pad) { Text("Lock") }
        OutlinedButton(onClick = { vm.wipe() }, contentPadding = pad) { Text("Wipe data") }
        Button(onClick = { vm.closeRunner() }, contentPadding = pad) { Text("Power off") }
    }
}

@Composable
private fun Console(vm: RunnerViewModel) {
    val state = rememberLazyListState()
    LaunchedEffect(vm.logs.size) { if (vm.logs.isNotEmpty()) state.scrollToItem(vm.logs.size - 1) }
    Box(Modifier.fillMaxSize().clip(RoundedCornerShape(12.dp)).background(Color.Black).padding(8.dp)) {
        if (vm.logs.isEmpty()) Text("(no log output yet)", color = Color.White, fontFamily = FontFamily.Monospace, fontSize = 11.sp)
        LazyColumn(state = state) {
            items(vm.logs.size) { i -> Text(vm.logs[i], color = Color.White, fontFamily = FontFamily.Monospace, fontSize = 11.sp) }
        }
    }
}

@Composable
private fun SnapshotDialog(vm: RunnerViewModel, onClose: () -> Unit) {
    AlertDialog(
        onDismissRequest = onClose,
        title = { Text("Snapshots") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Text("A snapshot captures KiteOS user data: settings, app data, files and photos. Restoring reboots the OS with that data.", fontSize = 12.sp, color = Soft)
                Button(onClick = { vm.takeSnapshot() }, modifier = Modifier.fillMaxWidth()) { Text("Take snapshot now") }
                if (vm.snapshots.isEmpty()) Text("No snapshots yet.", color = Soft)
                vm.snapshots.take(8).forEach { s ->
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(
                            DateFormat.getDateTimeInstance(DateFormat.SHORT, DateFormat.MEDIUM).format(Date(s.createdAt)) + " · ${s.bytes / 1024} KiB",
                            fontSize = 12.sp, modifier = Modifier.weight(1f),
                        )
                        TextButton(onClick = { vm.restoreSnapshot(s); onClose() }) { Text("Restore") }
                        TextButton(onClick = { vm.deleteSnapshot(s) }) { Text("Delete") }
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = onClose) { Text("Close") } },
    )
}
