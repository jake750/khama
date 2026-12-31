package com.jake750.khama

import android.app.Activity
import android.content.Intent
import android.content.ContentValues
import android.media.MediaScannerConnection
import android.os.Build
import android.os.Environment
import android.net.Uri
import android.provider.MediaStore
import android.provider.OpenableColumns
import android.provider.Settings
import androidx.core.content.FileProvider
import android.webkit.MimeTypeMap
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import com.yausername.ffmpeg.FFmpeg
import com.yausername.youtubedl_android.YoutubeDL
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.concurrent.thread

@InvokeArg
class PublishArgs {
    lateinit var path: String
    /** مجلد فرعي داخل مجلد الحفظ (مثل مجلد اللقطات الثابتة) */
    var subdir: String? = null
    /** المجلد العام من الإعدادات: Download أو Movies أو Music أو DCIM أو Pictures (U-76) */
    var base: String? = null
    /** اسم المجلد الفرعي من الإعدادات (فارغ = في المجلد العام مباشرة) */
    var folder: String? = null
}

@InvokeArg
class FetchArgs {
    lateinit var url: String
    lateinit var dest: String
}

@InvokeArg
class FetchTextArgs {
    lateinit var url: String
}

@InvokeArg
class InstallArgs {
    lateinit var path: String
}

@InvokeArg
class ImportArgs {
    lateinit var uri: String
    /** المجلد الذي نضع فيه النسخة (داخل التطبيق) */
    lateinit var dir: String
}

@InvokeArg
class VerifyArgs {
    lateinit var message: String
    lateinit var signature: String
    lateinit var modulus: String
    lateinit var exponent: String
}

/**
 * جسر صغير بين Rust وأندرويد:
 * - setup: يفكّ Python و yt-dlp و FFmpeg (من مكتبة youtubedl-android) ويعيد مساراتها،
 *   ثم يشغّلها كود Rust نفسه الذي يعمل على الكمبيوتر.
 * - verifySignature: يتحقق من توقيع تحديث yt-dlp (التحديث نفسه في mobile.rs، عند طلب المستخدم فقط).
 * - publish: ينقل الملف المنتهي إلى مجلد الحفظ العام (Download/Khama افتراضيًا) ليظهر في المعرض ومدير الملفات.
 * - importFile: ينسخ ملفًا اختاره المستخدم داخل التطبيق (للمحوّل).
 */
@TauriPlugin
class ToolsPlugin(private val activity: Activity) : Plugin(activity) {

    @Command
    fun setup(invoke: Invoke) {
        thread {
            try {
                val ctx = activity.applicationContext
                YoutubeDL.init(ctx)
                FFmpeg.init(ctx)
                // نفس المسارات التي تستعملها المكتبة داخليًا
                val base = File(ctx.noBackupFilesDir, "youtubedl-android")
                refreshYtdlp(ctx, File(File(base, "yt-dlp"), "yt-dlp"))
                val packages = File(base, "packages")
                val bin = ctx.applicationInfo.nativeLibraryDir
                val python = File(packages, "python").absolutePath
                val ffmpegDir = File(packages, "ffmpeg").absolutePath
                val env = JSObject()
                env.put("LD_LIBRARY_PATH", "$python/usr/lib:$ffmpegDir/usr/lib")
                env.put("SSL_CERT_FILE", "$python/usr/etc/tls/cert.pem")
                env.put("PYTHONHOME", "$python/usr")
                env.put("HOME", "$python/usr")
                env.put("TMPDIR", ctx.cacheDir.absolutePath)
                env.put("PATH", (System.getenv("PATH") ?: "") + ":" + bin)
                val ret = JSObject()
                ret.put("python", "$bin/libpython.so")
                ret.put("ytdlp", File(File(base, "yt-dlp"), "yt-dlp").absolutePath)
                ret.put("ffmpeg", "$bin/libffmpeg.so")
                ret.put("ffprobe", "$bin/libffprobe.so")
                // مكتبة ONNX Runtime (لإزالة الموسيقى) مضمّنة هنا
                ret.put("libdir", bin)
                // محرّك JavaScript صغير يحتاجه yt-dlp ليوتيوب (بديل Deno على الكمبيوتر)
                ret.put("quickjs", "$bin/libqjs.so")
                ret.put("env", env)
                invoke.resolve(ret)
            } catch (e: Throwable) {
                invoke.reject(e.message ?: e.toString())
            }
        }
    }

