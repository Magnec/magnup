package com.magnup.app

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioPlaybackCaptureConfiguration
import android.media.AudioRecord
import android.media.projection.MediaProjection
import android.os.Build
import android.os.Process
import android.util.Log
import androidx.annotation.RequiresApi
import com.cloudwebrtc.webrtc.FlutterWebRTCPlugin
import com.cloudwebrtc.webrtc.audio.AudioProcessingAdapter
import java.nio.ByteBuffer
import java.nio.ByteOrder

/**
 * The phone's sound while sharing the screen (karar 0050 §H, docs/TOPLULUK.md §2).
 *
 * Android 10+ lets an app record what other apps play (AudioPlaybackCapture) with the
 * MediaProjection the user allowed for the screen share. Only sound that its app allows
 * to be captured comes through (most music, video and game apps; not e.g. Netflix, and
 * never calls or notifications).
 *
 * flutter_webrtc builds every local audio track from one microphone recording, so a second,
 * separate audio track cannot be fed from here. Instead the phone's sound is mixed into
 * the microphone's audio after WebRTC's own processing (echo cancellation and noise
 * suppression would otherwise eat the music), through flutter_webrtc's capture
 * post-processing hook. It goes on the microphone line ("audio"), not on "screenaudio".
 *
 * While this runs the microphone track stays enabled and "muted" means the microphone's
 * part of the mix is silenced here ([micOpen]), so the phone's sound keeps going.
 *
 * The MediaProjection is the one flutter_webrtc made for the screen share (Android allows
 * one per consent); it is not public there, so it is found by reflection.
 */
@RequiresApi(Build.VERSION_CODES.Q)
object ScreenAudio : AudioProcessingAdapter.ExternalAudioFrameProcessing {
    private const val TAG = "MagnupScreenAudio"

    /** Whether the microphone's own sound goes into the mix (false = muted). */
    @Volatile
    var micOpen = true

    @Volatile
    private var record: AudioRecord? = null
    private var thread: Thread? = null
    /** The recording's rate; WebRTC's (10 ms = `numFrames`) may differ and is matched. */
    private const val RATE = 48000
    private var acc = 0
    private var last = 0f

    // A ring of 16-bit mono samples, about a second long; the recording thread writes,
    // WebRTC's audio thread reads 10 ms at a time.
    private val ring = ShortArray(48000)
    private var readPos = 0
    private var writePos = 0
    private var filled = 0
    private val lock = Any()

    val running: Boolean get() = record != null

