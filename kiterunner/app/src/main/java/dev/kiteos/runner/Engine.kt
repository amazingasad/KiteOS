// Role: the virtual device — engine thread driving the Rust OS at vsync, wiring display, audio, haptics, network, storage to Android.
package dev.kiteos.runner

import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.graphics.Bitmap
import android.graphics.Paint
import android.graphics.Rect
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioTrack
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.os.BatteryManager
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.HandlerThread
import android.os.Process
import android.os.SystemClock
import android.os.VibrationEffect
import android.os.Vibrator
import android.view.Choreographer
import android.view.SurfaceHolder
import java.net.HttpURLConnection
import java.net.URL
import java.util.concurrent.Executors

/** A virtual display: pixel size plus density (virtual px per dp). One profile = one "device". */
data class DeviceProfile(val id: String, val label: String, val w: Int, val h: Int, val density: Float, val native: Boolean = false) {
    val landscape get() = w > h
}

/** Safe-area insets in virtual-display pixels: cutout, system bars. */
data class DisplayInsets(val top: Float = 0f, val right: Float = 0f, val bottom: Float = 0f, val left: Float = 0f)

enum class RunState { OFF, BOOTING, RUNNING, PAUSED, ERROR }

interface EngineSink {
    fun onState(state: RunState, message: String)
    fun onLog(text: String)
    fun onUserData(bytes: ByteArray)
    fun onSnapshot(bytes: ByteArray)
    fun onExport(name: String, data: ByteArray)
    fun onFps(fps: Int, perf: String)
}

class Engine(private val ctx: Context, private val sink: EngineSink) {
    companion object {
        const val USER_AGENT = "Mozilla/5.0 (Linux; Android 14; KiteOS) AppleWebKit/537.36 (KHTML, like Gecko) Mobile Safari/537.36 KiteOS/2.1"
        const val PHASE_DOWN = 0
        const val PHASE_MOVE = 1
        const val PHASE_UP = 2
        const val PHASE_CANCEL = 3
    }

    private val thread = HandlerThread("kite-engine", Process.THREAD_PRIORITY_DISPLAY).also { it.start() }
    private val h = Handler(thread.looper)
    private val net = Executors.newFixedThreadPool(3)
    private lateinit var choreographer: Choreographer

    // --- engine-thread state
    private var handle = 0L
    private var rom: ByteArray? = null
    private var lastStorage: ByteArray? = null
    private var state = RunState.OFF
    private var base = 0L
    private var pausedAt = 0L
    private var frameNo = 0L
    private var presented = 0
    private var fpsStamp = 0L
    private var hwCanvas = true
    private var tStep = 0L
    private var tCopy = 0L
    private var tPost = 0L
    private var nFr = 0
    private var lastNo = 0L
    private var bitmap: Bitmap? = null
    private val paint = Paint()
    private var track: AudioTrack? = null
    private val audioBuf = ShortArray(4096)
    private var audioPos = 0
    private var audioLen = 0
    private var redraw = true
    private var online = true
    private var profile = DeviceProfile("fit", "Fit screen", 720, 1280, 2f)
    private var insets = DisplayInsets()

    @Volatile var displayW = 720; private set
    @Volatile var displayH = 1280; private set

    // --- surface (set from UI thread)
    private val surfaceLock = Any()
    private var holder: SurfaceHolder? = null

    init {
        h.post { choreographer = Choreographer.getInstance() }
    }

    // ============================================================ public API (any thread)

    fun attach(sh: SurfaceHolder) {
        synchronized(surfaceLock) { holder = sh }
        h.post { redraw = true }
    }

    fun detach() {
        synchronized(surfaceLock) { holder = null }
    }

    fun boot(romBytes: ByteArray, userData: ByteArray?, p: DeviceProfile, ins: DisplayInsets) = h.post {
        profile = p
        insets = ins
        bootInternal(romBytes, userData)
    }

    /** Reboot at a new virtual-display size, keeping user data. */
    fun restart(p: DeviceProfile, ins: DisplayInsets) = h.post {
        val r = rom ?: return@post
        flushUserData()
        profile = p
        insets = ins
        bootInternal(r, lastStorage)
    }

