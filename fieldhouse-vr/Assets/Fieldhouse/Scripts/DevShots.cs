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
    [DefaultExecutionOrder(10000)]
    public class DevShots : MonoBehaviour
    {
        string dir;
        int shot;
        bool tour;

        // -tour: fixed camera poses per venue (position, then yaw/pitch), one per shot, for checking the world
        static readonly Vector3[][] Tour =
        {
            new[] { new Vector3(0, 1.55f, 0.6f), new Vector3(0, 8, 0), new Vector3(0, 6, -6), new Vector3(0, 12, 0) },
            new[] { new Vector3(0, 2.2f, 17), new Vector3(180, 2, 0), new Vector3(0, 28, 70), new Vector3(180, 14, 0), new Vector3(-30, 6, 60), new Vector3(-140, 6, 0), new Vector3(20, 2, -12), new Vector3(20, 4, 0), new Vector3(0, 1.7f, 90), new Vector3(0, -2, 0) },
            new[] { new Vector3(-9, 5, -15), new Vector3(30, 12, 0), new Vector3(9, 2, 10), new Vector3(-90, 4, 0), new Vector3(0, 1.7f, 14), new Vector3(180, 5, 0), new Vector3(-6, 1.7f, 3), new Vector3(90, -4, 0) },
        };

        void LateUpdate()
        {
            if (!tour || Game.I == null || Camera.main == null) return;
            var poses = Tour[Mathf.Clamp(Game.I.VenueIndex, 0, Tour.Length - 1)];
            int i = (shot % (poses.Length / 2)) * 2;
            Camera.main.transform.SetPositionAndRotation(poses[i], Quaternion.Euler(poses[i + 1].y, poses[i + 1].x, 0));
        }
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
            tour = System.Array.IndexOf(System.Environment.GetCommandLineArgs(), "-tour") >= 0;
            bool devMenu = System.Array.IndexOf(System.Environment.GetCommandLineArgs(), "-menu") >= 0;
            bool devCalib = System.Array.IndexOf(System.Environment.GetCommandLineArgs(), "-calib") >= 0;
            for (int k = 0; k < count; k++)
            {
                while (Time.realtimeSinceStartup - t0 < 3.5f + k * every) yield return null;
                if (k == 0 && demoMatch && Game.I != null && Game.I.Venue != null) Game.I.Venue.DevDemo(1);
                if (devMenu && Game.I != null)
                {
                    // open the menu, switch batting side, close it, then switch back (so the saved setting is unchanged)
                    if (k == 0) Game.I.Menu.Show();
                    if (k == 1) Game.I.Menu.DevPress(0);
                    if (k == 2) Game.I.Menu.Close();
                    if (k == count - 2) { Game.I.Menu.Show(); Game.I.Menu.DevPress(0); Game.I.Menu.Close(); }
                }
                if (devCalib && Game.I != null)
                {
                    // floor, height, check, closed (desktop never saves a calibration)
                    if (k == 0) Game.I.Calib.Begin();
                    else if (k <= 3) Game.I.Calib.DevAdvance();
                }
                if (k == 0 && Game.I != null && Game.I.Hud != null && System.Array.IndexOf(System.Environment.GetCommandLineArgs(), "-netpanel") >= 0) Game.I.Hud.ToggleNet();
                shot = k;
                if (tour || devCalib) { yield return null; yield return null; }
                ScreenCapture.CaptureScreenshot(Path.Combine(dir, $"shot_{k:00}.png"));
                Debug.Log($"[Shots] shot_{k:00}");
            }
            yield return new WaitForSecondsRealtime(1f);
            Application.Quit();
        }
    }
}
