// Role: Kotlin face of the JNI shim (libkitejni.so -> Rust engine libkiteos_native.so).
package dev.kiteos.runner

import android.graphics.Bitmap

object NativeBridge {
    init {
        System.loadLibrary("kitejni")
    }

    @JvmStatic external fun nativeInspect(zip: ByteArray): ByteArray
    @JvmStatic external fun nativeCreate(zip: ByteArray, w: Int, h: Int, storage: ByteArray?, online: Boolean): Long
    @JvmStatic external fun nativeLastError(): ByteArray
    @JvmStatic external fun nativeDestroy(h: Long)
    @JvmStatic external fun nativeStep(h: Long, nowMs: Long): Int
    @JvmStatic external fun nativeRender(h: Long, bitmap: Bitmap): Int
    @JvmStatic external fun nativeTouch(h: Long, id: Int, x: Float, y: Float, phase: Int, t: Long)
    @JvmStatic external fun nativeKey(h: Long, kind: Int, value: Int, pressed: Boolean)
    @JvmStatic external fun nativeAudioRead(h: Long, out: ShortArray, frames: Int): Int
    @JvmStatic external fun nativeHttpNext(h: Long): ByteArray?
    @JvmStatic external fun nativeHttpDone(h: Long, id: Int, data: ByteArray?, ok: Boolean)
    @JvmStatic external fun nativeSetOnline(h: Long, on: Boolean)
    @JvmStatic external fun nativeSetBattery(h: Long, pct: Int, charging: Boolean)
    @JvmStatic external fun nativeSetInsets(h: Long, top: Float, right: Float, bottom: Float, left: Float)
    @JvmStatic external fun nativeSetDensity(h: Long, density: Float)
    @JvmStatic external fun nativePushFile(h: Long, path: String, data: ByteArray): Boolean
    @JvmStatic external fun nativePullFile(h: Long, path: String): ByteArray?
    @JvmStatic external fun nativeFlush(h: Long)
    @JvmStatic external fun nativeStorage(h: Long): ByteArray?
    @JvmStatic external fun nativeTakeLog(h: Long): ByteArray?
    @JvmStatic external fun nativeTakePower(h: Long): Int
    @JvmStatic external fun nativeTakeVibrations(h: Long): Int
    @JvmStatic external fun nativeBrightness(h: Long): Int
    @JvmStatic external fun nativeScreenshot(h: Long)
    @JvmStatic external fun nativeLock(h: Long)
    @JvmStatic external fun nativeTakeExport(h: Long): ByteArray?
    @JvmStatic external fun nativeLaunch(h: Long, id: String): Int
}

/** Parsed result of validating a ROM ZIP (JSON produced by the Rust engine). */
data class RomInfo(
    val ok: Boolean,
    val error: String = "",
    val kind: String = "",
    val version: String = "",
    val hasKernel: Boolean = false,
    val hasBootImg: Boolean = false,
    val apps: Int = 0,
    val systemBytes: Long = 0,
    val raw: String = "",
) {
    companion object {
        fun inspect(zip: ByteArray): RomInfo {
            val raw = String(NativeBridge.nativeInspect(zip), Charsets.UTF_8)
            return try {
                val j = org.json.JSONObject(raw)
                if (!j.optBoolean("ok")) {
                    RomInfo(false, error = j.optString("error", "invalid ROM"), raw = raw)
                } else {
                    RomInfo(
                        ok = true,
                        kind = j.optString("kind"),
                        version = j.optString("version"),
                        hasKernel = j.optBoolean("kernel"),
                        hasBootImg = j.optBoolean("bootimg"),
                        apps = j.optInt("apps"),
                        systemBytes = j.optLong("systemBytes"),
                        raw = raw,
                    )
                }
            } catch (e: Throwable) {
                RomInfo(false, error = "unreadable ROM summary: ${e.message}", raw = raw)
            }
        }
    }
}