    /** Starts recording the phone's sound; returns null or an error code for Dart. */
    fun start(context: Context): String? {
        if (record != null) return null
        if (context.checkSelfPermission(Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) return "permission"
        val projection = findProjection() ?: return "projection"
        val plugin = FlutterWebRTCPlugin.sharedSingleton ?: return "webrtc"
        // Muting relies on process() below (the microphone track stays enabled), so without
        // the processing hook nothing may start: a muted microphone would go out.
        val post = try {
            plugin.audioProcessingController?.capturePostProcessing
        } catch (e: Exception) {
            null
        } ?: return "webrtc"
        val config = AudioPlaybackCaptureConfiguration.Builder(projection)
            .addMatchingUsage(AudioAttributes.USAGE_MEDIA)
            .addMatchingUsage(AudioAttributes.USAGE_GAME)
            .addMatchingUsage(AudioAttributes.USAGE_UNKNOWN)
            .build()
        val sr = RATE
        val min = AudioRecord.getMinBufferSize(sr, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT)
        val rec = try {
            AudioRecord.Builder()
                .setAudioFormat(
                    AudioFormat.Builder()
                        .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                        .setSampleRate(sr)
                        .setChannelMask(AudioFormat.CHANNEL_IN_MONO)
                        .build()
                )
                .setBufferSizeInBytes(maxOf(min, sr / 10 * 2) * 2)
                .setAudioPlaybackCaptureConfig(config)
                .build()
        } catch (e: Exception) {
            Log.w(TAG, "AudioRecord: $e")
            return "record"
        }
        if (rec.state != AudioRecord.STATE_INITIALIZED) {
            rec.release()
            return "record"
        }
        try {
            rec.startRecording()
        } catch (e: Exception) {
            rec.release()
            return "record"
        }
        synchronized(lock) {
            readPos = 0; writePos = 0; filled = 0
        }
        record = rec
        val t = Thread({ pump(rec) }, "magnup-screen-audio")
        t.start()
        thread = t
        post.addProcessor(this)
        return null
    }

    fun stop() {
        FlutterWebRTCPlugin.sharedSingleton?.audioProcessingController?.capturePostProcessing?.removeProcessor(this)
        val rec = record ?: return
        record = null
        try { rec.stop() } catch (_: Exception) {}
        thread?.join(500)
        thread = null
        rec.release()
        micOpen = true
        synchronized(lock) { filled = 0 }
    }

    private fun pump(rec: AudioRecord) {
        Process.setThreadPriority(Process.THREAD_PRIORITY_URGENT_AUDIO)
        val buf = ShortArray(RATE / 100)
        while (record === rec) {
            val n = rec.read(buf, 0, buf.size)
            if (n <= 0) {
                if (n < 0) break
                continue
            }
            synchronized(lock) {
                for (i in 0 until n) {
                    if (filled == ring.size) {
                        // WebRTC fell behind: drop the oldest rather than add delay.
                        readPos = (readPos + 1) % ring.size
                        filled--
                    }
                    ring[writePos] = buf[i]
                    writePos = (writePos + 1) % ring.size
                    filled++
                }
                // Keep the delay under ~100 ms (the two clocks drift apart slowly).
                val most = RATE / 10
                while (filled > most) {
                    readPos = (readPos + 1) % ring.size
                    filled--
                }
            }
        }
    }

    // ---- flutter_webrtc's capture post-processing (WebRTC's audio thread)

    override fun initialize(sampleRateHz: Int, numChannels: Int) {}

    override fun reset(newRate: Int) {}

    /**
     * `buffer` holds `numFrames` float samples per channel, channel after channel, in
     * WebRTC's 16-bit range. The phone's sound is added to every channel.
     */
    override fun process(numBands: Int, numFrames: Int, buffer: ByteBuffer) {
        if (record == null || numFrames <= 0) return
        val f = buffer.order(ByteOrder.nativeOrder()).asFloatBuffer()
        val channels = maxOf(1, f.capacity() / numFrames)
        val mic = micOpen
        val out = numFrames * 100
        synchronized(lock) {
            for (i in 0 until numFrames) {
                // Same rate: one sample in, one out. Otherwise the nearest sample.
                acc += RATE
                while (acc >= out) {
                    acc -= out
                    last = if (filled > 0) {
                        val v = ring[readPos]
                        readPos = (readPos + 1) % ring.size
                        filled--
                        v.toFloat()
                    } else 0f
                }
                val s = last
                for (c in 0 until channels) {
                    val at = c * numFrames + i
                    if (at >= f.capacity()) break
                    val base = if (mic) f.get(at) else 0f
                    f.put(at, (base + s).coerceIn(-32768f, 32767f))
                }
            }
        }
    }

    /** The MediaProjection of flutter_webrtc's running screen capture, if any. */
    private fun findProjection(): MediaProjection? {
        return try {
            val plugin = FlutterWebRTCPlugin.sharedSingleton ?: return null
            val handler = field(plugin, "methodCallHandler") ?: return null
            val gum = field(handler, "getUserMediaImpl") ?: return null
            val capturers = field(gum, "mVideoCapturers") as? Map<*, *> ?: return null
            for (info in capturers.values) {
                val capturer = info?.let { field(it, "capturer") } ?: continue
                val mp = field(capturer, "mediaProjection") as? MediaProjection
                if (mp != null) return mp
            }
            null
        } catch (e: Exception) {
            Log.w(TAG, "MediaProjection not found: $e")
            null
        }
    }

    private fun field(o: Any, name: String): Any? {
        var c: Class<*>? = o.javaClass
        while (c != null) {
            try {
                val f = c.getDeclaredField(name)
                f.isAccessible = true
                return f.get(o)
            } catch (_: NoSuchFieldException) {
                c = c.superclass
            }
        }
        return null
    }
}
