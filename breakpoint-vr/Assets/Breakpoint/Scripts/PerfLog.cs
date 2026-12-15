using System.Collections.Generic;
using UnityEngine;
using UnityEngine.XR;

namespace Breakpoint
{
    /// <summary>
    /// Diagnostic: in VR, writes a frame-timing summary to the player log every few seconds so a headset
    /// test can be judged from Player.log. Does nothing in desktop mode. Lines start with "[Perf]".
    /// </summary>
    public class PerfLog : MonoBehaviour
    {
        const float Interval = 5f;

        readonly List<float> frames = new List<float>(1024);
        XRDisplaySubsystem display;
        float windowStart;
        int droppedAtStart, presentedAtStart;
        float gpuSum; int gpuSamples;

        [RuntimeInitializeOnLoadMethod(RuntimeInitializeLoadType.AfterSceneLoad)]
        static void Init()
        {
            var go = new GameObject("PerfLog");
            DontDestroyOnLoad(go);
            var log = go.AddComponent<PerfLog>();
            // dev: "-fps N" caps the desktop frame rate (e.g. 72, like the headset) so GPU power readings compare fairly
            var args = System.Environment.GetCommandLineArgs();
            for (int i = 0; i < args.Length - 1; i++)
                if (args[i] == "-fps" && int.TryParse(args[i + 1], out var fps))
                {
                    QualitySettings.vSyncCount = 0;
                    Application.targetFrameRate = fps;
                    log.desktop = true;
                }
        }

        bool desktop;

        void Update()
        {
            if (desktop && !XRSettings.isDeviceActive)
            {
                // desktop timing (only with -fps): frame times, same summary line without the headset fields
                frames.Add(Time.unscaledDeltaTime * 1000f);
                if (Time.unscaledTime - windowStart >= Interval)
                {
                    frames.Sort();
                    float sum = 0f; foreach (var f in frames) sum += f;
                    Debug.Log($"[Perf] desktop frames={frames.Count} avg={sum / Mathf.Max(1, frames.Count):0.0}ms " +
                              $"p95={frames[Mathf.Min(frames.Count - 1, (int)(frames.Count * 0.95f))]:0.0}ms worst={frames[frames.Count - 1]:0.0}ms");
                    frames.Clear();
                    windowStart = Time.unscaledTime;
                }
                return;
            }
            if (!XRSettings.isDeviceActive) { display = null; return; }
            if (display == null || !display.running)
            {
                display = FindDisplay();
                if (display == null) return;
                StartWindow();
                return;
            }

            frames.Add(Time.unscaledDeltaTime * 1000f);
            if (display.TryGetAppGPUTimeLastFrame(out float gpu) && gpu > 0f) { gpuSum += gpu; gpuSamples++; }

            if (Time.unscaledTime - windowStart >= Interval) Report();
        }

        void Report()
        {
            float hz = display.TryGetDisplayRefreshRate(out float r) && r > 0f ? r : 0f;
            float budget = hz > 0f ? 1000f / hz : 0f;

            frames.Sort();
            float sum = 0f; foreach (var f in frames) sum += f;
            float avg = frames.Count > 0 ? sum / frames.Count : 0f;
            float p95 = frames.Count > 0 ? frames[Mathf.Min(frames.Count - 1, (int)(frames.Count * 0.95f))] : 0f;
            float worst = frames.Count > 0 ? frames[frames.Count - 1] : 0f;
            int over = 0; if (budget > 0f) foreach (var f in frames) if (f > budget * 1.5f) over++;

            string dropped = display.TryGetDroppedFrameCount(out int d) ? (d - droppedAtStart).ToString() : "n/a";
            string presented = display.TryGetFramePresentCount(out int p) ? (p - presentedAtStart).ToString() : "n/a";
            string gpu = gpuSamples > 0 ? (gpuSum / gpuSamples).ToString("0.0") : "n/a";

            Debug.Log($"[Perf] hz={hz:0} budget={budget:0.0}ms frames={frames.Count} avg={avg:0.0}ms p95={p95:0.0}ms worst={worst:0.0}ms " +
                      $"late(>1.5x)={over} appGpu={gpu}ms dropped={dropped} presented={presented}");
            StartWindow();
        }

        void StartWindow()
        {
            frames.Clear();
            gpuSum = 0f; gpuSamples = 0;
            windowStart = Time.unscaledTime;
            droppedAtStart = display != null && display.TryGetDroppedFrameCount(out int d) ? d : 0;
            presentedAtStart = display != null && display.TryGetFramePresentCount(out int p) ? p : 0;
        }

        static XRDisplaySubsystem FindDisplay()
        {
            var list = new List<XRDisplaySubsystem>();
            SubsystemManager.GetSubsystems(list);
            foreach (var s in list) if (s.running) return s;
            return null;
        }
    }
}
