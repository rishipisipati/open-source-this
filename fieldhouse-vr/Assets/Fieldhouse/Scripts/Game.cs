using System.Collections;
using UnityEngine;

namespace Fieldhouse
{
    /// <summary>Creates the game in whatever scene is loaded. The project has no hand-authored scene content.</summary>
    static class Bootstrap
    {
        [RuntimeInitializeOnLoadMethod(RuntimeInitializeLoadType.AfterSceneLoad)]
        static void Start()
        {
            if (Object.FindAnyObjectByType<Game>() != null) return;
            new GameObject("Fieldhouse").AddComponent<Game>();
        }
    }

    /// <summary>A room with its own activity: the lobby, the batting drill, the shooting drill.</summary>
    public abstract class Venue
    {
        protected Game game;
        protected Player player;
        protected Hud hud;
        protected Session net;
        public Area area;
        /// <summary>False: solo practice with coaching. True: a match against the other players in the session.</summary>
        public bool match;

        public virtual void Begin(Game g, Area a)
        {
            game = g;
            player = g.Player;
            hud = g.Hud;
            net = g.Net;
            area = a;
            net.OnHost = OnHost;
            net.OnClient = OnClient;
        }
        public abstract void Tick(float dt);
        public virtual void End()
        {
            net.OnHost = null;
            net.OnClient = null;
            player.FlatPose = null;
            player.FlatCursorMode = false;
            player.MoveLocked = false;
            player.ShowGloves(true);
            hud.Reticle(false);
            hud.Meter(false);
        }
        protected virtual void OnHost(Msg m) { }
        protected virtual void OnClient(Bot b, Msg m) { }
        /// <summary>Called from the dev screenshot tool: show something representative.</summary>
        public virtual void DevDemo(int step) { }
    }

    /// <summary>Lobby -> drill -> lobby. Owns the player, the session, transitions and the global controls.</summary>
    public class Game : MonoBehaviour
    {
        public static Game I { get; private set; }
        public Player Player { get; private set; }
        public Hud Hud { get; private set; }
        public Session Net { get; private set; }
        public Venue Venue => venue;
        /// <summary>Dev: "-auto" lets a bot drive the local player's drill input (for screenshots without a person).</summary>
        public static bool Auto;

        Venue venue;
        Area area;
        bool busy;
        float fadeFloor = 1f;
        public int VenueIndex { get; private set; } = -1;

        void Awake()
        {
            I = this;
            Time.timeScale = 1f;
            Application.targetFrameRate = -1;
        }

        void Start()
        {
            foreach (var c in FindObjectsByType<Camera>(FindObjectsSortMode.None)) Destroy(c.gameObject);
            foreach (var l in FindObjectsByType<Light>(FindObjectsSortMode.None)) Destroy(l.gameObject);

            Sfx.Init();
            Player = Player.Create();
            Haptics.Swap = Player.LeftHanded;
            Hud = new GameObject("HUD").AddComponent<Hud>();
            Hud.Init(Player);
            Net = new Session(Player);
            Player.SetFade(1f);

            int start = 0;
            var args = System.Environment.GetCommandLineArgs();
            for (int i = 0; i < args.Length; i++)
            {
                if (args[i] == "-venue" && i + 1 < args.Length && int.TryParse(args[i + 1], out var n)) start = Mathf.Clamp(n, 0, 2);
                if (args[i] == "-auto") Auto = true;
                if (args[i] == "-net" && i + 1 < args.Length && int.TryParse(args[i + 1], out var c)) Net.SetCondition((NetCondition)Mathf.Clamp(c, 0, 2));
            }
            StartCoroutine(Transition(() => Load(start)));
        }

        public void Go(int index)
        {
            if (busy) return;
            StartCoroutine(Transition(() => Load(index)));
        }

        void Load(int index)
        {
            VenueIndex = index;
            area = index == 1 ? World.Diamond() : index == 2 ? World.Gym() : World.Lobby();
            Look.Apply(area.root, Player.Cam, area.mood, Player.Vr);
            Sfx.SetAmbience(area.room);
            Player.ClampArea = area.clamp;
            Player.Teleport(area.spawn, area.spawnYaw);
            venue = index == 1 ? new Batting() : index == 2 ? new Shooting() : (Venue)new Lobby();
            venue.Begin(this, area);
            Net.Broadcast(new VenueMsg { venue = index });
        }

        IEnumerator Transition(System.Action build)
        {
            busy = true;
            Player.InputLocked = true;
            for (float t = 0; t < 1f; t += Time.unscaledDeltaTime / 0.35f)
            {
                Player.SetFade(Mathf.Max(t, fadeFloor));
                yield return null;
            }
            Player.SetFade(1f);
            fadeFloor = 0f;
            venue?.End();
            venue = null;
            if (area != null) Destroy(area.root.gameObject);
            area = null;
            Fx.Clear();
            build();
            yield return null;
            yield return null;
            for (float t = 1f; t > 0f; t -= Time.unscaledDeltaTime / 0.6f)
            {
                Player.SetFade(t);
                yield return null;
            }
            Player.SetFade(0f);
            Player.InputLocked = false;
            busy = false;
        }

        /// <summary>A quick fade around a teleport (turn changes in a match), so VR players aren't moved in plain view.</summary>
        public void Blink(System.Action during) => StartCoroutine(BlinkRoutine(during));

        IEnumerator BlinkRoutine(System.Action during)
        {
            for (float t = 0; t < 1f; t += Time.unscaledDeltaTime / 0.2f) { Player.SetFade(t); yield return null; }
            Player.SetFade(1f);
            during();
            yield return null;
            for (float t = 1f; t > 0f; t -= Time.unscaledDeltaTime / 0.3f) { Player.SetFade(t); yield return null; }
            Player.SetFade(0f);
        }

        void Update()
        {
            if (busy || venue == null) return;
            float dt = Time.deltaTime;
            Net.Tick(dt);
            venue.Tick(dt);

            if (Player.NetPanelPressed) Hud.ToggleNet();
            if (Player.NetProfilePressed)
            {
                Net.CycleCondition();
                Hud.Hint($"Network: {Net.condition}" + (Net.condition == NetCondition.Normal ? "" : "  (watch the avatars and the buffer)"), 2.5f);
                if (!Hud.NetShown) Hud.ToggleNet();
            }
            if (Hud.NetShown) Hud.net.Set("SESSION   room FH-4821", Net.PanelLines());
            if (Player.HandPressed)
            {
                Player.SetLeftHanded(!Player.LeftHanded);
                Hud.Hint(Player.LeftHanded ? "Left-handed: bats left, shoots left" : "Right-handed: bats right, shoots right", 2f);
            }
            if (Player.BackPressed && VenueIndex != 0) Go(0);
        }
    }
}
