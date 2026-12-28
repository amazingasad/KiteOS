// Role: host controller state — ROM library, boot/pause/reset/snapshot actions, console log, touch mapping to the virtual display.
package dev.kiteos.runner

import android.app.Application
import android.content.Context
import android.content.pm.ActivityInfo
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.view.MotionEvent
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.AndroidViewModel
import java.io.File
import java.util.concurrent.Executors

/** A selectable virtual device. fixedW == 0 means "match this phone's screen" scaled by [scale]. */
data class Preset(val id: String, val label: String, val note: String, val fixedW: Int, val fixedH: Int, val density: Float, val scale: Float)

val PRESETS = listOf(
    Preset("auto", "Auto — smooth (recommended)", "Caps the render size so the OS stays fluid", 0, 0, 0f, -1f),
    Preset("native", "Native — this screen", "Pixel-exact, full screen", 0, 0, 0f, 1f),
    Preset("native75", "Balanced — 75% render", "Sharp enough, lighter on the CPU", 0, 0, 0f, 0.75f),
    Preset("native50", "Fast — 50% render", "For older phones", 0, 0, 0f, 0.5f),
    Preset("phone-hd", "Phone HD+ 720×1600", "2.0× density, letterboxed", 720, 1600, 2f, 1f),
    Preset("phone-fhd", "Phone FHD+ 1080×2400", "2.75× density, letterboxed", 1080, 2400, 2.75f, 1f),
    Preset("compact", "Compact 480×854", "1.5× density, small-phone layout", 480, 854, 1.5f, 1f),
    Preset("tablet", "Tablet 1600×2560", "2.0× density, letterboxed", 1600, 2560, 2f, 1f),
    Preset("square", "Square 720×720", "Legacy Passport-shaped display", 720, 720, 2f, 1f),
)

class RunnerViewModel(app: Application) : AndroidViewModel(app), EngineSink {
    private val main = Handler(Looper.getMainLooper())
    private val io = Executors.newSingleThreadExecutor()
    val store = RomStore(app)
    val engine = Engine(app, this)

    var roms by mutableStateOf<List<RomEntry>>(emptyList()); private set
    var current by mutableStateOf<RomEntry?>(null); private set
    var runState by mutableStateOf(RunState.OFF); private set
    var statusMessage by mutableStateOf(""); private set
    var fps by mutableIntStateOf(0); private set
    var perf by mutableStateOf(""); private set
    var rootAvailable by mutableStateOf<Boolean?>(null); private set
    var notice by mutableStateOf<String?>(null)
    var showRunner by mutableStateOf(false); private set
    var showConsole by mutableStateOf(false)
    var snapshots by mutableStateOf<List<SnapshotEntry>>(emptyList()); private set
    val logs = mutableStateListOf<String>()

    private var autoPaused = false
    private val prefs = app.getSharedPreferences("kiterunner", Context.MODE_PRIVATE)
    var profileId by mutableStateOf(prefs.getString("profile2", "auto") ?: "auto"); private set
    var showFps by mutableStateOf(prefs.getBoolean("fps", false)); private set
    var activeProfile by mutableStateOf<DeviceProfile?>(null); private set
    var orientation by mutableIntStateOf(ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED); private set
    private var vpW = 0
    private var vpH = 0
    private var vpIns = DisplayInsets()
    private var pending: Pair<ByteArray, ByteArray?>? = null

    fun chooseProfile(id: String) {
        profileId = id
        prefs.edit().putString("profile2", id).apply()
        if (showRunner && runState != RunState.OFF) restartWithProfile()
    }

    fun toggleFps() {
        showFps = !showFps
        prefs.edit().putBoolean("fps", showFps).apply()
    }

    /** Swap portrait/landscape; the OS is rebooted (user data kept) at the new size. */
    fun rotate() {
        orientation = if (vpW > vpH) ActivityInfo.SCREEN_ORIENTATION_PORTRAIT else ActivityInfo.SCREEN_ORIENTATION_LANDSCAPE
    }

    /** Auto keeps the render under ~1.15 Mpx (720p-class phones stay native, 1080x2400 renders ~0.67x). */
    private fun effScale(pr: Preset): Float {
        if (pr.scale > 0f) return pr.scale
        val px = (vpW.toFloat() * vpH.toFloat()).coerceAtLeast(1f)
        return kotlin.math.sqrt(1_150_000f / px).coerceIn(0.5f, 1f)
    }

    private fun preset(): Preset = PRESETS.firstOrNull { it.id == profileId } ?: PRESETS[0]

    private fun resolveProfile(): DeviceProfile {
        val pr = preset()
        val dm = getApplication<Application>().resources.displayMetrics
        val land = if (vpW > 0) vpW > vpH else dm.widthPixels > dm.heightPixels
        return if (pr.fixedW == 0) {
            val k = effScale(pr)
            val w = maxOf((vpW * k).toInt(), 240)
            val h = maxOf((vpH * k).toInt(), 240)
            DeviceProfile(pr.id, pr.label, w, h, dm.density * k, native = true)
        } else {
            val lo = minOf(pr.fixedW, pr.fixedH)
            val hi = maxOf(pr.fixedW, pr.fixedH)
            DeviceProfile(pr.id, pr.label, if (land) hi else lo, if (land) lo else hi, pr.density)
        }
    }

