// Role: on-device library — imported ROM ZIPs, per-ROM user data, snapshots; root-assisted file access and staging.
package dev.kiteos.runner

import android.content.Context
import android.net.Uri
import java.io.ByteArrayOutputStream
import java.io.File
import java.security.MessageDigest
import java.util.zip.ZipInputStream

data class RomEntry(
    val id: String,
    val name: String,
    val info: RomInfo,
    val size: Long,
    val addedAt: Long,
)

data class SnapshotEntry(val file: File, val romId: String, val createdAt: Long, val bytes: Long)

class RomStore(private val ctx: Context) {
    private val romDir = File(ctx.filesDir, "roms").also { it.mkdirs() }
    private val dataDir = File(ctx.filesDir, "userdata").also { it.mkdirs() }
    private val snapDir = File(ctx.filesDir, "snapshots").also { it.mkdirs() }

    companion object {
        const val MAX_ROM_BYTES = 256L * 1024 * 1024
    }

    private fun sha(b: ByteArray): String {
        val d = MessageDigest.getInstance("SHA-256").digest(b)
        return d.joinToString("") { "%02x".format(it) }.take(16)
    }

    /** Import from a content:// URI chosen with the system picker. */
    fun importUri(uri: Uri): Result<RomEntry> = try {
        val name = displayName(uri) ?: "rom.zip"
        val bytes = ctx.contentResolver.openInputStream(uri)?.use { readLimited(it) } ?: error("cannot open the selected file")
        importBytes(bytes, name)
    } catch (e: Exception) {
        Result.failure(e)
    }

    /** Import from a filesystem path; falls back to `su` when the app cannot read it directly. */
    fun importPath(path: String): Result<RomEntry> = try {
        val f = File(path)
        val bytes = if (f.canRead()) f.inputStream().use { readLimited(it) } else RootShell.readFile(path) ?: error("cannot read $path (no root grant?)")
        importBytes(bytes, f.name)
    } catch (e: Exception) {
        Result.failure(e)
    }

    private fun readLimited(s: java.io.InputStream): ByteArray {
        val out = ByteArrayOutputStream()
        val buf = ByteArray(64 * 1024)
        while (true) {
            val n = s.read(buf)
            if (n < 0) break
            out.write(buf, 0, n)
            if (out.size() > MAX_ROM_BYTES) error("file is larger than ${MAX_ROM_BYTES shr 20} MiB — not a KiteOS ROM")
        }
        return out.toByteArray()
    }

    private fun importBytes(bytes: ByteArray, name: String): Result<RomEntry> {
        val info = RomInfo.inspect(bytes)
        if (!info.ok) return Result.failure(IllegalArgumentException(info.error))
        val id = sha(bytes)
        File(romDir, "$id.zip").writeBytes(bytes)
        File(romDir, "$id.meta").writeText(org.json.JSONObject().put("name", name).put("added", System.currentTimeMillis()).put("info", info.raw).toString())
        return Result.success(RomEntry(id, name, info, bytes.size.toLong(), System.currentTimeMillis()))
    }

    fun list(): List<RomEntry> = (romDir.listFiles { f -> f.extension == "zip" } ?: emptyArray()).mapNotNull { z ->
        try {
            val id = z.nameWithoutExtension
            val meta = org.json.JSONObject(File(romDir, "$id.meta").readText())
            val info = RomInfo.inspect(z.readBytes())
            if (!info.ok) null else RomEntry(id, meta.optString("name", z.name), info, z.length(), meta.optLong("added"))
        } catch (_: Exception) {
            null
        }
    }.sortedByDescending { it.addedAt }

    fun load(e: RomEntry): ByteArray = File(romDir, "${e.id}.zip").readBytes()

    fun delete(e: RomEntry) {
        File(romDir, "${e.id}.zip").delete()
        File(romDir, "${e.id}.meta").delete()
        File(dataDir, "${e.id}.bin").delete()
        snapshots(e.id).forEach { it.file.delete() }
    }

    // ---- user data (the OS's writable overlay: settings, app data, photos you add)
    fun loadUserData(id: String): ByteArray? = File(dataDir, "$id.bin").takeIf { it.exists() }?.readBytes()

    fun saveUserData(id: String, b: ByteArray) {
        val tmp = File(dataDir, "$id.tmp")
        tmp.writeBytes(b)
        tmp.renameTo(File(dataDir, "$id.bin"))
    }

    fun wipeUserData(id: String) {
        File(dataDir, "$id.bin").delete()
    }

    // ---- snapshots
    fun saveSnapshot(romId: String, b: ByteArray): SnapshotEntry {
        val ts = System.currentTimeMillis()
        val f = File(snapDir, "$romId-$ts.snap")
        f.writeBytes(b)
        return SnapshotEntry(f, romId, ts, b.size.toLong())
    }

    fun snapshots(romId: String): List<SnapshotEntry> = (snapDir.listFiles { f -> f.name.startsWith("$romId-") } ?: emptyArray()).map {
        SnapshotEntry(it, romId, it.nameWithoutExtension.substringAfterLast('-').toLongOrNull() ?: it.lastModified(), it.length())
    }.sortedByDescending { it.createdAt }

    // ---- root-assisted: stage the ROM's system image where the flashed OS / Magisk module expects it
    fun stageToData(e: RomEntry): Result<String> {
        return try {
            val sys = extract(File(romDir, "${e.id}.zip"), "kiteos/system.kfs") ?: error("ROM has no system image")
            val tmp = File(ctx.cacheDir, "stage-system.kfs")
            tmp.writeBytes(sys)
            val r = RootShell.exec("mkdir -p /data/adb/kiteos && cp '${tmp.absolutePath}' /data/adb/kiteos/system.kfs && chmod 644 /data/adb/kiteos/system.kfs && echo staged")
            tmp.delete()
            if (r.code == 0 && String(r.out).contains("staged")) Result.success("/data/adb/kiteos/system.kfs") else error("root command failed: ${String(r.out).trim().ifEmpty { "exit ${r.code}" }}")
        } catch (ex: Exception) {
            Result.failure(ex)
        }
    }

    private fun extract(zip: File, entry: String): ByteArray? {
        ZipInputStream(zip.inputStream().buffered()).use { z ->
            while (true) {
                val en = z.nextEntry ?: return null
                if (en.name == entry) {
                    val out = ByteArrayOutputStream()
                    z.copyTo(out)
                    return out.toByteArray()
                }
            }
        }
    }

    private fun displayName(uri: Uri): String? {
        ctx.contentResolver.query(uri, arrayOf(android.provider.OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
            if (c.moveToFirst()) return c.getString(0)
        }
        return uri.lastPathSegment
    }
}

/** Minimal `su` wrapper (KiteRunner assumes a rooted device but degrades gracefully). */
object RootShell {
    class Result(val code: Int, val out: ByteArray)

    fun exec(cmd: String, mergeErr: Boolean = true): Result {
        return try {
            val pb = ProcessBuilder("su", "-c", cmd)
            if (mergeErr) pb.redirectErrorStream(true) else pb.redirectError(ProcessBuilder.Redirect.to(File("/dev/null")))
            val p = pb.start()
            val out = p.inputStream.readBytes()
            Result(p.waitFor(), out)
        } catch (e: Exception) {
            Result(-1, (e.message ?: "su unavailable").toByteArray())
        }
    }

    fun available(): Boolean = String(exec("id").out).contains("uid=0")

    fun readFile(path: String): ByteArray? {
        val safe = path.replace("'", "'\\''")
        val r = exec("cat '$safe'", mergeErr = false)
        return if (r.code == 0) r.out else null
    }
}
