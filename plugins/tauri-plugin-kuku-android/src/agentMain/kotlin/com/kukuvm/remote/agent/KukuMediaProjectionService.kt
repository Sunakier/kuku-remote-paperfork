package com.kukuvm.remote.agent

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.graphics.PixelFormat
import android.hardware.display.DisplayManager
import android.hardware.display.VirtualDisplay
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioPlaybackCaptureConfiguration
import android.media.AudioRecord
import android.media.Image
import android.media.ImageReader
import android.media.MediaCodec
import android.media.MediaCodecInfo
import android.media.MediaFormat
import android.media.projection.MediaProjection
import android.media.projection.MediaProjectionManager
import android.os.BatteryManager
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.HandlerThread
import android.os.IBinder
import android.os.PowerManager
import android.os.Process
import android.os.SystemClock
import android.util.DisplayMetrics
import android.util.Log
import android.view.Display
import android.view.Surface
import androidx.core.content.ContextCompat
import java.nio.ByteBuffer
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicLong
import kotlin.math.max
import kotlin.math.roundToInt

/**
 * Encoded H.264 / HEVC Annex-B access unit produced by Android hardware [MediaCodec].
 */
data class EncodedAndroidH264Frame(
    val seq: Long,
    val width: Int,
    val height: Int,
    val keyframe: Boolean,
    val isHevc: Boolean,
    val annexB: ByteArray,
)

/**
 * Foreground MediaProjection service for low-latency hardware video encoding + live session notice.
 *
 * Dual-mode capture pipeline:
 * - **Hardware Video Mode (default)**: Single `VirtualDisplay` renders directly onto
 *   `MediaCodec.createInputSurface()` (`video/avc` or `video/hevc`, `COLOR_FormatSurface`,
 *   0 B-frames, low latency, up to 120Hz, zero CPU pixel readback) producing Annex-B NALUs
 *   with SPS/PPS/VPS guaranteed on every IDR keyframe.
 * - **RGBA Fallback Mode**: Reuses the existing `VirtualDisplay` via `setSurface(imageReader.surface)`
 *   without recreating `MediaProjection` when raw RGBA snapshots are requested.
 */
class KukuMediaProjectionService : Service() {

    private var projection: MediaProjection? = null
    private var mediaProjectionCallback: MediaProjection.Callback? = null
    private var virtualDisplay: VirtualDisplay? = null
    private var imageReader: ImageReader? = null
    private var mediaCodec: MediaCodec? = null
    private var codecInputSurface: Surface? = null
    private var captureThread: HandlerThread? = null
    private var captureHandler: Handler? = null
    private var encoderDrainThread: Thread? = null
    private val audioStateLock = Any()
    private var audioRecord: AudioRecord? = null
    private var audioCaptureThread: Thread? = null
    private var displayListener: DisplayManager.DisplayListener? = null

    @Volatile
    private var currentWidth: Int = 720

    @Volatile
    private var currentHeight: Int = 1280

    @Volatile
    private var currentDpi: Int = 320

    @Volatile
    private var cachedSpsPps: ByteArray? = null

    private val runningEncoder = AtomicBoolean(false)
    private val lastVclEmittedAtMs = AtomicLong(0L)
    private val lastStaticNudgeAtMs = AtomicLong(0L)

    private val rotationReconfigRunnable = Runnable {
        if (!capturing.get()) return@Runnable
        val (newW, newH, newDpi) = computeEvenCaptureBounds()
        if (newW != currentWidth || newH != currentHeight || newDpi != currentDpi) {
            reconfigureSurfaceImmediate(newW, newH, newDpi, preferH264.get())
        }
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_DISCONNECT_SESSIONS -> {
                KukuAccessibilityService.triggerEmergencyDisconnect("notification_disconnect")
                updateNoticeInternal(0, "", "")
                return START_NOT_STICKY
            }

            ACTION_STOP_CAPTURE -> {
                KukuAccessibilityService.triggerEmergencyDisconnect("notification_stop_button")
                stopCaptureInternal()
                stopSelf()
                return START_NOT_STICKY
            }

            ACTION_START_CAPTURE -> {
                val resultCode = intent.getIntExtra(EXTRA_RESULT_CODE, Int.MIN_VALUE)
                val dataIntent: Intent? = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    intent.getParcelableExtra(EXTRA_DATA_INTENT, Intent::class.java)
                } else {
                    @Suppress("DEPRECATION")
                    intent.getParcelableExtra(EXTRA_DATA_INTENT)
                }
                if (resultCode == Int.MIN_VALUE || dataIntent == null) {
                    if (!capturing.get()) {
                        stopSelf()
                    }
                    return START_NOT_STICKY
                }

                ensureNotificationChannel()
                val notice = buildAntiSpyNotification(
                    activeCount = 0,
                    peerLabel = intent.getStringExtra(EXTRA_PEER_LABEL),
                    activityLabel = null,
                )
                try {
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                        startForeground(
                            NOTIFICATION_ID,
                            notice,
                            ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROJECTION,
                        )
                    } else {
                        startForeground(NOTIFICATION_ID, notice)
                    }
                } catch (t: Throwable) {
                    Log.w(TAG, "startForeground(MEDIA_PROJECTION) rejected by OS: ${t.message}")
                    stopSelf()
                    return START_NOT_STICKY
                }

                val dm = resources.displayMetrics
                val defaultW = (dm.widthPixels.coerceAtLeast(360)) and -2
                val defaultH = (dm.heightPixels.coerceAtLeast(640)) and -2
                val defaultDpi = dm.densityDpi.coerceAtLeast(160)
                val width = (intent.getIntExtra(EXTRA_WIDTH, defaultW).coerceIn(320, 4096)) and -2
                val height = (intent.getIntExtra(EXTRA_HEIGHT, defaultH).coerceIn(320, 4096)) and -2
                val dpi = intent.getIntExtra(EXTRA_DPI, defaultDpi).coerceIn(120, 640)