    private fun insetsFor(p: DeviceProfile): DisplayInsets {
        if (!p.native) return DisplayInsets()
        val k = effScale(preset())
        return DisplayInsets(vpIns.top * k, vpIns.right * k, vpIns.bottom * k, vpIns.left * k)
    }

    /** Called by the runner screen whenever the full-screen viewport or its cutout insets change. */
    fun onViewport(w: Int, h: Int, ins: DisplayInsets) {
        if (w <= 0 || h <= 0) return
        val orientationChanged = (vpW > vpH) != (w > h) && vpW > 0
        vpW = w
        vpH = h
        vpIns = ins
        if (pending != null) {
            startPending()
        } else if (showRunner && runState != RunState.OFF) {
            val cur = activeProfile
            if (orientationChanged && cur != null && (cur.w > cur.h) != (w > h)) restartWithProfile()
            else cur?.let { engine.setInsets(insetsFor(it)) }
        }
    }

    private fun startPending() {
        val p = pending ?: return
        if (vpW <= 0) return
        pending = null
        val prof = resolveProfile()
        activeProfile = prof
        orientation = if (prof.w > prof.h) ActivityInfo.SCREEN_ORIENTATION_LANDSCAPE else ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
        engine.boot(p.first, p.second, prof, insetsFor(prof))
    }

    private fun restartWithProfile() {
        val prof = resolveProfile()
        activeProfile = prof
        orientation = if (prof.w > prof.h) ActivityInfo.SCREEN_ORIENTATION_LANDSCAPE else ActivityInfo.SCREEN_ORIENTATION_PORTRAIT
        engine.restart(prof, insetsFor(prof))
    }

    init {
        refresh()
    }

    fun refresh() {
        io.execute {
            val l = store.list()
            main.post { roms = l }
        }
    }

    fun checkRoot() {
        rootAvailable = null
        io.execute {
            val ok = RootShell.available()
            main.post {
                rootAvailable = ok
                notice = if (ok) "Root access granted." else "Root access not available — KiteRunner still works without it."
            }
        }
    }

    // ---------------------------------------------------------------- library
    fun importUri(uri: Uri) = io.execute {
        val r = store.importUri(uri)
        main.post { afterImport(r) }
    }

    fun importPath(path: String) = io.execute {
        val r = store.importPath(path.trim())
        main.post { afterImport(r) }
    }

    private fun afterImport(r: Result<RomEntry>) {
        r.onSuccess {
            notice = "Imported ${it.name}: KiteOS ${it.info.version} (${it.info.kind}), ${it.info.apps} apps — checksum OK."
            refresh()
        }.onFailure { notice = "Not a usable KiteOS ROM: ${it.message}" }
    }

    fun delete(e: RomEntry) = io.execute {
        store.delete(e)
        main.post { refresh() }
    }

    fun stage(e: RomEntry) = io.execute {
        val r = store.stageToData(e)
        main.post {
            notice = r.fold({ "Staged system image at $it" }, { "Staging failed: ${it.message}" })
        }
    }

    // ---------------------------------------------------------------- run control
    fun boot(e: RomEntry) {
        current = e
        logs.clear()
        showRunner = true
        runState = RunState.BOOTING
        statusMessage = "Booting…"
        io.execute {
            val rom = store.load(e)
            val data = store.loadUserData(e.id)
            snapshotsRefresh(e.id)
            main.post {
                pending = Pair(rom, data)
                startPending()
            }
        }
    }

    fun closeRunner() {
        engine.shutdown()
        pending = null
        activeProfile = null
        orientation = ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
        showRunner = false
    }

    fun pauseResume() {
        if (runState == RunState.RUNNING) engine.pause() else if (runState == RunState.PAUSED) engine.resume()
    }

    fun autoPause() {
        if (showRunner && runState == RunState.RUNNING) {
            autoPaused = true
            engine.pause()
        }
    }

    fun autoResume() {
        if (autoPaused) {
            autoPaused = false
            engine.resume()
        }
    }

    fun reset() = engine.reset()
    fun wipe() {
        current?.let { store.wipeUserData(it.id) }
        engine.wipeAndReset()
    }

    fun takeSnapshot() = engine.snapshot()

