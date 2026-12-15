using System.Collections;
using System.Collections.Generic;
using UnityEngine;
using UnityEngine.InputSystem;

namespace Breakpoint
{
    /// <summary>Creates the game in whatever scene is loaded. The project has no hand-authored scene content.</summary>
    static class Bootstrap
    {
        [RuntimeInitializeOnLoadMethod(RuntimeInitializeLoadType.AfterSceneLoad)]
        static void Start()
        {
            if (Object.FindAnyObjectByType<Game>() != null) return;
            new GameObject("Breakpoint").AddComponent<Game>();
        }
    }

    /// <summary>Hub -> boss room -> victory or death -> hub. Owns transitions, the intro, hitstop and best times.</summary>
    public class Game : MonoBehaviour
    {
        public static Game I { get; private set; }
        public Player Player { get; private set; }
        public Hud Hud { get; private set; }
        public Boss Boss => boss;

        Area area;
        Boss boss;
        int arenaIndex = -1;
        float fightStart;
        bool busy;
        static float hitstopUntil;
        float fadeFloor = 1f; // first load starts fully black

        void Awake()
        {
            I = this;
            Time.timeScale = 1f;
        }

        void Start()
        {
            foreach (var c in FindObjectsByType<Camera>(FindObjectsSortMode.None)) Destroy(c.gameObject);
            foreach (var l in FindObjectsByType<Light>(FindObjectsSortMode.None)) Destroy(l.gameObject);

            Sfx.Init();
            Player = Player.Create();
            Hud = new GameObject("HUD").AddComponent<Hud>();
            Hud.Init(Player);
            Hud.AttachWrist();
            new GameObject("Menu").AddComponent<PauseMenu>().Init(Player);
            // One-time reset: times set before the armor rule (only diagonal cuts bite) aren't comparable, so start clean.
            const string TimesReset = "breakpoint.timesReset.v2";
            if (PlayerPrefs.GetInt(TimesReset, 0) == 0)
            {
                ClearBestTimes();
                PlayerPrefs.SetInt(TimesReset, 1);
                PlayerPrefs.Save();
            }
            Player.SetFade(1f);
            // dev: "-arena N" starts in guardian N's arena instead of the hall
            int start = -1;
            var args = System.Environment.GetCommandLineArgs();
            for (int i = 0; i < args.Length - 1; i++)
                if (args[i] == "-arena" && int.TryParse(args[i + 1], out var n)) start = Mathf.Clamp(n, 0, Bosses.Count - 1);
            StartCoroutine(Transition(() => { if (start >= 0) EnterArena(start); else LoadHub(-1); }));
        }

        /// <summary>The pause menu is open: time is frozen and nothing advances.</summary>
        public static bool Paused;
        /// <summary>The menu may open: not mid-transition, not dead, not in a won fight's closing moments.</summary>
        public bool CanPause => !busy && area != null && !Player.Dead && (boss == null || boss.Alive);
        public bool InArena => boss != null;

        public void LeaveFight()
        {
            if (boss != null && !busy) StartCoroutine(Transition(() => LoadHub(arenaIndex)));
        }

        /// <summary>Forgets every guardian's best time (and updates the gate signs if you're in the hall).</summary>
        public void ClearBestTimes()
        {
            for (int i = 0; i < Bosses.Count; i++) PlayerPrefs.DeleteKey(BestKey(i));
            PlayerPrefs.Save();
            if (area != null) foreach (var p in area.portals) p.best.text = "";
        }

        public static void Hitstop(float seconds)
        {
            if (Paused) return;
            hitstopUntil = Mathf.Max(hitstopUntil, Time.unscaledTime + seconds);
            Time.timeScale = 0.05f;
        }

