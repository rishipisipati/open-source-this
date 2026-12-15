using System.Collections.Generic;
using UnityEngine;

namespace Breakpoint
{
    /// <summary>
    /// The practice dummy in the Hall of Gates. Same armor rules as the guardians: diagonal cuts from above do full
    /// damage, stabs do a little, anything else bounces off, and once its posture breaks only a stab finishes it
    /// (within 7 seconds, or it's back to full health). Every hit shows its damage as a number. A short lesson walks
    /// through each rule once; after that the dummy just stays here for practice.
    /// </summary>
    public class Puppet : MonoBehaviour, ITarget
    {
        const float MaxHp = 100f, MaxPosture = 100f, CutDamage = 10f, CutPosture = 22f, HitRadius = 0.32f;
        public const string DoneKey = "breakpoint.lessonDone";

        Player player;
        Transform pivot, panel, marker, ring;
        Bar hpBar, postureBar;
        TextMesh lesson, countdown;
        float hp = MaxHp, posture, lastHit = -9f, brokenAt = -1f, resetAt = -1f;
        float tiltX, tiltXV, tiltZ, tiltZV;
        int step;
        int[] steps;

        class Num { public TextMesh t; public float born; public Vector3 from; public float size; }
        readonly List<Num> nums = new List<Num>();

        public bool Hittable => resetAt < 0f;
        public bool Open => Broken;
        public Vector3 Root => transform.position;
        public float Radius => HitRadius;
        public Vector3 Chest => transform.position + Vector3.up * 1.3f;
        bool Broken => brokenAt >= 0f;
        bool Lesson => step < steps.Length;
        int Current => Lesson ? steps[step] : -1;

        public void HurtVolume(out Vector3 a, out Vector3 b, out float r)
        {
            var p = Geo.Flat(transform.position);
            a = p + Vector3.up * 0.55f;
            b = p + Vector3.up * 1.95f;
            r = HitRadius;
        }

        public static Puppet Create(Transform parent, Vector3 pos, float yaw, Player player)
        {
            var go = new GameObject("PracticeDummy");
            go.transform.SetParent(parent, false);
            go.transform.localPosition = pos;
            go.transform.localRotation = Quaternion.Euler(0, yaw, 0);
            var p = go.AddComponent<Puppet>();
            p.player = player;
            p.Construct();
            return p;
        }

        // ------------------------------------------------------------------------------------ the lesson

        // 0 one cut, 1 a cross, 2 a glance (VR only: on a keyboard every swing is a clean cut), 3 a stab, 4 break it, 5 finish it
        string StepText(int s)
        {
            bool vr = player.Vr;
            switch (s)
            {
                case 0: return vr ? "Cut it diagonally. Start up high on one side\nand finish low on the other side."
                                  : "Click to swing. Both of your swings\nare diagonal cuts.";
                case 1: return vr ? "Now cut the other diagonal, right away.\nTwo in a row make an X, and the second one hits harder."
                                  : "Click twice, quickly. The second swing goes the other way.\nTwo in a row make an X, and the second one hits harder.";
                case 2: return "Now swing any other way: flat, straight down, or upward.\nIt bounces off. The armor only gives to diagonal cuts and stabs.";
                case 3: return vr ? "Stab it. Push the tip straight in.\nA stab only does a little damage, but you'll need it."
                                  : "Press F to stab.\nA stab only does a little damage, but you'll need it.";
                case 4: return "Keep cutting until the orange posture bar fills.\nHits to its health make the posture bar drain slower.";
                case 5: return "It's open. Stab it now!\nWait more than 7 seconds and it's back to full health.";
                default: return vr ? "That's everything. Pick a gate when you're ready.\nGuardians follow the same rules. Come back to practise anytime."
                                   : "That's everything. Pick a gate when you're ready.\nGuardians follow the same rules. Come back to practise anytime.";
            }
        }

        void ShowStep()
        {
            if (Lesson) lesson.text = $"PRACTICE  {step + 1} of {steps.Length}\n" + StepText(Current);
            else lesson.text = "PRACTICE DUMMY\n" + StepText(-1);
        }

