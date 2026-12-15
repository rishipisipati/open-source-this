using System.Collections;
using System.IO;
using UnityEngine;

namespace Fieldhouse
{
    /// <summary>
    /// Dev tool: started with <c>-shots &lt;folder&gt;</c>, the game saves screenshots on a schedule and then quits.
    /// Combine with <c>-venue N</c> (0 lobby, 1 batting, 2 shooting) and <c>-auto</c> (the computer takes your swings
    /// and shots) to check a drill without a headset or a person. Does nothing without the flag.
    /// </summary>
    public class DevShots : MonoBehaviour
    {
        string dir;
        int count = 10;
        float every = 2.2f;

        [RuntimeInitializeOnLoadMethod(RuntimeInitializeLoadType.AfterSceneLoad)]
        static void Init()
        {
            var args = System.Environment.GetCommandLineArgs();
            for (int i = 0; i < args.Length - 1; i++)
                if (args[i] == "-shots")
                {
                    var go = new GameObject("DevShots");
                    DontDestroyOnLoad(go);
                    var d = go.AddComponent<DevShots>();
                    d.dir = args[i + 1];
                    Directory.CreateDirectory(args[i + 1]);
                    for (int k = 0; k < args.Length - 1; k++)
                    {
                        if (args[k] == "-count" && int.TryParse(args[k + 1], out var c)) d.count = c;
                        if (args[k] == "-every" && float.TryParse(args[k + 1], System.Globalization.NumberStyles.Float, System.Globalization.CultureInfo.InvariantCulture, out var e)) d.every = e;
                    }
                }
        }

        IEnumerator Start()
        {
            float t0 = Time.realtimeSinceStartup;
            bool demoMatch = System.Array.IndexOf(System.Environment.GetCommandLineArgs(), "-match") >= 0;
            for (int k = 0; k < count; k++)
            {
                while (Time.realtimeSinceStartup - t0 < 3.5f + k * every) yield return null;
                if (k == 0 && demoMatch && Game.I != null && Game.I.Venue != null) Game.I.Venue.DevDemo(1);
                if (k == 0 && Game.I != null && Game.I.Hud != null && System.Array.IndexOf(System.Environment.GetCommandLineArgs(), "-netpanel") >= 0) Game.I.Hud.ToggleNet();
                ScreenCapture.CaptureScreenshot(Path.Combine(dir, $"shot_{k:00}.png"));
                Debug.Log($"[Shots] shot_{k:00}");
            }
            yield return new WaitForSecondsRealtime(1f);
            Application.Quit();
        }
    }
}
