using System.Collections;
using System.IO;
using UnityEngine;

namespace Breakpoint
{
    /// <summary>
    /// Dev tool: started with <c>-shots &lt;folder&gt;</c>, the game saves a screenshot every couple of seconds and then quits.
    /// Combine with <c>-arena N</c> to look at a guardian and its arena without a headset. Does nothing without the flag.
    /// </summary>
    public class DevShots : MonoBehaviour
    {
        string dir;

        [RuntimeInitializeOnLoadMethod(RuntimeInitializeLoadType.AfterSceneLoad)]
        static void Init()
        {
            var args = System.Environment.GetCommandLineArgs();
            for (int i = 0; i < args.Length - 1; i++)
                if (args[i] == "-shots")
                {
                    var go = new GameObject("DevShots");
                    DontDestroyOnLoad(go);
                    go.AddComponent<DevShots>().dir = args[i + 1];
                    Directory.CreateDirectory(args[i + 1]);
                }
        }

        IEnumerator Start()
        {
            float[] at = { 3f, 5.5f, 7.5f, 9.5f, 11.5f, 13.5f, 15.5f, 17.5f };
            bool hub = System.Array.IndexOf(System.Environment.GetCommandLineArgs(), "-arena") < 0;
            float t0 = Time.realtimeSinceStartup;
            for (int k = 0; k < at.Length; k++)
            {
                while (Time.realtimeSinceStartup - t0 < at[k]) yield return null;
                // last shot in the hall: the pause menu
                if (hub && k == at.Length - 1)
                {
                    var menu = FindAnyObjectByType<PauseMenu>();
                    if (menu != null) { menu.Show(); yield return null; yield return null; }
                }
                // in the hall, look around it: from the spawn in four directions, then from the middle and the far side
                if (hub && k > 0 && Game.I != null && Game.I.Player != null)
                {
                    var pos = k <= 4 ? new Vector3(0, 0, -4.2f) : k == 5 ? new Vector3(0, 0, 2.5f) : k == 6 ? new Vector3(-5f, 0, 3f) : new Vector3(4f, 0, -3f);
                    float yaw = k <= 4 ? (k - 1) * 90f : k == 5 ? 0f : k == 6 ? 130f : -120f;
                    var dummy = Game.I.Player.Puppet;
                    if ((k == 5 || k == 6) && dummy != null)
                    {
                        // in front of the practice dummy: one hit of each kind, then a broken posture
                        float face = World.PuppetYaw * Mathf.Deg2Rad;
                        pos = World.PuppetSpot + new Vector3(Mathf.Sin(face), 0, Mathf.Cos(face)) * 2.3f;
                        yaw = World.PuppetYaw + 180f;
                    }
                    Game.I.Player.Teleport(pos, yaw);
                    yield return new WaitForSecondsRealtime(0.4f);
                    if ((k == 5 || k == 6) && dummy != null)
                    {
                        dummy.DevDemo(k == 6);
                        yield return new WaitForSecondsRealtime(k == 6 ? 1.2f : 0.35f);
                    }
                }
                ScreenCapture.CaptureScreenshot(Path.Combine(dir, $"shot_{k}.png"));
            }
            yield return new WaitForSecondsRealtime(1f);
            Application.Quit();
        }
    }
}