    /** Live update from the host (rotation, cutout change). Cheap; no reboot. */
    fun setInsets(ins: DisplayInsets) = h.post {
        insets = ins
        if (handle != 0L) {
            NativeBridge.nativeSetInsets(handle, ins.top, ins.right, ins.bottom, ins.left)
            redraw = true
        }
    }

    fun pause() = h.post {
        if (state == RunState.RUNNING) {
            state = RunState.PAUSED
            pausedAt = SystemClock.elapsedRealtime()
            choreographer.removeFrameCallback(frameCb)
            track?.pause()
            flushUserData()
            sink.onState(state, "Paused")
        }
    }

    fun resume() = h.post {
        if (state == RunState.PAUSED) {
            base += SystemClock.elapsedRealtime() - pausedAt
            state = RunState.RUNNING
            track?.play()
            redraw = true
            choreographer.postFrameCallback(frameCb)
            sink.onState(state, "Running")
        }
    }

    /** Reboot keeping user data. */
    fun reset() = h.post {
        val r = rom ?: return@post
        flushUserData()
        bootInternal(r, lastStorage)
    }

    /** Reboot with a clean user-data partition. */
    fun wipeAndReset() = h.post {
        val r = rom ?: return@post
        lastStorage = null
        bootInternal(r, null)
    }

    fun shutdown() = h.post { stopInternal(RunState.OFF, "Powered off") }

    fun snapshot() = h.post {
        if (handle != 0L) {
            NativeBridge.nativeFlush(handle)
            NativeBridge.nativeStorage(handle)?.let { lastStorage = it }
            lastStorage?.let { sink.onSnapshot(it) }
        }
    }

    fun restore(userData: ByteArray) = h.post {
        val r = rom ?: return@post
        bootInternal(r, userData)
    }

    fun touch(id: Int, x: Float, y: Float, phase: Int) = h.post {
        if (handle != 0L && state == RunState.RUNNING) NativeBridge.nativeTouch(handle, id, x, y, phase, nowMs())
    }

    fun key(kind: Int, value: Int, down: Boolean) = h.post {
        if (handle != 0L && state == RunState.RUNNING) NativeBridge.nativeKey(handle, kind, value, down)
    }

    fun tapKey(kind: Int, value: Int) {
        key(kind, value, true)
        key(kind, value, false)
    }

    /** Copy a host file into the OS ("/home/Downloads/name"); result reported through [done] on the engine thread. */
    fun pushFile(path: String, data: ByteArray, done: (Boolean) -> Unit) = h.post {
        done(handle != 0L && NativeBridge.nativePushFile(handle, path, data))
    }

    /** Read a file out of the OS, or null when missing. */
    fun pullFile(path: String, done: (ByteArray?) -> Unit) = h.post {
        done(if (handle != 0L) NativeBridge.nativePullFile(handle, path) else null)
    }

    fun screenshot() = h.post { if (handle != 0L) NativeBridge.nativeScreenshot(handle) }
    fun lock() = h.post { if (handle != 0L) NativeBridge.nativeLock(handle) }

    fun destroy() {
        h.post { stopInternal(RunState.OFF, "") }
        h.postDelayed({ thread.quitSafely() }, 300)
        net.shutdown()
    }

    // ============================================================ engine thread internals

    private fun nowMs() = SystemClock.elapsedRealtime() - base

    private fun bootInternal(romBytes: ByteArray, userData: ByteArray?) {
        stopInternal(RunState.BOOTING, "Booting…")
        rom = romBytes
        lastStorage = userData
        online = isOnline()
        val hd = NativeBridge.nativeCreate(romBytes, profile.w, profile.h, userData, online)
        if (hd == 0L) {
            val e = String(NativeBridge.nativeLastError(), Charsets.UTF_8)
            state = RunState.ERROR
            sink.onState(state, "Boot failed: $e")
            return
        }
        handle = hd
        displayW = profile.w
        displayH = profile.h
        NativeBridge.nativeSetDensity(hd, profile.density)
        NativeBridge.nativeSetInsets(hd, insets.top, insets.right, insets.bottom, insets.left)
        bitmap = Bitmap.createBitmap(profile.w, profile.h, Bitmap.Config.ARGB_8888).also { it.setHasAlpha(false) }
        // Let the system compositor (GPU) scale the frame to the screen instead of re-scaling it on the CPU every frame.
        val fw = profile.w
        val fh = profile.h
        Handler(Looper.getMainLooper()).post { synchronized(surfaceLock) { holder }?.setFixedSize(fw, fh) }
        base = SystemClock.elapsedRealtime()
        frameNo = 0
        presented = 0
        fpsStamp = SystemClock.elapsedRealtime()
        redraw = true
        startAudio()
        state = RunState.RUNNING
        sink.onState(state, "Running")
        sink.onLog("[runner] KiteOS booted on virtual device ${profile.w}x${profile.h} @${profile.density}x (${profile.label})\n")
        choreographer.postFrameCallback(frameCb)
    }