        void Advance()
        {
            step++;
            if (!Lesson)
            {
                PlayerPrefs.SetInt(DoneKey, 1);
                PlayerPrefs.Save();
                Sfx.Bell(transform.position + Vector3.up * 2f);
            }
            ShowStep();
        }

        // ------------------------------------------------------------------------------------ hits

        public void ReceiveStrike(Player p, float power, Vector3 point, StrikeKind kind)
        {
            if (!Hittable) return;
            var dir = Geo.Flat(point - p.HeadPos).normalized;
            var away = (point - Chest).normalized;
            lastHit = Time.time;

            if (Broken)
            {
                if (kind == StrikeKind.Stab) { Finish(point, dir); return; }
                Sfx.Glance(point);
                Fx.Sparks(point, away, new Color(0.6f, 0.62f, 0.66f), 0.35f);
                Push(dir, 3f);
                Number(point, "0  needs a stab", new Color(0.7f, 0.72f, 0.76f), 0.09f);
                Game.I.Hud.NeedStab();
                return;
            }

            if (kind == StrikeKind.Glance)
            {
                Sfx.Glance(point);
                Fx.Sparks(point, away, new Color(0.6f, 0.62f, 0.66f), 0.35f);
                Push(dir, 4f);
                Number(point, "0  bounced off", new Color(0.7f, 0.72f, 0.76f), 0.09f);
                Game.I.Hud.Glance();
                if (Current == 2) Advance();
                return;
            }

            bool stab = kind == StrikeKind.Stab;
            float dmg = Mathf.Round(CutDamage * power * (stab ? Boss.StabDamage : 1f));
            hp -= dmg;
            posture += CutPosture * power * (stab ? 0.5f : 1f);
            // during the first lessons the bar fills but doesn't break; breaking it is its own lesson
            if (Lesson && Current < 4) { posture = Mathf.Min(posture, MaxPosture * 0.9f); hp = Mathf.Max(hp, 10f); }
            Sfx.Hit(point);
            Fx.Sparks(point, away, new Color(1f, 0.8f, 0.45f), stab ? 0.5f : 0.8f);
            Fx.Emit(point, away, new Fx.Burst
            {
                count = stab ? 6 : 12, life = 0.9f, lifeJitter = 0.4f, speed = 2.2f, speedJitter = 0.6f, size = 0.05f, sizeJitter = 0.5f,
                gravity = 4f, spread = 50f, color = new Color(0.85f, 0.72f, 0.42f), texture = Tex.Petal,
            });
            Push(dir, stab ? 8f : 16f);
            if (stab) Number(point, dmg + "  stab", new Color(0.6f, 0.85f, 1f), 0.11f);
            else if (p.LastCross) Number(point, dmg + "  cross!", new Color(1f, 0.6f, 0.25f), 0.14f);
            else Number(point, dmg.ToString(), new Color(1f, 0.92f, 0.65f), 0.12f);

            if (Current == 0 && !stab) Advance();
            else if (Current == 1 && p.LastCross) Advance();
            else if (Current == 3 && stab) Advance();

            if (hp <= 0f || posture >= MaxPosture) Break();
        }

        void Break()
        {
            hp = Mathf.Max(hp, 0f);
            posture = MaxPosture;
            brokenAt = Time.time;
            Sfx.Crash(Chest);
            Fx.Sparks(Chest, transform.forward, new Color(1f, 0.4f, 0.2f), 1.2f);
            marker.gameObject.SetActive(true);
            Game.I.Hud.Broken();
            if (Current == 4) Advance();
        }

        void Finish(Vector3 point, Vector3 dir)
        {
            brokenAt = -1f;
            marker.gameObject.SetActive(false);
            Sfx.Gong();
            Sfx.Hit(point);
            Fx.Sparks(point, -dir, new Color(1f, 0.8f, 0.4f), 2f);
            Fx.Embers(Chest, 30, new Color(1f, 0.5f, 0.2f), 0.4f, 1.5f);
            Haptics.Pulse(true, 1f, 0.3f);
            Game.Hitstop(0.2f);
            Game.I.Hud.Deathblow();
            Number(point, "FINISHED", new Color(1f, 0.35f, 0.25f), 0.18f);
            Push(dir, 40f);
            resetAt = Time.time + 2f;
            if (Current == 5) Advance();
        }