    // ---------------------------------------------------------------- files between Android and the OS
    private fun displayName(uri: Uri): String {
        val app = getApplication<Application>()
        runCatching {
            app.contentResolver.query(uri, arrayOf(android.provider.OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
                if (c.moveToFirst()) return c.getString(0)
            }
        }
        return uri.lastPathSegment?.substringAfterLast('/') ?: "file"
    }

    /** Copy a file picked on Android into the OS at /home/Downloads (max 32 MiB). */
    fun sendFileToOs(uri: Uri) = io.execute {
        val app = getApplication<Application>()
        val name = displayName(uri).map { if (it.isLetterOrDigit() || it in ".-_ ") it else '_' }.joinToString("").ifBlank { "file" }
        val data = runCatching { app.contentResolver.openInputStream(uri)?.use { it.readBytes() } }.getOrNull()
        if (data == null) { main.post { notice = "Could not read that file." }; return@execute }
        if (data.size > 32 * 1024 * 1024) { main.post { notice = "File too large (32 MiB max)." }; return@execute }
        engine.pushFile("/home/Downloads/$name", data) { ok ->
            main.post { notice = if (ok) "Sent $name to KiteOS: open Files > Downloads." else "KiteOS is not running or storage is full." }
        }
    }

    /** Copy a file from the OS (path like /home/Downloads/x.png) to a document the user created on Android. */
    fun exportFromOs(osPath: String, dest: Uri) {
        engine.pullFile(osPath) { data ->
            io.execute {
                if (data == null) { main.post { notice = "No such file in KiteOS: $osPath" }; return@execute }
                val ok = runCatching { getApplication<Application>().contentResolver.openOutputStream(dest)?.use { it.write(data) } }.isSuccess
                main.post { notice = if (ok) "Exported ${data.size} bytes." else "Could not write the destination file." }
            }
        }
    }

    fun restoreSnapshot(s: SnapshotEntry) = io.execute {
        engine.restore(s.file.readBytes())
        main.post { notice = "Snapshot restored." }
    }

    fun deleteSnapshot(s: SnapshotEntry) = io.execute {
        s.file.delete()
        current?.let { snapshotsRefresh(it.id) }
    }

    private fun snapshotsRefresh(id: String) {
        val l = store.snapshots(id)
        main.post { snapshots = l }
    }

    // ---------------------------------------------------------------- input
    fun sendBack() = engine.tapKey(0, 4)
    fun sendHome() = engine.tapKey(0, 3)
    fun sendMenu() = engine.tapKey(0, 82)

    fun handleTouch(ev: MotionEvent, w: Float, h: Float) {
        fun send(i: Int, phase: Int) {
            val dw = engine.displayW
            val dh = engine.displayH
            val x = (ev.getX(i) / w.coerceAtLeast(1f) * dw).coerceIn(0f, dw - 0.5f)
            val y = (ev.getY(i) / h.coerceAtLeast(1f) * dh).coerceIn(0f, dh - 0.5f)
            engine.touch(ev.getPointerId(i), x, y, phase)
        }
        when (ev.actionMasked) {
            MotionEvent.ACTION_DOWN -> send(0, Engine.PHASE_DOWN)
            MotionEvent.ACTION_POINTER_DOWN -> send(ev.actionIndex, Engine.PHASE_DOWN)
            MotionEvent.ACTION_MOVE -> for (i in 0 until ev.pointerCount) send(i, Engine.PHASE_MOVE)
            MotionEvent.ACTION_POINTER_UP -> send(ev.actionIndex, Engine.PHASE_UP)
            MotionEvent.ACTION_UP -> send(ev.actionIndex, Engine.PHASE_UP)
            MotionEvent.ACTION_CANCEL -> for (i in 0 until ev.pointerCount) send(i, Engine.PHASE_CANCEL)
        }
    }

    // ---------------------------------------------------------------- EngineSink (engine thread -> main)
    override fun onState(state: RunState, message: String) {
        main.post {
            runState = state
            statusMessage = message
            if (state == RunState.OFF && message.isNotEmpty() && showRunner) notice = message
        }
    }

    override fun onLog(text: String) {
        main.post {
            text.split('\n').filter { it.isNotBlank() }.forEach { logs.add(it) }
            while (logs.size > 1000) logs.removeAt(0)
        }
    }

    override fun onUserData(bytes: ByteArray) {
        val id = current?.id ?: return
        io.execute { store.saveUserData(id, bytes) }
    }

    override fun onSnapshot(bytes: ByteArray) {
        val id = current?.id ?: return
        io.execute {
            store.saveSnapshot(id, bytes)
            snapshotsRefresh(id)
            main.post { notice = "Snapshot saved (${bytes.size / 1024} KiB of user data)." }
        }
    }

    override fun onExport(name: String, data: ByteArray) {
        io.execute {
            val dir = File(getApplication<Application>().getExternalFilesDir(null), "KiteOS").also { it.mkdirs() }
            val safe = name.replace(Regex("[^A-Za-z0-9._-]"), "_")
            val f = File(dir, safe)
            f.writeBytes(data)
            main.post { notice = "Saved ${f.absolutePath}" }
        }
    }

    override fun onFps(fps: Int, perf: String) {
        main.post { this.fps = fps; this.perf = perf }
    }

    override fun onCleared() {
        engine.destroy()
        io.shutdown()
        super.onCleared()
    }
}
