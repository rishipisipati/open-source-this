using System;
using System.IO;
using UnityEngine;

namespace Breakpoint
{
    /// <summary>
    /// Dev tool for recording gameplay videos: started with <c>-captureAudio &lt;file.wav&gt;</c>, the game writes its
    /// own mixed audio output to a 16-bit WAV file, and the UTC time of the first captured sample to
    /// <c>&lt;file.wav&gt;.start.txt</c> so a screen recording can be lined up with it. Without the flag it does nothing.
    /// The WAV header is rewritten about once a second, so the file stays playable if the game is killed or crashes.
    /// </summary>
    public class AudioCapture : MonoBehaviour
    {
        string path;
        FileStream file;
        int sampleRate, channels;
        long dataBytes;
        float nextHeader;
        bool startWritten;
        AudioTap tap;

        // Filled on the audio thread, drained on the main thread.
        static readonly object gate = new object();
        static byte[] pending = new byte[1 << 20];
        static int pendingLen;
        static int tapChannels;
        static long firstSampleUtcTicks;

        [RuntimeInitializeOnLoadMethod(RuntimeInitializeLoadType.AfterSceneLoad)]
        static void Init()
        {
            string p = Arg("-captureAudio");
            if (string.IsNullOrEmpty(p)) return;
            var go = new GameObject("AudioCapture");
            DontDestroyOnLoad(go);
            go.AddComponent<AudioCapture>().path = p;
        }

        static string Arg(string name)
        {
            var args = Environment.GetCommandLineArgs();
            for (int i = 0; i < args.Length - 1; i++)
                if (string.Equals(args[i], name, StringComparison.OrdinalIgnoreCase)) return args[i + 1];
            return null;
        }

        void Start()
        {
            sampleRate = AudioSettings.outputSampleRate;
            Directory.CreateDirectory(Path.GetDirectoryName(Path.GetFullPath(path)));
            file = new FileStream(path, FileMode.Create, FileAccess.ReadWrite, FileShare.Read);
            file.Write(new byte[44], 0, 44); // header placeholder
            Debug.Log($"[AudioCapture] writing {sampleRate} Hz audio to {path}");
        }

        void Update()
        {
            // The listener lives on the player's head camera, which is created after the scene loads.
            if (tap == null)
            {
                var listener = FindAnyObjectByType<AudioListener>();
                if (listener != null)
                {
                    tap = listener.GetComponent<AudioTap>();
                    if (tap == null) tap = listener.gameObject.AddComponent<AudioTap>();
                }
            }
            Flush();
        }

        void Flush()
        {
            if (file == null) return;
            byte[] chunk = null; int len = 0;
            lock (gate)
            {
                if (pendingLen > 0)
                {
                    chunk = new byte[pendingLen];
                    Buffer.BlockCopy(pending, 0, chunk, 0, pendingLen);
                    len = pendingLen;
                    pendingLen = 0;
                    channels = tapChannels;
                }
            }
            if (len > 0) { file.Write(chunk, 0, len); dataBytes += len; }

            if (!startWritten && firstSampleUtcTicks != 0)
            {
                File.WriteAllText(path + ".start.txt", new DateTime(firstSampleUtcTicks, DateTimeKind.Utc).ToString("o"));
                startWritten = true;
            }
            if (channels > 0 && Time.unscaledTime >= nextHeader)
            {
                WriteHeader();
                nextHeader = Time.unscaledTime + 1f;
            }
        }

        void WriteHeader()
        {
            long pos = file.Position;
            file.Position = 0;
            var w = new BinaryWriter(file);
            int blockAlign = channels * 2;
            w.Write(new[] { (byte)'R', (byte)'I', (byte)'F', (byte)'F' });
            w.Write((int)Math.Min(int.MaxValue, 36 + dataBytes));
            w.Write(new[] { (byte)'W', (byte)'A', (byte)'V', (byte)'E', (byte)'f', (byte)'m', (byte)'t', (byte)' ' });
            w.Write(16); w.Write((short)1); w.Write((short)channels); w.Write(sampleRate);
            w.Write(sampleRate * blockAlign); w.Write((short)blockAlign); w.Write((short)16);
            w.Write(new[] { (byte)'d', (byte)'a', (byte)'t', (byte)'a' });
            w.Write((int)Math.Min(int.MaxValue, dataBytes));
            w.Flush();
            file.Position = pos;
            file.Flush();
        }

        void OnApplicationQuit() => Close();
        void OnDestroy() => Close();

        void Close()
        {
            if (file == null) return;
            Flush();
            if (channels > 0) WriteHeader();
            file.Dispose();
            file = null;
            Debug.Log($"[AudioCapture] closed {path} ({dataBytes / 1024} KB)");
        }

        /// <summary>Sits next to the AudioListener and copies the final mix out of the audio thread.</summary>
        class AudioTap : MonoBehaviour
        {
            void OnAudioFilterRead(float[] data, int ch)
            {
                lock (gate)
                {
                    if (firstSampleUtcTicks == 0) firstSampleUtcTicks = DateTime.UtcNow.Ticks;
                    tapChannels = ch;
                    int need = pendingLen + data.Length * 2;
                    if (need > pending.Length) Array.Resize(ref pending, Math.Max(need, pending.Length * 2));
                    for (int i = 0; i < data.Length; i++)
                    {
                        int s = (int)(Mathf.Clamp(data[i], -1f, 1f) * 32767f);
                        pending[pendingLen++] = (byte)s;
                        pending[pendingLen++] = (byte)(s >> 8);
                    }
                }
            }
        }
    }
}