    private fun stopInternal(next: RunState, msg: String) {
        if (::choreographer.isInitialized) choreographer.removeFrameCallback(frameCb)
        if (handle != 0L) {
            NativeBridge.nativeFlush(handle)
            NativeBridge.nativeStorage(handle)?.let {
                lastStorage = it
                sink.onUserData(it)
            }
            NativeBridge.nativeDestroy(handle)
            handle = 0L
        }
        track?.let {
            try {
                it.stop()
                it.release()
            } catch (_: Exception) {
            }
        }
        track = null
        audioPos = 0
        audioLen = 0
        bitmap?.recycle()
        bitmap = null
        state = next
        if (msg.isNotEmpty() || next == RunState.OFF) sink.onState(next, msg)
    }

    private fun flushUserData() {
        if (handle == 0L) return
        NativeBridge.nativeFlush(handle)
        NativeBridge.nativeStorage(handle)?.let {
            lastStorage = it
            sink.onUserData(it)
        }
    }

    private val frameCb = object : Choreographer.FrameCallback {
        override fun doFrame(frameTimeNanos: Long) {
            if (handle == 0L || state != RunState.RUNNING) return
            frameNo++
            val t0 = System.nanoTime()
            val shown = NativeBridge.nativeStep(handle, nowMs()) != 0
            tStep += System.nanoTime() - t0
            if (shown || redraw) {
                drawFrame()
                nFr++
                redraw = false
                if (shown) presented++
            }
            pumpAudio()
            if (frameNo % 2L == 0L) pumpHttp()
            if (frameNo % 6L == 0L) pumpLogsAndEvents()
            if (frameNo % 45L == 0L) pumpUserData()
            if (frameNo % 300L == 0L) pumpEnvironment()
            val t = SystemClock.elapsedRealtime()
            if (t - fpsStamp >= 1000) {
                val n = maxOf(nFr, 1)
                sink.onFps(presented, "os %.1f  copy %.1f  post %.1f ms".format(tStep / 1e6 / maxOf(frameNo - lastNo, 1), tCopy / 1e6 / n, tPost / 1e6 / n))
                tStep = 0; tCopy = 0; tPost = 0; nFr = 0; lastNo = frameNo
                presented = 0
                fpsStamp = t
            }
            if (state == RunState.RUNNING && handle != 0L) choreographer.postFrameCallback(this)
        }
    }

    private fun drawFrame() {
        val bmp = bitmap ?: return
        val a = System.nanoTime()
        if (NativeBridge.nativeRender(handle, bmp) != 0) return
        val b = System.nanoTime()
        val sh = synchronized(surfaceLock) { holder } ?: return
        // GPU-backed canvas: the bitmap is uploaded once and scaled by the GPU instead of the CPU.
        val c = try {
            if (hwCanvas) sh.lockHardwareCanvas() else sh.lockCanvas()
        } catch (_: Exception) {
            hwCanvas = false
            try { sh.lockCanvas() } catch (_: Exception) { null }
        } ?: return
        try {
            c.drawBitmap(bmp, null, Rect(0, 0, c.width, c.height), paint)
        } finally {
            sh.unlockCanvasAndPost(c)
        }
        tCopy += b - a
        tPost += System.nanoTime() - b
    }