        void Push(Vector3 worldDir, float amount)
        {
            var local = transform.InverseTransformDirection(worldDir);
            tiltXV += local.z * amount * 12f;
            tiltZV -= local.x * amount * 12f;
        }

        void Number(Vector3 at, string text, Color c, float size)
        {
            var side = Vector3.Cross(Vector3.up, Geo.Flat(at - player.HeadPos)).normalized;
            var from = at + side * Random.Range(-0.12f, 0.12f) + Vector3.up * 0.1f;
            var t = Build.Text(null, text, from, size, c);
            nums.Add(new Num { t = t, born = Time.unscaledTime, from = from, size = size });
        }

        // ------------------------------------------------------------------------------------ update

        void Update()
        {
            float dt = Time.deltaTime, now = Time.time;

            if (resetAt >= 0f && now >= resetAt)
            {
                resetAt = -1f;
                hp = MaxHp;
                posture = 0f;
            }

            if (Broken && now - brokenAt > Boss.StaggerTime)
            {
                // too slow: it's back to full health, the same as a guardian
                brokenAt = -1f;
                hp = MaxHp;
                posture = 0f;
                marker.gameObject.SetActive(false);
                Sfx.Block(Chest);
                Game.I.Hud.Hint("Too slow. It's back to full health.", 2.5f);
                Number(Chest + Vector3.up * 0.5f, "full health", new Color(0.7f, 1f, 0.75f), 0.1f);
                if (Current == 5) { step--; ShowStep(); }
            }

            if (!Broken && resetAt < 0f && now - lastHit > 1.5f)
            {
                // posture drains on its own, slower when it's hurt; health comes back after a few quiet seconds
                posture = Mathf.Max(0f, posture - 10f * (0.25f + 0.75f * hp / MaxHp) * dt);
                if (now - lastHit > 4f) hp = Mathf.Min(MaxHp, hp + 25f * dt);
            }

            // sway: hits rock it on its post; broken, it sags back; finished, it folds over backward
            float sag = resetAt >= 0f ? -55f : Broken ? -20f : 0f;
            Geo.Spring(ref tiltX, ref tiltXV, sag, 9f, dt, 0.25f);
            Geo.Spring(ref tiltZ, ref tiltZV, 0f, 9f, dt, 0.25f);
            tiltX = Mathf.Clamp(tiltX, -70f, 40f);
            tiltZ = Mathf.Clamp(tiltZ, -40f, 40f);
            pivot.localRotation = Quaternion.Euler(tiltX, 0, tiltZ);
        }

        void LateUpdate()
        {
            var cam = player.Cam;
            float now = Time.unscaledTime;
            hpBar.Set(hp / MaxHp);
            hpBar.Tick(Time.unscaledDeltaTime);
            postureBar.Set(posture / MaxPosture);
            postureBar.SetColor(Broken ? new Color(1f, 0.15f, 0.05f) * (0.7f + 0.3f * Mathf.Sin(now * 18f)) : new Color(1f, 0.62f, 0.18f));
            Build.FaceCamera(panel, cam);

            if (Broken)
            {
                marker.position = transform.position + Vector3.up * 1.3f;
                Build.FaceCamera(marker, cam);
                float left = Mathf.Max(0f, Boss.StaggerTime - (Time.time - brokenAt));
                ring.localRotation = Quaternion.Euler(0, 0, now * 120f);
                ring.localScale = Vector3.one * Mathf.Lerp(0.25f, 0.55f, left / Boss.StaggerTime);
                countdown.text = Mathf.CeilToInt(left).ToString();
            }

            for (int i = nums.Count - 1; i >= 0; i--)
            {
                var n = nums[i];
                float age = now - n.born;
                if (age > 1.3f || n.t == null)
                {
                    if (n.t != null) Destroy(n.t.gameObject);
                    nums.RemoveAt(i);
                    continue;
                }
                n.t.transform.position = n.from + Vector3.up * (0.45f * Geo.EaseOutCubic(age / 1.3f));
                n.t.transform.rotation = Quaternion.LookRotation(n.t.transform.position - cam.transform.position);
                n.t.transform.localScale = Vector3.one * (age < 0.12f ? Mathf.Lerp(1.6f, 1f, age / 0.12f) : 1f);
                var c = n.t.color;
                c.a = Mathf.Clamp01((1.3f - age) / 0.4f);
                n.t.color = c;
            }
        }