    /**
     * نسخة yt-dlp التي في المكتبة عمرها عمر إصدار المكتبة (نوفمبر 2025)، والمواقع تتغيّر كل أسابيع فيفشل التنزيل.
     * نضع مكانها النسخة المثبّتة ببصمتها في scripts/binaries.lock.json إن كانت أحدث مما على الجهاز
     * (وما حدّثه المستخدم بنفسه إلى أحدث منها يبقى). فشل النسخ لا يمنع التشغيل: تبقى القديمة.
     */
    private fun refreshYtdlp(ctx: android.content.Context, target: File) {
        try {
            val date = Regex("\\d{4}\\.\\d{2}\\.\\d{2}")
            fun ver(s: String?) = s?.let { date.find(it)?.value } ?: ""
            val mark = File(target.parentFile, "khama-bundled.txt")
            val ours = ver(ctx.assets.open("ytdlp/version.txt").use { it.readBytes().decodeToString() })
            val here = maxOf(ver(YoutubeDL.versionName(ctx)), if (mark.exists()) ver(mark.readText()) else "")
            if (ours <= here && target.exists()) return
            val tmp = File(target.parentFile, "yt-dlp.new")
            ctx.assets.open("ytdlp/yt-dlp").use { input -> tmp.outputStream().use { input.copyTo(it) } }
            if (!tmp.renameTo(target)) throw IllegalStateException("rename failed")
            mark.writeText(ours)
        } catch (e: Throwable) {
            android.util.Log.w("Khama", "bundled yt-dlp not applied", e)
        }
    }

    /** رد نصي صغير من https (عنوان الفيديو): أربع ثوانٍ و256 KB على الأكثر، والتحويلات داخل https وحدها */
    @Command
    fun fetchText(invoke: Invoke) {
        val args = invoke.parseArgs(FetchTextArgs::class.java)
        thread {
            var conn: HttpURLConnection? = null
            try {
                val url = URL(args.url)
                if (url.protocol != "https") throw IllegalArgumentException("https only")
                conn = url.openConnection() as HttpURLConnection
                conn.connectTimeout = 4000
                conn.readTimeout = 4000
                conn.setRequestProperty("User-Agent", "Mozilla/5.0")
                if (conn.responseCode != 200) throw IllegalStateException("HTTP ${conn.responseCode}")
                val max = 256 * 1024
                val out = java.io.ByteArrayOutputStream()
                conn.inputStream.use { input ->
                    val buf = ByteArray(8192)
                    while (true) {
                        val n = input.read(buf)
                        if (n < 0) break
                        out.write(buf, 0, n)
                        if (out.size() > max) throw IllegalStateException("too big")
                    }
                }
                val ret = JSObject()
                ret.put("text", out.toString("UTF-8"))
                invoke.resolve(ret)
            } catch (e: Throwable) {
                invoke.reject(e.message ?: e.toString())
            } finally {
                conn?.disconnect()
            }
        }
    }

    /** توقيع قائمة بصمات yt-dlp (RSA/SHA-512). Rust يقرأ التوقيع ويقرر، وهنا الحساب بمكتبة النظام */
    @Command
    fun verifySignature(invoke: Invoke) {
        val args = invoke.parseArgs(VerifyArgs::class.java)
        try {
            fun bytes(s: String) = android.util.Base64.decode(s, android.util.Base64.NO_WRAP)
            val key = java.security.KeyFactory.getInstance("RSA").generatePublic(
                java.security.spec.RSAPublicKeySpec(
                    java.math.BigInteger(1, bytes(args.modulus)),
                    java.math.BigInteger(1, bytes(args.exponent)),
                ),
            )
            val check = java.security.Signature.getInstance("SHA512withRSA")
            check.initVerify(key)
            check.update(bytes(args.message))
            val ret = JSObject()
            ret.put("valid", check.verify(bytes(args.signature)))
            invoke.resolve(ret)
        } catch (e: Throwable) {
            invoke.reject(e.message ?: e.toString())
        }
    }

