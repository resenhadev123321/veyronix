package com.veyronix.app

import android.content.Context
import android.content.Intent
import androidx.core.content.FileProvider
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.File
import java.net.HttpURLConnection
import java.net.URL

data class AndroidReleaseInfo(
    val tag: String,
    val notes: String,
    val downloadUrl: String,
)

object GitHubUpdater {
    private const val LATEST_URL =
        "https://api.github.com/repos/resenhadev123321/veyronix/releases/latest"

    fun currentVersion(context: Context): String = runCatching {
        context.packageManager.getPackageInfo(context.packageName, 0).versionName ?: "0.1.0"
    }.getOrDefault("0.1.0")

    private fun parseSemver(raw: String): Triple<Int, Int, Int>? {
        val clean = raw.trim().trimStart('v', 'V').substringBefore('-')
        val parts = clean.split('.')
        val maj = parts.getOrNull(0)?.toIntOrNull() ?: return null
        val min = parts.getOrNull(1)?.toIntOrNull() ?: 0
        val pat = parts.getOrNull(2)?.toIntOrNull() ?: 0
        return Triple(maj, min, pat)
    }

    fun isNewer(remoteTag: String, current: String): Boolean {
        val r = parseSemver(remoteTag) ?: return false
        val c = parseSemver(current) ?: return false
        if (r.first != c.first) return r.first > c.first
        if (r.second != c.second) return r.second > c.second
        return r.third > c.third
    }

    suspend fun checkLatestRelease(currentVer: String): Result<AndroidReleaseInfo?> =
        withContext(Dispatchers.IO) {
            runCatching {
                val conn = (URL(LATEST_URL).openConnection() as HttpURLConnection).apply {
                    connectTimeout = 8000
                    readTimeout = 8000
                    setRequestProperty("User-Agent", "Veyronix-Android/$currentVer")
                    setRequestProperty("Accept", "application/vnd.github+json")
                }
                val code = conn.responseCode
                if (code !in 200..299) {
                    error("GitHub retornou HTTP $code")
                }
                val jsonText = conn.inputStream.bufferedReader().use { it.readText() }
                val root = JSONObject(jsonText)
                val tag = root.optString("tag_name", "")
                if (!isNewer(tag, currentVer)) {
                    return@runCatching null
                }
                val assets = root.optJSONArray("assets") ?: error("Release sem anexos")
                var apkUrl: String? = null
                for (i in 0 until assets.length()) {
                    val a = assets.getJSONObject(i)
                    if (a.optString("name").equals("Veyronix-android.apk", ignoreCase = true)) {
                        apkUrl = a.optString("browser_download_url")
                        break
                    }
                }
                val url = apkUrl ?: error("APK não encontrado na release $tag")
                AndroidReleaseInfo(
                    tag = tag,
                    notes = root.optString("body", ""),
                    downloadUrl = url,
                )
            }
        }

    suspend fun downloadAndInstallApk(
        context: Context,
        downloadUrl: String,
        onProgress: (Int) -> Unit,
    ): Result<Unit> = withContext(Dispatchers.IO) {
        runCatching {
            val outFile = File(context.cacheDir, "Veyronix-update.apk")
            val conn = (URL(downloadUrl).openConnection() as HttpURLConnection).apply {
                connectTimeout = 15000
                readTimeout = 30000
                instanceFollowRedirects = true
                setRequestProperty("User-Agent", "Veyronix-Android")
            }
            val total = conn.contentLengthLong.coerceAtLeast(0L)
            conn.inputStream.use { input ->
                outFile.outputStream().use { output ->
                    val buf = ByteArray(32 * 1024)
                    var sum = 0L
                    while (true) {
                        val n = input.read(buf)
                        if (n <= 0) break
                        output.write(buf, 0, n)
                        sum += n
                        if (total > 0L) {
                            onProgress(((sum * 100L) / total).toInt().coerceIn(0, 99))
                        }
                    }
                }
            }
            onProgress(100)
            val uri = FileProvider.getUriForFile(
                context,
                "${context.packageName}.fileprovider",
                outFile,
            )
            val intent = Intent(Intent.ACTION_VIEW).apply {
                setDataAndType(uri, "application/vnd.android.package-archive")
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            context.startActivity(intent)
        }
    }
}