        void OnDestroy()
        {
            foreach (var n in nums) if (n.t != null) Destroy(n.t.gameObject);
        }

        // ------------------------------------------------------------------------------------ dev

        /// <summary>For the screenshot tool: one of each kind of hit, and optionally a broken posture.</summary>
        public void DevDemo(bool breakIt)
        {
            if (breakIt)
            {
                posture = MaxPosture - 1f;
                if (Lesson) step = System.Array.IndexOf(steps, 4);
                ReceiveStrike(player, 1f, Chest + transform.forward * 0.3f, StrikeKind.Cut);
                return;
            }
            ReceiveStrike(player, 1f, Chest + transform.forward * 0.3f + Vector3.up * 0.25f, StrikeKind.Cut);
            ReceiveStrike(player, 1f, Chest + transform.forward * 0.3f + transform.right * 0.2f, StrikeKind.Glance);
            ReceiveStrike(player, 1f, Chest + transform.forward * 0.3f - Vector3.up * 0.25f, StrikeKind.Stab);
        }

        // ------------------------------------------------------------------------------------ build

        void Construct()
        {
            steps = player.Vr ? new[] { 0, 1, 2, 3, 4, 5 } : new[] { 0, 1, 3, 4, 5 };
            step = PlayerPrefs.GetInt(DoneKey, 0) == 1 ? steps.Length : 0;

            var wood = Mat.Lit(new Color(0.36f, 0.25f, 0.16f), 0.25f, 0f, Surf.Wood, 1.5f);
            var straw = Mat.Lit(new Color(0.72f, 0.6f, 0.36f), 0.1f, 0f, Surf.Rope, 3f);
            var rope = Mat.Lit(new Color(0.45f, 0.32f, 0.2f), 0.15f, 0f, Surf.Rope);
            var lacquer = Mat.Lit(new Color(0.5f, 0.08f, 0.05f), 0.65f, 0f, Surf.Lacquer);
            var trim = Mat.Lit(new Color(0.7f, 0.55f, 0.28f), 0.6f, 0.9f, Surf.Bronze);
            var mat = Mat.Lit(new Color(0.46f, 0.42f, 0.3f), 0.1f, 0f, Surf.Cloth, 3f);

            // a straw mat on the floor marks the practice spot; cross feet hold the post
            Build.Mesh(Meshes.Lathe(new[] { new Vector2(1.5f, 0f), new Vector2(1.5f, 0.015f), new Vector2(0.001f, 0.015f) }, 10), transform, Vector3.zero, mat);
            Build.Mesh(Meshes.RoundedBox(new Vector3(0.9f, 0.1f, 0.14f), 0.03f), transform, new Vector3(0, 0.06f, 0), wood);
            Build.Mesh(Meshes.RoundedBox(new Vector3(0.14f, 0.1f, 0.9f), 0.03f), transform, new Vector3(0, 0.06f, 0), wood);

            pivot = Build.Empty("Pivot", transform, new Vector3(0, 0.1f, 0));
            Build.Mesh(Meshes.Lathe(new[] { new Vector2(0.065f, 0f), new Vector2(0.055f, 1.8f), new Vector2(0.001f, 1.82f) }, 12), pivot, Vector3.zero, wood);
            // straw body, bound with rope
            Build.Mesh(Meshes.Lathe(new[]
            {
                new Vector2(0.07f, 0.62f), new Vector2(0.2f, 0.72f), new Vector2(0.27f, 0.9f), new Vector2(0.29f, 1.15f),
                new Vector2(0.26f, 1.38f), new Vector2(0.17f, 1.5f), new Vector2(0.07f, 1.54f),
            }, 16), pivot, Vector3.zero, straw);
            foreach (var y in new[] { 0.8f, 1.05f, 1.32f })
                Build.Mesh(Meshes.Torus(y < 1f ? 0.25f : y < 1.2f ? 0.29f : 0.27f, 0.014f, 20, 5), pivot, new Vector3(0, y, 0), rope, new Vector3(90, 0, 0));
            // the armor that cuts have to beat: a lacquered breastplate with a bronze rim
            Build.Mesh(Meshes.RoundedBox(new Vector3(0.44f, 0.4f, 0.07f), 0.03f), pivot, new Vector3(0, 1.12f, 0.27f), lacquer, new Vector3(-4, 0, 0));
            Build.Mesh(Meshes.RoundedBox(new Vector3(0.48f, 0.04f, 0.08f), 0.015f), pivot, new Vector3(0, 1.33f, 0.27f), trim, new Vector3(-4, 0, 0));
            // crossbar arms and a straw head with a red band
            Build.Mesh(Meshes.RoundedBox(new Vector3(1.0f, 0.08f, 0.08f), 0.03f), pivot, new Vector3(0, 1.42f, 0), wood);
            foreach (var x in new[] { -0.46f, 0.46f })
                Build.Mesh(Meshes.Lathe(new[] { new Vector2(0.001f, -0.08f), new Vector2(0.07f, -0.05f), new Vector2(0.07f, 0.05f), new Vector2(0.001f, 0.08f) }, 10), pivot, new Vector3(x, 1.42f, 0), straw, new Vector3(0, 0, 90));
            Build.Mesh(Meshes.Lathe(new[]
            {
                new Vector2(0.001f, 1.56f), new Vector2(0.1f, 1.6f), new Vector2(0.14f, 1.7f), new Vector2(0.13f, 1.8f), new Vector2(0.08f, 1.88f), new Vector2(0.001f, 1.9f),
            }, 14), pivot, Vector3.zero, straw);
            Build.Mesh(Meshes.Torus(0.14f, 0.018f, 20, 5), pivot, new Vector3(0, 1.74f, 0), lacquer, new Vector3(90, 0, 0));

            // health and posture bars, and the lesson, float above it
            panel = Build.Empty("Panel", transform, new Vector3(0, 2.12f, 0));
            hpBar = new Bar(panel, new Vector3(0, 0.03f, 0), 0.6f, 0.026f, Hud.HpColor, false);
            postureBar = new Bar(panel, new Vector3(0, -0.02f, 0), 0.5f, 0.018f, new Color(1f, 0.62f, 0.18f), true);
            // a solid backing so the gate names behind it don't show through the lesson
            Build.Mesh(Meshes.RoundedBox(new Vector3(1.62f, 0.25f, 0.02f), 0.01f), panel, new Vector3(0, 0.3f, 0.03f), Mat.Lit(new Color(0.03f, 0.03f, 0.035f), 0.3f), default, null, false);
            lesson = Build.Text(panel, "", new Vector3(0, 0.3f, 0), 0.05f, new Color(1f, 0.93f, 0.78f));

            marker = Build.Empty("Broken", transform, new Vector3(0, 1.3f, 0));
            Build.Prim(PrimitiveType.Quad, marker, new Vector3(0, 0, -0.4f), Vector3.one * 0.3f, Mat.Additive(new Color(1f, 0.2f, 0.12f), Tex.SoftDot), default, false);
            ring = Build.Prim(PrimitiveType.Quad, marker, new Vector3(0, 0, -0.4f), Vector3.one * 0.55f, Mat.Additive(new Color(1f, 0.35f, 0.15f), Tex.Ring), default, false).transform;
            countdown = Build.Text(marker, "", new Vector3(0.55f, 0.25f, -0.4f), 0.2f, new Color(1f, 0.45f, 0.3f));
            marker.gameObject.SetActive(false);

            ShowStep();
        }
    }
}