    // ---- audio
    private fun startAudio() {
        try {
            val attrs = AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_MUSIC).build()
            val fmt = AudioFormat.Builder().setSampleRate(48000).setEncoding(AudioFormat.ENCODING_PCM_16BIT).setChannelMask(AudioFormat.CHANNEL_OUT_STEREO).build()
            val min = AudioTrack.getMinBufferSize(48000, AudioFormat.CHANNEL_OUT_STEREO, AudioFormat.ENCODING_PCM_16BIT)
            val t = AudioTrack.Builder()
                .setAudioAttributes(attrs)
                .setAudioFormat(fmt)
                .setBufferSizeInBytes(maxOf(min * 2, 16384))
                .setTransferMode(AudioTrack.MODE_STREAM)
                .setPerformanceMode(AudioTrack.PERFORMANCE_MODE_LOW_LATENCY)
                .build()
            t.play()
            track = t
        } catch (e: Exception) {
            sink.onLog("[runner] audio unavailable: ${e.message}\n")
        }
    }

    private fun pumpAudio() {
        val t = track ?: return
        repeat(4) {
            if (audioPos >= audioLen) {
                audioLen = NativeBridge.nativeAudioRead(handle, audioBuf, 2048) * 2
                audioPos = 0
                if (audioLen == 0) return
            }
            val n = t.write(audioBuf, audioPos, audioLen - audioPos, AudioTrack.WRITE_NON_BLOCKING)
            if (n <= 0) return
            audioPos += n
        }
    }

    // ---- host-assisted network
    private fun pumpHttp() {
        val me = handle
        while (true) {
            val req = NativeBridge.nativeHttpNext(me) ?: return
            val s = String(req, Charsets.UTF_8)
            val nl = s.indexOf('\n')
            if (nl < 0) continue
            val id = s.substring(0, nl).toIntOrNull() ?: continue
            val wire = s.substring(nl + 1)
            net.execute {
                val r = fetch(wire)
                h.post {
                    if (handle == me && me != 0L) {
                        if (r.first != null) NativeBridge.nativeHttpDone(me, id, r.first, true)
                        else NativeBridge.nativeHttpDone(me, id, (r.second ?: "network error").toByteArray(), false)
                    }
                }
            }
        }
    }

    /** Wire format from the OS: a bare URL (plain GET) or "KREQ\nMETHOD\nURL\nHeader: v\n...\n\nbody". Replies use "KRES\nstatus\nfinal-url\nheaders\n\nbody". */
    private fun fetch(wire: String): Pair<ByteArray?, String?> {
        var method = "GET"
        var url = wire.trim()
        val headers = ArrayList<Pair<String, String>>()
        var body: ByteArray? = null
        if (wire.startsWith("KREQ\n")) {
            val split = wire.indexOf("\n\n", 5)
            val head = if (split >= 0) wire.substring(5, split) else wire.substring(5)
            if (split >= 0) body = wire.substring(split + 2).toByteArray(Charsets.UTF_8)
            val ls = head.split('\n')
            method = ls.getOrNull(0)?.trim().orEmpty().ifEmpty { "GET" }
            url = ls.getOrNull(1)?.trim().orEmpty()
            for (i in 2 until ls.size) {
                val c = ls[i].indexOf(':')
                if (c > 0) headers.add(ls[i].substring(0, c).trim() to ls[i].substring(c + 1).trim())
            }
        }
        val setCookies = ArrayList<String>()
        try {
            for (hop in 0..8) {
                val c = URL(url).openConnection() as HttpURLConnection
                c.instanceFollowRedirects = false
                c.connectTimeout = 12_000
                c.readTimeout = 20_000
                c.requestMethod = method
                c.setRequestProperty("User-Agent", USER_AGENT)
                c.setRequestProperty("Accept", "text/html,application/xhtml+xml,application/xml;q=0.9,image/*,*/*;q=0.8")
                c.setRequestProperty("Accept-Language", "en-US,en;q=0.9")
                for ((k, v) in headers) if (!k.equals("User-Agent", true) && !k.equals("Host", true) && !k.equals("Content-Length", true)) c.setRequestProperty(k, v)
                if (body != null && method != "GET" && method != "HEAD") {
                    c.doOutput = true
                    c.setFixedLengthStreamingMode(body.size)
                    c.outputStream.use { it.write(body) }
                }
                val code = c.responseCode
                c.headerFields?.get("Set-Cookie")?.let { setCookies.addAll(it) }
                if (code in 300..399 && code != 304) {
                    val loc = c.getHeaderField("Location") ?: return Pair(null, "redirect without Location")
                    url = URL(URL(url), loc).toString()
                    c.disconnect()
                    if (code == 301 || code == 302 || code == 303) {
                        method = "GET"
                        body = null
                    }
                    continue
                }
                val stream = if (code >= 400) c.errorStream else c.inputStream
                val out = java.io.ByteArrayOutputStream()
                val buf = ByteArray(16384)
                stream?.use { s ->
                    while (true) {
                        val n = s.read(buf)
                        if (n < 0) break
                        out.write(buf, 0, n)
                        if (out.size() > 12 * 1024 * 1024) break
                    }
                }
                val ct = c.contentType ?: ""
                val loc = c.getHeaderField("Content-Disposition")
                c.disconnect()
                val head = StringBuilder("KRES\n").append(code).append('\n').append(url).append('\n')
                if (ct.isNotEmpty()) head.append("Content-Type: ").append(ct.replace('\n', ' ')).append('\n')
                if (loc != null) head.append("Content-Disposition: ").append(loc.replace('\n', ' ')).append('\n')
                for (sc in setCookies) head.append("Set-Cookie: ").append(sc.replace('\n', ' ')).append('\n')
                head.append('\n')
                val hb = head.toString().toByteArray(Charsets.UTF_8)
                val res = ByteArray(hb.size + out.size())
                System.arraycopy(hb, 0, res, 0, hb.size)
                System.arraycopy(out.toByteArray(), 0, res, hb.size, out.size())
                return Pair(res, null)
            }
            return Pair(null, "too many redirects")
        } catch (e: java.net.UnknownHostException) {
            return Pair(null, "Server not found: ${e.message}")
        } catch (e: java.net.SocketTimeoutException) {
            return Pair(null, "The connection timed out")
        } catch (e: Exception) {
            return Pair(null, e.message ?: e.javaClass.simpleName)
        }
    }

    // ---- logs, haptics, power, screenshots
    private fun pumpLogsAndEvents() {
        NativeBridge.nativeTakeLog(handle)?.let { sink.onLog(String(it, Charsets.UTF_8)) }
        val v = NativeBridge.nativeTakeVibrations(handle)
        if (v > 0) vibrate()
        when (NativeBridge.nativeTakePower(handle)) {
            1 -> {
                stopInternal(RunState.OFF, "KiteOS powered off")
                return
            }
            2 -> {
                val r = rom
                if (r != null) {
                    flushUserData()
                    bootInternal(r, lastStorage)
                }
                return
            }
        }
        while (true) {
            val e = NativeBridge.nativeTakeExport(handle) ?: break
            val z = e.indexOf(0)
            if (z < 0) continue
            sink.onExport(String(e, 0, z, Charsets.UTF_8), e.copyOfRange(z + 1, e.size))
        }
    }

    private fun pumpUserData() {
        NativeBridge.nativeStorage(handle)?.let {
            lastStorage = it
            sink.onUserData(it)
        }
    }

    private fun pumpEnvironment() {
        val bi: Intent? = ctx.registerReceiver(null, IntentFilter(Intent.ACTION_BATTERY_CHANGED))
        if (bi != null) {
            val level = bi.getIntExtra(BatteryManager.EXTRA_LEVEL, -1)
            val scale = bi.getIntExtra(BatteryManager.EXTRA_SCALE, 100)
            val st = bi.getIntExtra(BatteryManager.EXTRA_STATUS, -1)
            val charging = st == BatteryManager.BATTERY_STATUS_CHARGING || st == BatteryManager.BATTERY_STATUS_FULL
            if (level >= 0) NativeBridge.nativeSetBattery(handle, level * 100 / maxOf(scale, 1), charging)
        }
        val on = isOnline()
        if (on != online) {
            online = on
            NativeBridge.nativeSetOnline(handle, on)
        }
    }

    private fun isOnline(): Boolean {
        val cm = ctx.getSystemService(Context.CONNECTIVITY_SERVICE) as ConnectivityManager
        val n = cm.activeNetwork ?: return false
        val caps = cm.getNetworkCapabilities(n) ?: return false
        return caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
    }

    @Suppress("DEPRECATION")
    private fun vibrate() {
        try {
            val vib = ctx.getSystemService(Context.VIBRATOR_SERVICE) as Vibrator
            if (Build.VERSION.SDK_INT >= 26) vib.vibrate(VibrationEffect.createOneShot(18, VibrationEffect.DEFAULT_AMPLITUDE))
            else vib.vibrate(18)
        } catch (_: Exception) {
        }
    }
}