        void Update()
        {
            if (Paused) return;
            if (Time.timeScale < 1f && Time.unscaledTime >= hitstopUntil) Time.timeScale = 1f;
            if (busy || area == null) return;

            // Hub: step into a gate to enter its arena.
            foreach (var p in area.portals)
            {
                p.swirl.localRotation = Quaternion.Euler(0, 180, Time.time * (p.boss % 2 == 0 ? 40f : -40f));
                p.mat.SetColor("_TintColor", p.color * (0.42f + Mathf.Sin(Time.time * 2.3f + p.boss) * 0.08f));
                if (Geo.Flat(Player.HeadPos - p.pos).magnitude < 1.1f)
                {
                    int idx = p.boss;
                    StartCoroutine(Transition(() => EnterArena(idx)));
                    return;
                }
            }

            // Arena: Backspace forfeits back to the hub (handy while demoing).
            if (boss != null && Keyboard.current != null && Keyboard.current.backspaceKey.wasPressedThisFrame)
                StartCoroutine(Transition(() => LoadHub(arenaIndex)));
        }

        IEnumerator Transition(System.Action build)
        {
            busy = true;
            Player.InputLocked = true;
            for (float t = 0; t < 1f; t += Time.unscaledDeltaTime / 0.4f)
            {
                Player.SetFade(Mathf.Max(t, fadeFloor));
                yield return null;
            }
            Player.SetFade(1f);
            fadeFloor = 0f;

            StopCoroutineSafe();
            if (area != null) Destroy(area.root.gameObject);
            area = null;
            boss = null;
            Player.Boss = null;
            Player.Puppet = null;
            Hud.SetBoss(null);
            Time.timeScale = 1f;
            Fx.Clear();
            build();
            yield return null;
            yield return null;

            for (float t = 1f; t > 0f; t -= Time.unscaledDeltaTime / 0.7f)
            {
                Player.SetFade(t);
                yield return null;
            }
            Player.SetFade(0f);
            Player.InputLocked = false;
            busy = false;
        }

        Coroutine intro;
        void StopCoroutineSafe()
        {
            if (intro != null) StopCoroutine(intro);
            intro = null;
        }

        void Setup(Area a)
        {
            area = a;
            Look.Apply(a.root, Player.Cam, a.mood, Player.Vr);
            Sfx.SetAmbience(a.room);
            Player.WoodFloor = a.wood;
            Player.ResetStats();
            Player.ClampArea = a.clamp;
        }

        void LoadHub(int fromBoss)
        {
            Setup(World.Hub());
            arenaIndex = -1;
            Player.Puppet = Puppet.Create(area.dyn, World.PuppetSpot, World.PuppetYaw, Player);
            if (fromBoss < 0 && PlayerPrefs.GetInt(Puppet.DoneKey, 0) == 0)
                StartCoroutine(After(2f, () => Hud.Hint("First time? Try the practice dummy on your left.", 5f)));
            Sfx.SetMusic(Sfx.Music.Calm);

            foreach (var p in area.portals)
            {
                float best = PlayerPrefs.GetFloat(BestKey(p.boss), 0f);
                p.best.text = best > 0f ? "Best  " + FormatTime(best) : "";
            }

            if (fromBoss >= 0)
            {
                // back in front of the gate you left by, facing into the hall
                var gate = area.portals[fromBoss];
                Player.Teleport(gate.pos + gate.inward * 2.8f, Mathf.Atan2(gate.inward.x, gate.inward.z) * Mathf.Rad2Deg);
            }
            else Player.Teleport(area.spawn, 0f);
        }

        void EnterArena(int index)
        {
            arenaIndex = index;
            Setup(World.Arena(index));
            Sfx.SetMusic(Sfx.Music.None);

            boss = Bosses.Create(index, area.root);
            boss.transform.SetPositionAndRotation(area.bossSpawn, Quaternion.Euler(0, 180, 0));
            boss.body.ResetFeet();
            boss.ClampArea = area.clamp;
            boss.OnDefeated = OnBossDefeated;
            boss.Bind(Player);

            Player.Teleport(area.spawn, 0f);
            Player.Boss = boss;
            Hud.SetBoss(boss);
            intro = StartCoroutine(Intro(boss, area));
        }

