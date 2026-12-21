// Role: host controller state — ROM library, boot/pause/reset/snapshot actions, console log, touch mapping to the virtual display.
package dev.kiteos.runner

import android.app.Application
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
    var rootAvailable by mutableStateOf<Boolean?>(null); private set
    var notice by mutableStateOf<String?>(null)
    var showRunner by mutableStateOf(false); private set
    var showConsole by mutableStateOf(false)
    var snapshots by mutableStateOf<List<SnapshotEntry>>(emptyList()); private set
    val logs = mutableStateListOf<String>()

    private var autoPaused = false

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
            engine.boot(rom, data)
        }
    }

    fun closeRunner() {
        engine.shutdown()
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

    fun handleTouch(ev: MotionEvent, w: Float, h: Float, pad: Float) {
        fun send(i: Int, phase: Int) {
            val dw = (w - 2 * pad).coerceAtLeast(1f)
            val dh = (h - 2 * pad).coerceAtLeast(1f)
            val x = ((ev.getX(i) - pad) / dw * Engine.DISPLAY_W).coerceIn(0f, Engine.DISPLAY_W - 0.5f)
            val y = ((ev.getY(i) - pad) / dh * Engine.DISPLAY_H).coerceIn(0f, Engine.DISPLAY_H - 0.5f)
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

    override fun onFps(fps: Int) {
        main.post { this.fps = fps }
    }

    override fun onCleared() {
        engine.destroy()
        io.shutdown()
        super.onCleared()
    }
}