                startCaptureInternal(resultCode, dataIntent, width, height, dpi)
            }
        }
        return START_NOT_STICKY
    }

    override fun onDestroy() {
        stopCaptureInternal()
        super.onDestroy()
    }

    private fun abortForegroundStartup() {
        stopCaptureInternal()
        runCatching { stopForeground(STOP_FOREGROUND_REMOVE) }
        stopSelf()
    }

    private fun startCaptureInternal(
        resultCode: Int,
        dataIntent: Intent,
        width: Int,
        height: Int,
        dpi: Int,
    ) {
        stopCaptureInternal()
        val manager = getSystemService(MediaProjectionManager::class.java) ?: run {
            abortForegroundStartup()
            return
        }
        val mediaProjection = try {
            manager.getMediaProjection(resultCode, dataIntent)
        } catch (t: Throwable) {
            Log.w(TAG, "getMediaProjection failed: ${t.message}")
            null
        } ?: run {
            abortForegroundStartup()
            return
        }
        val thread = HandlerThread("kuku-media-projection", Process.THREAD_PRIORITY_DISPLAY).apply { start() }
        val handler = Handler(thread.looper)

        currentWidth = width and -2
        currentHeight = height and -2
        currentDpi = dpi
        projection = mediaProjection
        captureThread = thread
        captureHandler = handler
        activeService = this

        val callback = object : MediaProjection.Callback() {
            override fun onStop() {
                if (projection !== mediaProjection) return
                KukuAccessibilityService.triggerEmergencyDisconnect("media_projection_stopped")
                stopCaptureInternal()
                stopSelf()
            }
        }
        mediaProjectionCallback = callback
        mediaProjection.registerCallback(callback, handler)

        val surface = setupActiveCaptureSurface(currentWidth, currentHeight, preferH264.get())
            ?: run {
                abortForegroundStartup()
                return
            }

        val display = try {
            mediaProjection.createVirtualDisplay(
                "kuku-remote-capture",
                currentWidth,
                currentHeight,
                currentDpi,
                DisplayManager.VIRTUAL_DISPLAY_FLAG_AUTO_MIRROR,
                surface,
                null,
                handler,
            )
        } catch (t: Throwable) {
            Log.w(TAG, "createVirtualDisplay failed: ${t.message}")
            null
        } ?: run {
            abortForegroundStartup()
            return
        }
        virtualDisplay = display
        capturing.set(true)
        pushNativeAgentStatus(true)
        registerDisplayRotationWatcher(handler)
        ensureAudioPlaybackCaptureStarted()
    }

    private fun pushNativeAgentStatus(isCapturingNow: Boolean) {
        val pm = getSystemService(Context.POWER_SERVICE) as? PowerManager
        val bm = getSystemService(Context.BATTERY_SERVICE) as? BatteryManager
        val batteryPct = bm?.getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY)
            ?.takeIf { it in 0..100 } ?: -1
        val maxHz = queryMaxDisplayRefreshHz(this)
        KukuNativeBridge.onAgentStatus(
            capturing = isCapturingNow,
            a11yGranted = KukuAccessibilityService.isConnected() || KukuAccessibilityService.instance != null,
            screenOff = pm?.isInteractive == false,
            batteryPercent = batteryPct,
            charging = bm?.isCharging == true,
            maxRefreshHz = maxHz,
        )
    }

    /**
     * Optional zero-crash Android 10+ (API 29+) internal system audio capture (`AudioPlaybackCapture`).
     * Strictly guarded by `ContextCompat.checkSelfPermission(..., RECORD_AUDIO)` and explicit
     * `SecurityException | IllegalArgumentException | UnsupportedOperationException` handlers so a
     * denied runtime mic permission or restricted OEM audio policy never interrupts video capture.
     */
    private fun ensureAudioPlaybackCaptureStarted() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) return
        if (!capturing.get()) return
        if (KukuAccessibilityService.activeSessionCount() <= 0) return
        if (ContextCompat.checkSelfPermission(this, Manifest.permission.RECORD_AUDIO) !=
            PackageManager.PERMISSION_GRANTED
        ) {
            return
        }
        val mediaProjection = projection ?: return

        synchronized(audioStateLock) {
            if (audioRecord != null && audioCaptureThread?.isAlive == true) {
                return
            }
            audioRecord?.let { stale ->
                runCatching { stale.stop() }
                runCatching { stale.release() }
            }
            audioRecord = null
            audioCaptureThread = null
            audioActive.set(false)

            var createdRecord: AudioRecord? = null
            try {
                val pbCfg = AudioPlaybackCaptureConfiguration.Builder(mediaProjection)
                    .addMatchingUsage(AudioAttributes.USAGE_MEDIA)
                    .addMatchingUsage(AudioAttributes.USAGE_GAME)
                    .addMatchingUsage(AudioAttributes.USAGE_UNKNOWN)
                    .excludeUid(Process.myUid())
                    .build()
                val fmt = AudioFormat.Builder()
                    .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                    .setSampleRate(24_000)
                    .setChannelMask(AudioFormat.CHANNEL_IN_STEREO)
                    .build()
                val minBuf = AudioRecord.getMinBufferSize(
                    24_000,
                    AudioFormat.CHANNEL_IN_STEREO,
                    AudioFormat.ENCODING_PCM_16BIT,
                ).coerceAtLeast(1920 * 4)
                val rec = AudioRecord.Builder()
                    .setAudioFormat(fmt)
                    .setBufferSizeInBytes(minBuf)
                    .setAudioPlaybackCaptureConfig(pbCfg)
                    .build()
                createdRecord = rec
                if (rec.state != AudioRecord.STATE_INITIALIZED) {
                    runCatching { rec.release() }
                    return
                }
                rec.startRecording()
                if (rec.recordingState != AudioRecord.RECORDSTATE_RECORDING) {
                    runCatching { rec.stop() }
                    runCatching { rec.release() }
                    return
                }
                audioRecord = rec
                audioActive.set(true)
                val t = Thread({
                    Process.setThreadPriority(Process.THREAD_PRIORITY_URGENT_AUDIO)
                    // 480 stereo frames * 2 channels = 960 signed 16-bit samples (20ms @ 24_000 Hz)
                    val frameShorts = ShortArray(960)
                    try {
                        while (capturing.get() && audioRecord === rec) {
                            var offset = 0
                            var broken = false
                            while (offset < frameShorts.size && capturing.get()) {
                                val n = try {
                                    rec.read(
                                        frameShorts,
                                        offset,
                                        frameShorts.size - offset,
                                        AudioRecord.READ_BLOCKING,
                                    )
                                } catch (_: Throwable) {
                                    -1
                                }
                                if (n <= 0) {
                                    broken = true
                                    break
                                }
                                offset += n
                            }
                            if (broken) break
                            if (!KukuNativeBridge.pushAudioPcm16(frameShorts)) {
                                val fallbackLe = ByteArray(frameShorts.size * 2)
                                var bi = 0
                                for (s in frameShorts) {
                                    val v = s.toInt()
                                    fallbackLe[bi] = (v and 0xff).toByte()
                                    fallbackLe[bi + 1] = ((v ushr 8) and 0xff).toByte()
                                    bi += 2
                                }
                                enqueueAudioPcm24k(fallbackLe)
                            }
                        }
                    } finally {
                        if (audioRecord === rec) {
                            audioActive.set(false)
                        }
                    }
                }, "kuku-audio-playback-cap")
                t.isDaemon = true
                t.start()
                audioCaptureThread = t
            } catch (e: SecurityException) {
                Log.w(TAG, "AudioPlaybackCapture denied by OS security policy: ${e.message}")
                createdRecord?.let { runCatching { it.release() } }
            } catch (e: IllegalArgumentException) {
                Log.w(TAG, "AudioPlaybackCapture unsupported format/config: ${e.message}")
                createdRecord?.let { runCatching { it.release() } }
            } catch (e: UnsupportedOperationException) {
                Log.w(TAG, "AudioPlaybackCapture unsupported on this device: ${e.message}")
                createdRecord?.let { runCatching { it.release() } }
            } catch (t: Throwable) {
                Log.w(TAG, "AudioPlaybackCapture skipped cleanly: ${t.message}")
                createdRecord?.let { runCatching { it.release() } }
            }
        }
    }

    private fun registerDisplayRotationWatcher(handler: Handler) {
        val dm = getSystemService(Context.DISPLAY_SERVICE) as? DisplayManager ?: return
        val listener = object : DisplayManager.DisplayListener {
            override fun onDisplayAdded(displayId: Int) {}
            override fun onDisplayRemoved(displayId: Int) {}
            override fun onDisplayChanged(displayId: Int) {
                if (displayId != Display.DEFAULT_DISPLAY || !capturing.get()) return
                handler.removeCallbacks(rotationReconfigRunnable)
                handler.postDelayed(rotationReconfigRunnable, 60L)
            }
        }
        dm.registerDisplayListener(listener, handler)
        displayListener = listener
    }

    private fun computeEvenCaptureBounds(): Triple<Int, Int, Int> {
        return computeCaptureBoundsForContext(this, targetMaxShortEdge.get())
    }

    private fun setupActiveCaptureSurface(width: Int, height: Int, useH264: Boolean): Surface? {
        if (useH264) {
            val h264Surface = startHardwareVideoEncoder(width, height, preferHevc.get())
            if (h264Surface != null) {
                h264Active.set(true)
                return h264Surface
            }
        }
        h264Active.set(false)
        return startImageReaderCapture(width, height)
    }

    private fun reconfigureSurfaceForSize(width: Int, height: Int, useH264: Boolean) {
        val handler = captureHandler ?: return
        val dpi = currentDpi
        handler.post {
            reconfigureSurfaceImmediate(width, height, dpi, useH264)
        }
    }

    private fun reconfigureSurfaceImmediate(width: Int, height: Int, dpi: Int, useH264: Boolean) {
        if (!capturing.get()) return
        val vd = virtualDisplay ?: return
        // Android 14/15+ rule: NEVER recreate MediaProjection or call createVirtualDisplay twice!
        // Detach the surface from the existing VirtualDisplay BEFORE releasing the old encoder
        // so SurfaceFlinger never queues buffers into an abandoned BufferQueue during rotation.
        runCatching { vd.surface = null }
        stopEncoderAndReaderOnly()
        currentWidth = (width.coerceAtLeast(360)) and -2
        currentHeight = (height.coerceAtLeast(360)) and -2
        currentDpi = dpi.coerceIn(120, 640)
        val newSurface = setupActiveCaptureSurface(currentWidth, currentHeight, useH264)
            ?: return
        runCatching {
            vd.resize(currentWidth, currentHeight, currentDpi)
            vd.surface = newSurface
        }
        captureHandler?.postDelayed({ requestSyncFrameInternal() }, 60L)
    }

    private fun startHardwareVideoEncoder(width: Int, height: Int, tryHevc: Boolean): Surface? {
        if (tryHevc) {
            val hevcSurface = tryStartCodecByMime(MediaFormat.MIMETYPE_VIDEO_HEVC, width, height, isHevc = true)
            if (hevcSurface != null) {
                return hevcSurface
            }
        }
        return tryStartCodecByMime(MediaFormat.MIMETYPE_VIDEO_AVC, width, height, isHevc = false)
    }

    private fun selectAvcLevel(width: Int, height: Int, fps: Int): Int {
        val mbPerFrame = ((width + 15) / 16) * ((height + 15) / 16)
        val mbPerSec = mbPerFrame.toLong() * fps.coerceAtLeast(1).toLong()
        return when {
            mbPerFrame <= 3_600 && mbPerSec <= 108_000L -> MediaCodecInfo.CodecProfileLevel.AVCLevel31
            mbPerFrame <= 8_192 && mbPerSec <= 245_760L -> MediaCodecInfo.CodecProfileLevel.AVCLevel4
            mbPerFrame <= 8_704 && mbPerSec <= 522_240L -> MediaCodecInfo.CodecProfileLevel.AVCLevel42
            mbPerFrame <= 22_080 && mbPerSec <= 589_824L -> MediaCodecInfo.CodecProfileLevel.AVCLevel5
            mbPerFrame <= 36_864 && mbPerSec <= 983_040L -> MediaCodecInfo.CodecProfileLevel.AVCLevel51
            else -> MediaCodecInfo.CodecProfileLevel.AVCLevel52
        }
    }

    private fun clampEncoderFpsForCodec(codec: MediaCodec, mime: String, width: Int, height: Int, desiredFps: Int): Int {
        val base = desiredFps.coerceIn(15, 120)
        val upperSupported = runCatching {
            codec.codecInfo
                .getCapabilitiesForType(mime)
                ?.videoCapabilities
                ?.getSupportedFrameRatesFor(width, height)
                ?.upper
                ?.toInt()
        }.getOrNull()
        return if (upperSupported != null && upperSupported >= 15) {
            base.coerceAtMost(upperSupported.coerceAtMost(120))
        } else {
            base
        }
    }

    private fun applyLowLatencyVideoFlags(
        fmt: MediaFormat,
        bps: Int,
        maxFps: Int,
        includeSyncHeaderPrepend: Boolean,
    ) {
        fmt.setInteger(
            MediaFormat.KEY_COLOR_FORMAT,
            MediaCodecInfo.CodecCapabilities.COLOR_FormatSurface,
        )
        fmt.setInteger(MediaFormat.KEY_BIT_RATE, bps)
        fmt.setInteger(MediaFormat.KEY_FRAME_RATE, maxFps)
        fmt.setLong(MediaFormat.KEY_REPEAT_PREVIOUS_FRAME_AFTER, 100_000L)
        fmt.setInteger(MediaFormat.KEY_I_FRAME_INTERVAL, 2)
        fmt.setInteger(MediaFormat.KEY_PRIORITY, 0)
        fmt.setInteger(MediaFormat.KEY_OPERATING_RATE, maxFps)
        fmt.setInteger(MediaFormat.KEY_COLOR_STANDARD, MediaFormat.COLOR_STANDARD_BT709)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            fmt.setInteger(MediaFormat.KEY_MAX_B_FRAMES, 0)
            if (includeSyncHeaderPrepend) {
                fmt.setInteger(MediaFormat.KEY_PREPEND_HEADER_TO_SYNC_FRAMES, 1)
            }
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            fmt.setInteger(MediaFormat.KEY_LOW_LATENCY, 1)
        }
        // Vendor hardware low-latency keys (silently ignored on unsupported SoCs)
        fmt.setInteger("vendor.qti-ext-enc-low-latency.enable", 1)
        fmt.setInteger("vendor.rtc-ext-enc-low-latency.enable", 1)
        fmt.setInteger("vendor.mtk-ext-venc-low-latency.enable", 1)
        fmt.setInteger("vendor.hisi-ext-low-latency-video-dec.video-scene-for-low-latency-req", 1)
    }

    private fun tryStartCodecByMime(mime: String, width: Int, height: Int, isHevc: Boolean): Surface? {
        val codec = runCatching { MediaCodec.createEncoderByType(mime) }.getOrNull() ?: return null
        return try {
            val desiredFps = targetFps.get().coerceIn(15, 120)
            val maxFps = clampEncoderFpsForCodec(codec, mime, width, height, desiredFps)
            val bps = targetBitrateBps.get().coerceIn(400_000, 28_000_000)

            val primaryFmt = MediaFormat.createVideoFormat(mime, width, height).apply {
                applyLowLatencyVideoFlags(this, bps, maxFps, includeSyncHeaderPrepend = true)
                if (!isHevc) {
                    setInteger(
                        MediaFormat.KEY_PROFILE,
                        MediaCodecInfo.CodecProfileLevel.AVCProfileBaseline,
                    )
                    setInteger(
                        MediaFormat.KEY_LEVEL,
                        selectAvcLevel(width, height, maxFps),
                    )
                }
            }
            try {
                codec.configure(primaryFmt, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
            } catch (_: Throwable) {
                try {
                    val noProfileFmt = MediaFormat.createVideoFormat(mime, width, height).apply {
                        applyLowLatencyVideoFlags(this, bps, maxFps, includeSyncHeaderPrepend = true)
                    }
                    codec.configure(noProfileFmt, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
                } catch (_: Throwable) {
                    val compatFmt = MediaFormat.createVideoFormat(mime, width, height).apply {
                        applyLowLatencyVideoFlags(this, bps, maxFps, includeSyncHeaderPrepend = false)
                    }
                    codec.configure(compatFmt, null, null, MediaCodec.CONFIGURE_FLAG_ENCODE)
                }
            }
            val surface = codec.createInputSurface()
            codec.start()

            cachedSpsPps = null
            lastVclEmittedAtMs.set(0L)
            mediaCodec = codec
            codecInputSurface = surface
            runningEncoder.set(true)

            val drain = Thread({
                drainMediaCodecLoop(codec, width, height, isHevc)
            }, "kuku-mediacodec-drain")
            drain.isDaemon = true
            drain.start()
            encoderDrainThread = drain
            captureHandler?.postDelayed({ requestSyncFrameInternal() }, 100L)
            surface
        } catch (_: Throwable) {
            runCatching { codec.release() }
            null
        }
    }

    private fun extractCsdFromOutputFormat(fmt: MediaFormat): ByteArray? {
        val parts = ArrayList<ByteArray>(3)
        var total = 0
        for (key in arrayOf("csd-0", "csd-1", "csd-2")) {
            val bb = runCatching { fmt.getByteBuffer(key) }.getOrNull() ?: continue
            val dup = bb.duplicate()
            val rem = dup.remaining()
            if (rem > 0) {
                val arr = ByteArray(rem)
                dup.get(arr)
                parts.add(arr)
                total += rem
            }
        }
        if (total == 0) return null
        val merged = ByteArray(total)
        var pos = 0
        for (p in parts) {
            System.arraycopy(p, 0, merged, pos, p.size)
            pos += p.size
        }
        return merged
    }

    private fun drainMediaCodecLoop(codec: MediaCodec, width: Int, height: Int, isHevc: Boolean) {
        Process.setThreadPriority(Process.THREAD_PRIORITY_URGENT_DISPLAY)
        val info = MediaCodec.BufferInfo()
        var emittedAnyVcl = false
        while (runningEncoder.get()) {
            val outIndex = try {
                codec.dequeueOutputBuffer(info, 12_000L)
            } catch (_: Throwable) {
                break
            }
            if (outIndex == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
                runCatching { codec.outputFormat }
                    .getOrNull()
                    ?.let { fmt ->
                        extractCsdFromOutputFormat(fmt)?.let { csd ->
                            cachedSpsPps = csd
                        }
                    }
                continue
            }
            if (outIndex >= 0) {
                try {
                    val buf = codec.getOutputBuffer(outIndex)
                    if (buf != null && info.size > 0) {
                        buf.position(info.offset)
                        buf.limit(info.offset + info.size)
                        val chunk = ByteArray(info.size)
                        buf.get(chunk)

                        val isConfig = (info.flags and MediaCodec.BUFFER_FLAG_CODEC_CONFIG) != 0
                        if (isConfig) {
                            cachedSpsPps = chunk
                        } else {
                            val isKey = ((info.flags and MediaCodec.BUFFER_FLAG_KEY_FRAME) != 0) || !emittedAnyVcl
                            emittedAnyVcl = true
                            lastVclEmittedAtMs.set(SystemClock.uptimeMillis())
                            val payload = if (isKey) {
                                val hasInlinePs = containsParameterSets(chunk, isHevc)
                                if (hasInlinePs && cachedSpsPps == null) {
                                    extractLeadingParameterSets(chunk, isHevc)?.let { ps ->
                                        cachedSpsPps = ps
                                    }
                                }
                                val csd = cachedSpsPps
                                if (!hasInlinePs && csd != null && csd.isNotEmpty()) {
                                    ByteArray(csd.size + chunk.size).also { out ->
                                        System.arraycopy(csd, 0, out, 0, csd.size)
                                        System.arraycopy(chunk, 0, out, csd.size, chunk.size)
                                    }
                                } else {
                                    chunk
                                }
                            } else {
                                chunk
                            }
                            dispatchEncodedAccessUnit(width, height, isKey, isHevc, payload)
                        }
                    }
                } finally {
                    runCatching { codec.releaseOutputBuffer(outIndex, false) }
                }
            }
        }
    }

    private fun dispatchEncodedAccessUnit(
        width: Int,
        height: Int,
        isKey: Boolean,
        isHevc: Boolean,
        payload: ByteArray,
    ) {
        if (isKey) {
            cachedLatestIdr = EncodedAndroidH264Frame(
                seq = h264Sequence.get() + 1L,
                width = width,
                height = height,
                keyframe = true,
                isHevc = isHevc,
                annexB = payload,
            )
        }
        if (!KukuNativeBridge.onEncodedFrame(width, height, 0, isKey, isHevc, payload)) {
            enqueueH264Frame(width, height, isKey, isHevc, payload)
        } else {
            latestWidth = width
            latestHeight = height
            h264Sequence.incrementAndGet()
        }
    }

    private fun findAnnexBStartCode(data: ByteArray, from: Int): Pair<Int, Int>? {
        var i = from
        val end = data.size - 3
        while (i <= end) {
            if (data[i].toInt() == 0 && data[i + 1].toInt() == 0) {
                if (data[i + 2].toInt() == 1) {
                    return i to 3
                }
                if (i + 3 < data.size && data[i + 2].toInt() == 0 && data[i + 3].toInt() == 1) {
                    return i to 4
                }
            }
            i++
        }
        return null
    }

    private fun containsParameterSets(annexB: ByteArray, isHevc: Boolean): Boolean {
        var hasSps = false
        var hasPps = false
        var cursor = 0
        var scannedNals = 0
        while (cursor < annexB.size && scannedNals < 12) {
            val (startIdx, scLen) = findAnnexBStartCode(annexB, cursor) ?: break
            val hdrIdx = startIdx + scLen
            if (hdrIdx >= annexB.size) break
            if (isHevc) {
                val nalType = (annexB[hdrIdx].toInt() ushr 1) and 0x3f
                if (nalType == 33) hasSps = true
                if (nalType == 34) hasPps = true
                if (nalType in 0..31) break
            } else {
                val nalType = annexB[hdrIdx].toInt() and 0x1f
                if (nalType == 7) hasSps = true
                if (nalType == 8) hasPps = true
                if (nalType == 1 || nalType == 5) break
            }
            if (hasSps && hasPps) return true
            cursor = hdrIdx + 1
            scannedNals++
        }
        return hasSps && hasPps
    }

    private fun extractLeadingParameterSets(annexB: ByteArray, isHevc: Boolean): ByteArray? {
        var firstPsStart = -1
        var vclStart = -1
        var cursor = 0
        var scannedNals = 0
        while (cursor < annexB.size && scannedNals < 12) {
            val (startIdx, scLen) = findAnnexBStartCode(annexB, cursor) ?: break
            val hdrIdx = startIdx + scLen
            if (hdrIdx >= annexB.size) break
            val isPs: Boolean
            val isVcl: Boolean
            if (isHevc) {
                val nalType = (annexB[hdrIdx].toInt() ushr 1) and 0x3f
                isPs = nalType in 32..34
                isVcl = nalType in 0..31
            } else {
                val nalType = annexB[hdrIdx].toInt() and 0x1f
                isPs = nalType == 7 || nalType == 8
                isVcl = nalType == 1 || nalType == 5
            }
            if (isPs && firstPsStart < 0) {
                firstPsStart = startIdx
            }
            if (isVcl) {
                vclStart = startIdx
                break
            }
            cursor = hdrIdx + 1
            scannedNals++
        }
        if (firstPsStart >= 0 && vclStart > firstPsStart) {
            return annexB.copyOfRange(firstPsStart, vclStart)
        }
        return null
    }

    private fun startImageReaderCapture(width: Int, height: Int): Surface {
        val handler = captureHandler
        val reader = ImageReader.newInstance(width, height, PixelFormat.RGBA_8888, 2)
        reader.setOnImageAvailableListener({ r ->
            var image: Image? = null
            try {
                image = r.acquireLatestImage() ?: return@setOnImageAvailableListener
                extractLatestFrame(image, width, height)
            } finally {
                image?.close()
            }
        }, handler)
        imageReader = reader
        return reader.surface
    }

    private fun stopEncoderAndReaderOnly() {
        runningEncoder.set(false)
        encoderDrainThread?.interrupt()
        encoderDrainThread = null
        runCatching { mediaCodec?.stop() }
        runCatching { mediaCodec?.release() }
        mediaCodec = null
        runCatching { codecInputSurface?.release() }
        codecInputSurface = null
        runCatching { imageReader?.close() }
        imageReader = null
        cachedSpsPps = null
        h264Active.set(false)
    }

    private fun stopAudioPlaybackCaptureOnly() {
        synchronized(audioStateLock) {
            audioActive.set(false)
            audioRecord?.let { rec ->
                runCatching { rec.stop() }
                runCatching { rec.release() }
            }
            audioRecord = null
            audioCaptureThread?.interrupt()
            audioCaptureThread = null
        }
        synchronized(audioLock) {
            audioQueue.clear()
        }
    }

    private fun stopCaptureInternal() {
        capturing.set(false)
        pushNativeAgentStatus(false)
        captureHandler?.removeCallbacks(rotationReconfigRunnable)
        displayListener?.let { listener ->
            (getSystemService(Context.DISPLAY_SERVICE) as? DisplayManager)
                ?.unregisterDisplayListener(listener)
        }
        displayListener = null
        runCatching { virtualDisplay?.surface = null }
        stopEncoderAndReaderOnly()
        stopAudioPlaybackCaptureOnly()
        virtualDisplay?.release()
        virtualDisplay = null
        val prevProjection = projection
        val prevCallback = mediaProjectionCallback
        projection = null
        mediaProjectionCallback = null
        if (prevProjection != null && prevCallback != null) {
            runCatching { prevProjection.unregisterCallback(prevCallback) }
        }
        runCatching { prevProjection?.stop() }
        captureThread?.quitSafely()
        captureThread = null
        captureHandler = null
        cachedLatestIdr = null
        synchronized(h264Lock) {
            h264Queue.clear()
        }
        if (activeService === this) {
            activeService = null
        }
    }

    private fun requestSyncFrameInternal() {
        ensureAudioPlaybackCaptureStarted()
        val codec = mediaCodec ?: return
        runCatching {
            val params = Bundle().apply {
                putInt(MediaCodec.PARAMETER_KEY_REQUEST_SYNC_FRAME, 0)
            }
            codec.setParameters(params)
        }
        val now = SystemClock.uptimeMillis()
        val lastEmit = lastVclEmittedAtMs.get()
        // On Android Surface-input MediaCodec, PARAMETER_KEY_REQUEST_SYNC_FRAME only marks the
        // NEXT incoming surface frame as IDR. When the phone screen is static for >=80ms,
        // VirtualDisplay stops repeating after 1 repeat and MediaCodec emits zero frames.
        // Nudging VirtualDisplay DPI by 1 (then restoring) on captureHandler forces SurfaceFlinger
        // to immediately composite 1 fresh frame onto codecInputSurface (<20ms), with a 35ms
        // cached SPS/PPS+IDR fallback if the physical display panel is suspended.
        if (capturing.get() && runningEncoder.get() && (lastEmit == 0L || now - lastEmit >= 80L)) {
            val prevNudge = lastStaticNudgeAtMs.get()
            if (now - prevNudge < 50L || !lastStaticNudgeAtMs.compareAndSet(prevNudge, now)) {
                return
            }
            val handler = captureHandler ?: return
            handler.post {
                if (!capturing.get() || !runningEncoder.get()) return@post
                val seqBefore = h264Sequence.get()
                val activeCodec = mediaCodec ?: return@post
                runCatching {
                    activeCodec.setParameters(
                        Bundle().apply {
                            putInt(MediaCodec.PARAMETER_KEY_REQUEST_SYNC_FRAME, 0)
                        },
                    )
                }
                val vd = virtualDisplay
                val w = currentWidth
                val h = currentHeight
                val dpi = currentDpi
                if (vd != null && w > 0 && h > 0) {
                    val nudgeDpi = if (dpi < 640) dpi + 1 else dpi - 1
                    runCatching { vd.resize(w, h, nudgeDpi) }
                    handler.postDelayed({
                        if (capturing.get() && virtualDisplay === vd && currentWidth == w && currentHeight == h) {
                            runCatching { vd.resize(w, h, currentDpi) }
                        }
                    }, 16L)
                }
                handler.postDelayed({
                    if (!capturing.get() || !runningEncoder.get()) return@postDelayed
                    if (h264Sequence.get() == seqBefore) {
                        val cached = cachedLatestIdr
                        if (cached != null &&
                            cached.width == currentWidth &&
                            cached.height == currentHeight &&
                            cached.isHevc == preferHevc.get() &&
                            cached.annexB.isNotEmpty()
                        ) {
                            dispatchEncodedAccessUnit(
                                cached.width,
                                cached.height,
                                isKey = true,
                                isHevc = cached.isHevc,
                                payload = cached.annexB,
                            )
                        }
                    }
                }, 35L)
            }
        }
    }

    private fun updateBitrateInternal(bitrateBps: Int) {
        val clamped = bitrateBps.coerceIn(400_000, 28_000_000)
        if (kotlin.math.abs(clamped - targetBitrateBps.get()) < 24_000) return
        targetBitrateBps.set(clamped)
        val codec = mediaCodec ?: return
        runCatching {
            val params = Bundle().apply {
                putInt(MediaCodec.PARAMETER_KEY_VIDEO_BITRATE, clamped)
            }
            codec.setParameters(params)
        }
    }

    @Volatile
    private var lastShapeReconfigMs = 0L

    private fun updateStreamShapeInternal(maxShortEdge: Int?, fps: Int?, useHevc: Boolean?) {
        var needsReconfig = false
        val now = SystemClock.uptimeMillis()
        if (maxShortEdge != null) {
            // `maxShortEdge <= 0` (`Original`) unlocks up to `1600` short-edge (`1600x2560` / `1440x3200` 2K+)
            val normEdge = if (maxShortEdge <= 0) 1600 else maxShortEdge.coerceIn(540, 1600)
            val prevEdge = targetMaxShortEdge.get()
            if (prevEdge != normEdge && (!capturing.get() || now - lastShapeReconfigMs >= 3000L)) {
                targetMaxShortEdge.set(normEdge)
                needsReconfig = true
            }
        }
        if (fps != null) {
            val normFps = fps.coerceIn(15, 120)
            val prevFps = targetFps.getAndSet(normFps)
            if (prevFps != normFps) {
                mediaCodec?.let { codec ->
                    val mime = if (preferHevc.get()) {
                        MediaFormat.MIMETYPE_VIDEO_HEVC
                    } else {
                        MediaFormat.MIMETYPE_VIDEO_AVC
                    }
                    val effFps = clampEncoderFpsForCodec(codec, mime, currentWidth, currentHeight, normFps)
                    runCatching {
                        codec.setParameters(
                            Bundle().apply {
                                putInt(MediaFormat.KEY_OPERATING_RATE, effFps)
                            },
                        )
                    }
                }
            }
        }
        if (useHevc != null && preferHevc.getAndSet(useHevc) != useHevc) {
            needsReconfig = true
        }
        if (needsReconfig && capturing.get()) {
            val (newW, newH, newDpi) = computeEvenCaptureBounds()
            if (newW != currentWidth || newH != currentHeight || useHevc != null) {
                lastShapeReconfigMs = now
                val handler = captureHandler
                if (handler != null) {
                    handler.post {
                        reconfigureSurfaceImmediate(newW, newH, newDpi, preferH264.get())
                    }
                }
            }
        }
    }

    private fun setCaptureModeInternal(useH264: Boolean) {
        val prev = preferH264.getAndSet(useH264)
        if (!capturing.get()) return
        if (prev == useH264 && h264Active.get() == useH264) return
        reconfigureSurfaceForSize(currentWidth, currentHeight, useH264)
    }

    private fun extractLatestFrame(image: Image, width: Int, height: Int) {
        val plane = image.planes.firstOrNull() ?: return
        val buffer: ByteBuffer = plane.buffer
        val pixelStride = plane.pixelStride
        val rowStride = plane.rowStride
        val expectedRowBytes = width * pixelStride
        val rgba = ByteArray(width * height * 4)

        if (rowStride == expectedRowBytes && pixelStride == 4) {
            buffer.get(rgba, 0, rgba.size)
        } else {
            val rowScratch = ByteArray(rowStride)
            for (row in 0 until height) {
                val copyLen = minOf(rowStride, buffer.remaining())
                buffer.get(rowScratch, 0, copyLen)
                System.arraycopy(rowScratch, 0, rgba, row * width * 4, minOf(width * 4, copyLen))
            }
        }

        synchronized(frameLock) {
            latestRgbaFrame = rgba
            latestWidth = width
            latestHeight = height
            frameSequence.incrementAndGet()
        }
    }

    private fun ensureNotificationChannel() {
        val manager = getSystemService(NotificationManager::class.java) ?: return
        val channel = NotificationChannel(
            CHANNEL_ID,
            "KuKu Remote Host Session",
            NotificationManager.IMPORTANCE_LOW,
        ).apply {
            description = "Active remote control session indicator"
            setShowBadge(false)
            setSound(null, null)
            enableVibration(false)
        }
        manager.createNotificationChannel(channel)
    }

    private fun buildAntiSpyNotification(
        activeCount: Int,
        peerLabel: String?,
        activityLabel: String?,
    ): Notification {
        val stopIntent = Intent(this, KukuMediaProjectionService::class.java).apply {
            action = ACTION_STOP_CAPTURE
        }
        val stopPending = PendingIntent.getService(
            this,
            901,
            stopIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val disconnectIntent = Intent(this, KukuMediaProjectionService::class.java).apply {
            action = ACTION_DISCONNECT_SESSIONS
        }
        val disconnectPending = PendingIntent.getService(
            this,
            902,
            disconnectIntent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val builder = if (activeCount > 0) {
            val peerText = peerLabel?.takeIf { it.isNotBlank() } ?: "同账号远端设备"
            val actText = activityLabel?.takeIf { it.isNotBlank() } ?: "正在实时观看屏幕"
            Notification.Builder(this, CHANNEL_ID)
                .setContentTitle("正在被远程控制 · $peerText")
                .setContentText("$actText（点击下方按钮或连按两次音量下键立即断开）")
                .setSmallIcon(android.R.drawable.ic_menu_view)
                .setOngoing(true)
                .addAction(
                    Notification.Action.Builder(
                        null,
                        "断开本次连接",
                        disconnectPending,
                    ).build(),
                )
        } else {
            Notification.Builder(this, CHANNEL_ID)
                .setContentTitle("KuKu 远程被控待命中")
                .setContentText("本机被控已开启，当前暂无设备连入")
                .setSmallIcon(android.R.drawable.ic_menu_view)
                .setOngoing(true)
        }
        return builder
            .setOnlyAlertOnce(true)
            .addAction(
                Notification.Action.Builder(
                    null,
                    "关闭被控",
                    stopPending,
                ).build(),
            )
            .build()
    }

    @Volatile
    private var lastNotifiedSig: String = ""

    private fun updateNoticeInternal(activeCount: Int, peerLabel: String, activityLabel: String) {
        if (!capturing.get()) return
        if (activeCount > 0) {
            ensureAudioPlaybackCaptureStarted()
        } else {
            // Release idle AudioRecord when 0 controllers are connected, while keeping
            // MediaProjection + VirtualDisplay alive so Android 14+ single-use token persists.
            stopAudioPlaybackCaptureOnly()
        }
        val sig = "$activeCount|${peerLabel.trim()}"
        if (sig == lastNotifiedSig) return
        lastNotifiedSig = sig
        val manager = getSystemService(NotificationManager::class.java) ?: return
        runCatching {
            manager.notify(
                NOTIFICATION_ID,
                buildAntiSpyNotification(activeCount, peerLabel, activityLabel),
            )
        }
    }

    companion object {
        private const val TAG = "KukuMediaProjection"
        const val ACTION_START_CAPTURE = "com.kukuvm.remote.agent.START_CAPTURE"
        const val ACTION_START = ACTION_START_CAPTURE
        const val ACTION_STOP_CAPTURE = "com.kukuvm.remote.agent.STOP_CAPTURE"
        const val ACTION_DISCONNECT_SESSIONS = "com.kukuvm.remote.agent.DISCONNECT_SESSIONS"
        const val EXTRA_RESULT_CODE = "result_code"
        const val EXTRA_DATA_INTENT = "data_intent"
        const val EXTRA_RESULT_DATA = EXTRA_DATA_INTENT
        const val EXTRA_WIDTH = "width"
        const val EXTRA_HEIGHT = "height"
        const val EXTRA_DPI = "dpi"
        const val EXTRA_PEER_LABEL = "peer_label"

        private const val CHANNEL_ID = "kuku_remote_host_session_silent"
        private const val NOTIFICATION_ID = 4401

        @Volatile
        private var activeService: KukuMediaProjectionService? = null

        private val capturing = AtomicBoolean(false)
        private val preferH264 = AtomicBoolean(true)
        private val preferHevc = AtomicBoolean(false)
        private val h264Active = AtomicBoolean(false)
        private val audioActive = AtomicBoolean(false)
        private val targetBitrateBps = AtomicInteger(2_000_000)
        private val targetMaxShortEdge = AtomicInteger(720)
        private val targetFps = AtomicInteger(60)

        private val frameLock = Any()
        private val frameSequence = AtomicLong(0L)

        private val h264Lock = Any()
        private val h264Sequence = AtomicLong(0L)
        private val h264Queue = ArrayDeque<EncodedAndroidH264Frame>(64)

        private val audioLock = Any()
        private val audioQueue = ArrayDeque<ByteArray>(24)

        private fun enqueueAudioPcm24k(pcm1920: ByteArray) {
            synchronized(audioLock) {
                while (audioQueue.size >= 20) {
                    audioQueue.removeFirst()
                }
                audioQueue.addLast(pcm1920)
            }
        }

        fun drainAudioPcm24k(maxChunks: Int = 6): List<ByteArray> = synchronized(audioLock) {
            if (audioQueue.isEmpty()) return emptyList()
            val out = ArrayList<ByteArray>(minOf(maxChunks, audioQueue.size))
            while (out.size < maxChunks && audioQueue.isNotEmpty()) {
                out.add(audioQueue.removeFirst())
            }
            out
        }

        @Volatile
        private var latestRgbaFrame: ByteArray? = null

        @Volatile
        private var cachedLatestIdr: EncodedAndroidH264Frame? = null

        @Volatile
        private var latestWidth: Int = 0

        @Volatile
        private var latestHeight: Int = 0

        fun isCapturing(): Boolean = capturing.get()

        fun isH264Active(): Boolean = h264Active.get()

        fun isAudioCaptureActive(): Boolean = audioActive.get()

        fun ensureAudioCapture() {
            activeService?.ensureAudioPlaybackCaptureStarted()
        }

        fun latestFrameSeq(): Long = frameSequence.get()

        fun latestH264Seq(): Long = h264Sequence.get()

        fun queryMaxDisplayRefreshHz(context: Context): Int {
            val dm = context.getSystemService(Context.DISPLAY_SERVICE) as? DisplayManager
            val disp = dm?.getDisplay(Display.DEFAULT_DISPLAY)
            if (disp != null) {
                val maxModeHz = runCatching {
                    disp.supportedModes.maxOfOrNull { it.refreshRate.roundToInt() }
                }.getOrNull()
                if (maxModeHz != null && maxModeHz >= 30) {
                    return maxModeHz.coerceIn(30, 120)
                }
                val curHz = runCatching { disp.refreshRate.roundToInt() }.getOrDefault(60)
                if (curHz >= 30) {
                    return curHz.coerceIn(30, 120)
                }
            }
            return 60
        }

        fun computeCaptureBoundsForContext(
            context: Context,
            shortEdgeOverride: Int? = null,
        ): Triple<Int, Int, Int> {
            var rawW = 0
            var rawH = 0
            var rawDpi = 0
            val dmService = context.getSystemService(Context.DISPLAY_SERVICE) as? DisplayManager
            val disp = dmService?.getDisplay(Display.DEFAULT_DISPLAY)
            if (disp != null) {
                val realMetrics = DisplayMetrics()
                @Suppress("DEPRECATION")
                runCatching { disp.getRealMetrics(realMetrics) }
                if (realMetrics.widthPixels > 0 && realMetrics.heightPixels > 0) {
                    rawW = realMetrics.widthPixels
                    rawH = realMetrics.heightPixels
                    rawDpi = realMetrics.densityDpi
                } else {
                    val mode = runCatching { disp.mode }.getOrNull()
                    if (mode != null && mode.physicalWidth > 0 && mode.physicalHeight > 0) {
                        val rot = runCatching { disp.rotation }.getOrDefault(Surface.ROTATION_0)
                        val swapped = rot == Surface.ROTATION_90 || rot == Surface.ROTATION_270
                        rawW = if (swapped) mode.physicalHeight else mode.physicalWidth
                        rawH = if (swapped) mode.physicalWidth else mode.physicalHeight
                    }
                }
            }
            val fallbackDm = context.resources.displayMetrics
            if (rawW <= 0 || rawH <= 0) {
                rawW = fallbackDm.widthPixels
                rawH = fallbackDm.heightPixels
            }
            if (rawDpi <= 0) {
                rawDpi = fallbackDm.densityDpi
            }
            rawW = rawW.coerceAtLeast(360)
            rawH = rawH.coerceAtLeast(360)
            val cleanDpi = rawDpi.coerceIn(120, 640)

            val shortLimit = (shortEdgeOverride ?: targetMaxShortEdge.get()).let {
                if (it <= 0) 1600 else it.coerceIn(540, 1600)
            }
            val maxLongCap = when {
                shortLimit >= 1440 -> 3200
                shortLimit >= 1080 -> 2400
                else -> 1600
            }
            val longEdge = max(rawW, rawH)
            var scale = if (longEdge > maxLongCap) maxLongCap.toDouble() / longEdge else 1.0
            val curShort = minOf(rawW, rawH) * scale
            if (curShort > shortLimit) {
                scale *= shortLimit.toDouble() / curShort
            }
            val capW = ((rawW * scale).roundToInt().coerceAtLeast(360)) and -2
            val capH = ((rawH * scale).roundToInt().coerceAtLeast(360)) and -2
            return Triple(capW, capH, cleanDpi)
        }

        private fun enqueueH264Frame(
            width: Int,
            height: Int,
            keyframe: Boolean,
            isHevc: Boolean,
            payload: ByteArray,
        ) {
            val seq = h264Sequence.incrementAndGet()
            val unit = EncodedAndroidH264Frame(
                seq = seq,
                width = width,
                height = height,
                keyframe = keyframe,
                isHevc = isHevc,
                annexB = payload,
            )
            var requestFreshIdr = false
            synchronized(h264Lock) {
                if (keyframe) {
                    h264Queue.clear()
                    h264Queue.addLast(unit)
                } else {
                    val fmtMismatch = h264Queue.firstOrNull()?.let { first ->
                        first.width != width || first.height != height || first.isHevc != isHevc
                    } ?: false
                    if (fmtMismatch) {
                        h264Queue.clear()
                        requestFreshIdr = true
                    } else if (h264Queue.isEmpty()) {
                        requestFreshIdr = true
                    } else {
                        if (h264Queue.size == 54 || h264Queue.size >= 64) {
                            requestFreshIdr = true
                        }
                        if (h264Queue.size < 96) {
                            h264Queue.addLast(unit)
                        }
                    }
                }
                latestWidth = width
                latestHeight = height
            }
            if (requestFreshIdr) {
                requestSyncFrame()
            }
        }

        fun popNextH264Frame(sinceSeq: Long): EncodedAndroidH264Frame? {
            var shouldRequestIdr = false
            val selected = synchronized(h264Lock) {
                if (sinceSeq <= 0L) {
                    val anchor = h264Queue.lastOrNull { it.keyframe } ?: cachedLatestIdr
                    if (anchor == null || (h264Queue.isNotEmpty() && h264Queue.last().seq > anchor.seq)) {
                        shouldRequestIdr = true
                    }
                    anchor
                } else {
                    if (h264Queue.isEmpty()) {
                        null
                    } else {
                        // Instant catch-up: jump directly to newest IDR keyframe if a newer GOP arrived while congested
                        h264Queue.lastOrNull { it.seq > sinceSeq && it.keyframe }
                            ?: h264Queue.firstOrNull { it.seq > sinceSeq }
                    }
                }
            }
            if (shouldRequestIdr) {
                requestSyncFrame()
            }
            return selected
        }

        fun requestSyncFrame() {
            activeService?.requestSyncFrameInternal()
        }

        fun setBitrate(bitrateBps: Int) {
            activeService?.updateBitrateInternal(bitrateBps)
                ?: targetBitrateBps.set(bitrateBps.coerceIn(400_000, 28_000_000))
        }

        fun setStreamShape(maxShortEdge: Int?, fps: Int?, useHevc: Boolean?) {
            val svc = activeService
            if (svc != null) {
                svc.updateStreamShapeInternal(maxShortEdge, fps, useHevc)
            } else {
                if (maxShortEdge != null) {
                    targetMaxShortEdge.set(if (maxShortEdge <= 0) 1600 else maxShortEdge.coerceIn(540, 1600))
                }
                if (fps != null) {
                    targetFps.set(fps.coerceIn(15, 120))
                }
                if (useHevc != null) {
                    preferHevc.set(useHevc)
                }
            }
        }

        fun setCaptureMode(useH264: Boolean) {
            activeService?.setCaptureModeInternal(useH264) ?: preferH264.set(useH264)
        }

        fun updateLiveSessionNotice(activeCount: Int, peerLabel: String, activityLabel: String) {
            activeService?.updateNoticeInternal(activeCount, peerLabel, activityLabel)
        }

        fun snapshotLatestFrame(): Triple<ByteArray, Int, Int>? = synchronized(frameLock) {
            val bytes = latestRgbaFrame ?: return null
            Triple(bytes.copyOf(), latestWidth, latestHeight)
        }

        fun requestStop(context: Context) {
            context.startService(
                Intent(context, KukuMediaProjectionService::class.java).apply {
                    action = ACTION_STOP_CAPTURE
                },
            )
        }
    }
}