        IEnumerator Intro(Boss b, Area a)
        {
            yield return new WaitForSeconds(0.5f);
            if (b != boss) yield break;

            // The way back seals behind you.
            Sfx.Slam(a.barrier.position);
            Fx.Dust(a.barrier.position, 1.2f, new Color(0.5f, 0.45f, 0.4f, 0.4f));
            for (float t = 0; t < 1f; t += Time.deltaTime / 0.7f)
            {
                if (a.barrier == null) yield break;
                float h = Mathf.Lerp(0.01f, 3.6f, Geo.EaseOutCubic(t));
                a.barrier.localScale = new Vector3(3.3f, h, 1f);
                a.barrier.position = new Vector3(a.barrier.position.x, h / 2f, a.barrier.position.z);
                yield return null;
            }
            yield return new WaitForSeconds(0.6f);
            if (b != boss || Player.Dead) yield break;

            // The guardian rises; its name card lands on the roar.
            b.Awaken();
            yield return new WaitForSeconds(1.2f);
            if (b != boss) yield break;
            Sfx.Gong();
            Sfx.SetMusic(Sfx.Music.Fight);
            Hud.Big(b.title, b.subtitle, 3.2f, new Color(1f, 0.86f, 0.6f));
            Hud.RevealBoss();
            fightStart = Time.time;
        }

        /// <summary>The defeated guardian's armor collapses, then sinks away in embers.</summary>
        public void Dissolve(List<Rigidbody> pieces, Color ember)
        {
            StartCoroutine(DissolveRoutine(pieces, ember));
        }

        IEnumerator DissolveRoutine(List<Rigidbody> pieces, Color ember)
        {
            var floor = new GameObject("DeathFloor").AddComponent<BoxCollider>();
            floor.transform.SetParent(area != null ? area.root : null, false);
            floor.size = new Vector3(60f, 1f, 60f);
            floor.center = new Vector3(0, -0.5f, 0);
            var current = area;
            var fallen = boss;
            Look.Shock(0.6f);
            yield return new WaitForSeconds(2.2f);
            if (area != current) yield break;
            foreach (var rb in pieces)
                if (rb != null && Random.value < 0.5f)
                    Fx.Embers(rb.position, 6, ember, 0.1f, 1.2f);
            foreach (var rb in pieces) if (rb != null) { rb.isKinematic = true; rb.GetComponent<Collider>().enabled = false; }
            for (float t = 0; t < 1f; t += Time.deltaTime / 1.6f)
            {
                if (area != current) yield break;
                foreach (var rb in pieces)
                    if (rb != null)
                    {
                        rb.transform.position += Vector3.down * Time.deltaTime * 0.5f;
                        rb.transform.localScale *= 1f - Time.deltaTime * 0.6f;
                    }
                yield return null;
            }
            foreach (var rb in pieces) if (rb != null) Destroy(rb.gameObject);
            if (fallen != null) Destroy(fallen.gameObject); // takes its cloth ribbons with it
        }

        void OnBossDefeated()
        {
            if (busy) return;
            int idx = arenaIndex;
            float t = Time.time - fightStart;
            float best = PlayerPrefs.GetFloat(BestKey(idx), 0f);
            bool record = best <= 0f || t < best;
            if (record)
            {
                PlayerPrefs.SetFloat(BestKey(idx), t);
                PlayerPrefs.Save();
            }
            Sfx.SetMusic(Sfx.Music.None);
            Sfx.Sting();
            if (area != null && area.bell != null) Sfx.Bell(area.bell.position);
            Hud.Big("YOU WIN", FormatTime(t) + (record ? "    your best yet" : ""), 4.5f, new Color(1f, 0.85f, 0.45f));
            StartCoroutine(After(5f, () => StartCoroutine(Transition(() => LoadHub(idx)))));
        }

        public void OnPlayerDied()
        {
            int idx = arenaIndex;
            Sfx.SetMusic(Sfx.Music.None);
            Sfx.DeathRumble(Player.HeadPos);
            Look.Drain(1f);
            Hud.Big("YOU FELL", "Back to the hall. Have another go.", 3.4f, new Color(0.75f, 0.1f, 0.08f));
            StartCoroutine(After(3.6f, () => StartCoroutine(Transition(() => LoadHub(idx)))));
        }

        IEnumerator After(float seconds, System.Action action)
        {
            yield return new WaitForSecondsRealtime(seconds);
            while (Paused) yield return null;
            if (!busy) action();
        }

        static string BestKey(int i) => "breakpoint.best." + i;

        static string FormatTime(float s) => $"{(int)(s / 60)}:{(int)(s % 60):00}.{(int)(s * 10 % 10)}";
    }
}