    @Command
    fun publish(invoke: Invoke) {
        val args = invoke.parseArgs(PublishArgs::class.java)
        thread {
            try {
                val src = File(args.path)
                val ext = src.extension.lowercase()
                val mime = MimeTypeMap.getSingleton().getMimeTypeFromExtension(ext) ?: "application/octet-stream"
                val ret = JSObject()
                val sub = args.subdir?.replace("/", "_")?.trim()?.takeIf { it.isNotEmpty() }
                val folder = args.folder?.replace("/", "_")?.replace("\\", "_")?.trim()?.takeIf { it.isNotEmpty() && it != "." && it != ".." }
                // المجلد العام يقبل أنواعًا معينة فقط (Movies للفيديو، Music للصوت...)؛ ما لا يقبله يذهب إلى Download
                var base = targetBase(args.base ?: Environment.DIRECTORY_DOWNLOADS, mime)
                fun relFor(b: String) = b + (if (folder != null) "/$folder" else "") + (if (sub != null) "/$sub" else "")
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                    val resolver = activity.contentResolver
                    val values = ContentValues().apply {
                        put(MediaStore.MediaColumns.DISPLAY_NAME, src.name)
                        put(MediaStore.MediaColumns.MIME_TYPE, mime)
                        put(MediaStore.MediaColumns.RELATIVE_PATH, relFor(base))
                        put(MediaStore.MediaColumns.IS_PENDING, 1)
                    }
                    val uri = try {
                        resolver.insert(collectionFor(base, mime), values)
                    } catch (e: IllegalArgumentException) {
                        null
                    } ?: run {
                        // احتياط: إن رفض MediaStore المجلد المختار نحفظ في Download بالاسم نفسه
                        if (base == Environment.DIRECTORY_DOWNLOADS) throw IllegalStateException("MediaStore insert failed")
                        base = Environment.DIRECTORY_DOWNLOADS
                        values.put(MediaStore.MediaColumns.RELATIVE_PATH, relFor(base))
                        resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values)
                            ?: throw IllegalStateException("MediaStore insert failed")
                    }
                    try {
                        resolver.openOutputStream(uri).use { out ->
                            if (out == null) throw IllegalStateException("cannot open $uri")
                            src.inputStream().use { it.copyTo(out, 1 shl 20) }
                        }
                        values.clear()
                        values.put(MediaStore.MediaColumns.IS_PENDING, 0)
                        resolver.update(uri, values, null, null)
                    } catch (e: Throwable) {
                        // امتلأت الذاكرة أو انقطع النسخ: لا نترك ملفًا ناقصًا «قيد الانتظار» يظهر في المعرض فارغًا
                        try {
                            resolver.delete(uri, null, null)
                        } catch (_: Throwable) {
                        }
                        throw e
                    }
                    // الاسم الفعلي (أندرويد يضيف " (1)" إن وُجد ملف بنفس الاسم)
                    var name = src.name
                    resolver.query(uri, arrayOf(MediaStore.MediaColumns.DISPLAY_NAME), null, null, null)?.use { c ->
                        if (c.moveToFirst()) name = c.getString(0) ?: name
                    }
                    ret.put("uri", uri.toString())
                    // مسار كامل: يمكن للتطبيق قراءة ملفاته من جديد (مثلًا لإرسالها للمحوّل)
                    @Suppress("DEPRECATION")
                    ret.put("path", File(File(Environment.getExternalStorageDirectory(), relFor(base)), name).absolutePath)
                } else {
                    @Suppress("DEPRECATION")
                    val dir = File(Environment.getExternalStorageDirectory(), relFor(base))
                    dir.mkdirs()
                    var dest = File(dir, src.name)
                    var n = 2
                    while (dest.exists()) {
                        dest = File(dir, "${src.nameWithoutExtension} ($n).${src.extension}")
                        n++
                    }
                    try {
                        src.copyTo(dest)
                    } catch (e: Throwable) {
                        dest.delete()
                        throw e
                    }
                    MediaScannerConnection.scanFile(activity, arrayOf(dest.absolutePath), arrayOf(mime), null)
                    ret.put("uri", dest.toURI().toString())
                    ret.put("path", dest.absolutePath)
                }
                src.delete()
                invoke.resolve(ret)
            } catch (e: Throwable) {
                invoke.reject(e.message ?: e.toString())
            }
        }
    }

    /** المجلد العام الفعلي: المختار إن كان يقبل هذا النوع من الملفات، وإلا Download */
    private fun targetBase(wanted: String, mime: String): String {
        val video = mime.startsWith("video/")
        val image = mime.startsWith("image/")
        val ok = when (wanted) {
            Environment.DIRECTORY_MOVIES -> video
            Environment.DIRECTORY_MUSIC -> mime.startsWith("audio/")
            Environment.DIRECTORY_DCIM, Environment.DIRECTORY_PICTURES -> video || image
            else -> false
        }
        return if (ok) wanted else Environment.DIRECTORY_DOWNLOADS
    }

    /** مجموعة MediaStore التي تقبل هذا المجلد العام وهذا النوع (أندرويد 10+) */
    private fun collectionFor(base: String, mime: String): Uri = when {
        base == Environment.DIRECTORY_DOWNLOADS -> MediaStore.Downloads.EXTERNAL_CONTENT_URI
        mime.startsWith("video/") -> MediaStore.Video.Media.EXTERNAL_CONTENT_URI
        mime.startsWith("audio/") -> MediaStore.Audio.Media.EXTERNAL_CONTENT_URI
        else -> MediaStore.Images.Media.EXTERNAL_CONTENT_URI
    }

    /** ملف اختاره المستخدم (content://...): ننسخه داخل التطبيق باسمه الحقيقي ليقرأه ffmpeg */
    @Command
    fun importFile(invoke: Invoke) {
        val args = invoke.parseArgs(ImportArgs::class.java)
        thread {
            try {
                val uri = Uri.parse(args.uri)
                val resolver = activity.contentResolver
                var name = uri.lastPathSegment?.substringAfterLast('/') ?: "file"
                resolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { c ->
                    if (c.moveToFirst()) c.getString(0)?.let { name = it }
                }
                name = name.replace("/", "_")
                val dir = File(args.dir)
                dir.mkdirs()
                val dest = File(dir, name)
                resolver.openInputStream(uri).use { input ->
                    if (input == null) throw IllegalStateException("cannot open $uri")
                    dest.outputStream().use { input.copyTo(it, 1 shl 20) }
                }
                val ret = JSObject()
                ret.put("path", dest.absolutePath)
                invoke.resolve(ret)
            } catch (e: Throwable) {
                invoke.reject(e.message ?: e.toString())
            }
        }
    }

    private val fetchCancel = AtomicBoolean(false)

    /**
     * ينزّل ملفًا كبيرًا (نموذج الذكاء الاصطناعي) بشبكة أندرويد نفسها، ويكتبه في dest أثناء التنزيل
     * (Rust يقيس حجمه لعرض التقدّم). ينتهي عند الاكتمال، أو برفض عند الخطأ أو الإلغاء.
     */
    @Command
    fun fetchFile(invoke: Invoke) {
        val args = invoke.parseArgs(FetchArgs::class.java)
        fetchCancel.set(false)
        thread {
            val dest = File(args.dest)
            try {
                var url = URL(args.url)
                var conn: HttpURLConnection
                var hops = 0
                // نتبع التحويلات يدويًا (GitHub يحوّل من https إلى https على نطاق آخر)
                while (true) {
                    conn = url.openConnection() as HttpURLConnection
                    conn.instanceFollowRedirects = false
                    conn.connectTimeout = 30000
                    conn.readTimeout = 60000
                    conn.setRequestProperty("User-Agent", "Khama")
                    val code = conn.responseCode
                    if (code in 300..399 && hops < 8) {
                        url = URL(url, conn.getHeaderField("Location"))
                        conn.disconnect()
                        hops++
                        continue
                    }
                    if (code !in 200..299) throw IllegalStateException("HTTP $code")
                    break
                }
                dest.parentFile?.mkdirs()
                conn.inputStream.use { input ->
                    dest.outputStream().use { out ->
                        val buf = ByteArray(1 shl 16)
                        while (true) {
                            if (fetchCancel.get()) throw InterruptedException("canceled")
                            val n = input.read(buf)
                            if (n < 0) break
                            out.write(buf, 0, n)
                        }
                    }
                }
                conn.disconnect()
                invoke.resolve(JSObject())
            } catch (e: Throwable) {
                dest.delete()
                invoke.reject(e.message ?: e.toString())
            }
        }
    }

    @Command
    fun cancelFetch(invoke: Invoke) {
        fetchCancel.set(true)
        invoke.resolve(JSObject())
    }

    /**
     * تحديث التطبيق من داخله: يفتح مثبّت أندرويد على ملف APK نزّلناه في مجلد الكاش.
     * أول مرة يطلب أندرويد السماح لخامة بتثبيت التطبيقات: نفتح تلك الشاشة ونعيد needsPermission،
     * والواجهة تعيد المحاولة عند الرجوع.
     */
    @Command
    fun installApk(invoke: Invoke) {
        val args = invoke.parseArgs(InstallArgs::class.java)
        try {
            val ret = JSObject()
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && !activity.packageManager.canRequestPackageInstalls()) {
                val intent = Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:" + activity.packageName))
                activity.startActivity(intent)
                ret.put("needsPermission", true)
                invoke.resolve(ret)
                return
            }
            val uri = FileProvider.getUriForFile(activity, activity.packageName + ".fileprovider", File(args.path))
            val intent = Intent(Intent.ACTION_VIEW)
                .setDataAndType(uri, "application/vnd.android.package-archive")
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
            activity.startActivity(intent)
            ret.put("needsPermission", false)
            invoke.resolve(ret)
        } catch (e: Throwable) {
            invoke.reject(e.message ?: e.toString())
        }
    }
}
