using System.Collections.Generic;
using UnityEngine;

namespace Breakpoint
{
    public class Portal
    {
        public Vector3 pos;
        public int boss;
        public Material mat;
        public Color color;
        public TextMesh best;
        public Transform swirl;
        public Light light;
    }

    /// <summary>A loaded room: geometry root, walkable bounds, spawn points, look and sound.</summary>
    public class Area
    {
        public Transform root, stat, dyn;
        public Vector3 spawn, bossSpawn;
        public System.Func<Vector3, Vector3> clamp;
        public readonly List<Portal> portals = new List<Portal>();
        public Transform barrier;
        public Material barrierMat;
        public Mood mood;
        public Sfx.Room room;
        public bool wood;
        public Transform bell;
    }

    public static class World
    {
        static System.Func<Vector3, Vector3> Circle(float r) => p =>
        {
            var f = Geo.Flat(p);
            if (f.magnitude <= r) return p;
            f = f.normalized * r;
            return new Vector3(f.x, p.y, f.z);
        };

        static Area NewArea(string name)
        {
            var a = new Area { root = new GameObject(name).transform };
            a.stat = Build.Empty("Static", a.root, Vector3.zero);
            a.dyn = Build.Empty("Dynamic", a.root, Vector3.zero);
            return a;
        }

        static void Finish(Area a, AudioReverbPreset reverb)
        {
            Build.Bake(a.stat.gameObject);
            var z = a.root.gameObject.AddComponent<AudioReverbZone>();
            z.reverbPreset = reverb;
            z.minDistance = 20f;
            z.maxDistance = 45f;
        }

        static GameObject M(Mesh mesh, Transform parent, Vector3 pos, Material mat, Vector3 euler = default, Vector3? scale = null)
            => Build.Mesh(mesh, parent, pos, mat, euler, scale);

        static Light PointLight(Transform parent, Vector3 pos, Color c, float intensity, float range)
        {
            var l = new GameObject("Light").AddComponent<Light>();
            l.transform.SetParent(parent, false);
            l.transform.localPosition = pos;
            l.type = LightType.Point;
            l.color = c;
            l.intensity = intensity;
            l.range = range;
            l.shadows = LightShadows.None;
            return l;
        }

        // ------------------------------------------------------------------------------------ props

        /// <summary>Stone lantern (tōrō): base, post, firebox with glowing windows, pyramid roof.</summary>
        static Transform StoneLantern(Transform parent, Vector3 pos, float s, Material stone, Material glow, float yaw = 0)
        {
            var t = Build.Empty("Lantern", parent, pos, new Vector3(0, yaw, 0));
            t.localScale = Vector3.one * s;
            M(Meshes.Lathe(new[] { new Vector2(0.32f, 0f), new Vector2(0.32f, 0.12f), new Vector2(0.24f, 0.18f), new Vector2(0.001f, 0.18f) }, 6), t, Vector3.zero, stone);
            M(Meshes.Lathe(new[] { new Vector2(0.1f, 0.18f), new Vector2(0.09f, 0.75f), new Vector2(0.001f, 0.75f) }, 10), t, Vector3.zero, stone);
            M(Meshes.Lathe(new[] { new Vector2(0.28f, 0.75f), new Vector2(0.28f, 0.82f), new Vector2(0.001f, 0.82f) }, 6), t, Vector3.zero, stone);
            M(Meshes.RoundedBox(new Vector3(0.36f, 0.32f, 0.36f), 0.02f), t, new Vector3(0, 0.99f, 0), stone);
            M(Meshes.RoundedBox(new Vector3(0.2f, 0.18f, 0.38f), 0.01f), t, new Vector3(0, 1.0f, 0), glow);
            M(Meshes.RoundedBox(new Vector3(0.38f, 0.18f, 0.2f), 0.01f), t, new Vector3(0, 1.0f, 0), glow);
            M(Meshes.Lathe(new[] { new Vector2(0.001f, 1.15f), new Vector2(0.44f, 1.15f), new Vector2(0.4f, 1.22f), new Vector2(0.06f, 1.42f), new Vector2(0.001f, 1.44f) }, 4), t, Vector3.zero, stone, new Vector3(0, 45, 0));
            M(Meshes.Lathe(new[] { new Vector2(0.05f, 1.42f), new Vector2(0.07f, 1.5f), new Vector2(0.001f, 1.58f) }, 8), t, Vector3.zero, stone);
            return t;
        }

        /// <summary>Shrine gate: tapered posts, tie beam, curved top beam.</summary>
        static Transform Torii(Transform parent, Vector3 pos, float w, float h, Material lacquer, Material black, float yaw = 0)
        {
            var g = Build.Empty("Gate", parent, pos, new Vector3(0, yaw, 0));
            for (int s = -1; s <= 1; s += 2)
            {
                M(Meshes.Lathe(new[] { new Vector2(0.2f, 0f), new Vector2(0.17f, h - 0.3f), new Vector2(0.17f, h) }, 14), g, new Vector3(s * w / 2, 0, 0), lacquer);
                M(Meshes.Lathe(new[] { new Vector2(0.26f, 0f), new Vector2(0.25f, 0.35f), new Vector2(0.21f, 0.4f) }, 14), g, new Vector3(s * w / 2, 0, 0), black);
                M(Meshes.RoundedBox(new Vector3(0.7f, 0.24f, 0.46f), 0.04f), g, new Vector3(s * (w / 2 + 0.95f), h + 0.16f, 0), black, new Vector3(0, 0, s * 8f));
            }
            M(Meshes.RoundedBox(new Vector3(w + 0.6f, 0.18f, 0.16f), 0.03f), g, new Vector3(0, h - 0.62f, 0), lacquer);
            M(Meshes.RoundedBox(new Vector3(w + 0.9f, 0.2f, 0.32f), 0.03f), g, new Vector3(0, h - 0.04f, 0), lacquer);
            M(Meshes.RoundedBox(new Vector3(w + 1.4f, 0.24f, 0.46f), 0.04f), g, new Vector3(0, h + 0.18f, 0), black);
            M(Meshes.RoundedBox(new Vector3(0.16f, 0.46f, 0.12f), 0.02f), g, new Vector3(0, h - 0.33f, 0), black);
            return g;
        }

        static void Tree(Transform parent, Vector3 pos, float s, Material bark, Material leaves, int seed)
        {
            var r = new System.Random(seed);
            float F() => (float)r.NextDouble();
            var t = Build.Empty("Tree", parent, pos, new Vector3(0, F() * 360f, 0));
            t.localScale = Vector3.one * s;
            M(Meshes.Lathe(new[] { new Vector2(0.32f, 0f), new Vector2(0.22f, 0.4f), new Vector2(0.18f, 1.6f), new Vector2(0.12f, 2.6f), new Vector2(0.06f, 3.2f) }, 10), t, Vector3.zero, bark, new Vector3(6, 0, 4));
            for (int k = 0; k < 3; k++)
            {
                var dir = Quaternion.Euler(0, k * 120f + F() * 40f, 0) * Vector3.forward;
                M(Meshes.Limb(1.4f, 0.09f, 0.04f), t, Vector3.up * (1.8f + k * 0.35f), bark, Quaternion.LookRotation(dir + Vector3.up * 0.6f).eulerAngles);
            }
            for (int k = 0; k < 7; k++)
            {
                var off = new Vector3(F() * 2.6f - 1.3f, 2.7f + F() * 1.3f, F() * 2.6f - 1.3f);
                float sz = 1.2f + F() * 0.9f;
                Build.Prim(PrimitiveType.Sphere, t, off, new Vector3(sz * 1.3f, sz * 0.8f, sz * 1.2f), leaves);
            }
        }

        static void Rock(Transform parent, Vector3 pos, Vector3 size, Material stone, System.Random r)
        {
            M(Meshes.RoundedBox(Vector3.one, 0.22f, 3), parent, pos, stone,
                new Vector3((float)r.NextDouble() * 20f - 10f, (float)r.NextDouble() * 360f, (float)r.NextDouble() * 20f - 10f), size);
        }

        static void Mountains(Transform parent, Color c, float dist, int count, int seed)
        {
            var m = Mat.Lit(c, 0.05f, 0f, Surf.Stone, 6f);
            var r = new System.Random(seed);
            float F() => (float)r.NextDouble();
            for (int i = 0; i < count; i++)
            {
                float a = i * 360f / count + F() * 12f;
                float h = 5f + F() * 9f, w = 30f + F() * 30f;
                var p = Quaternion.Euler(0, a, 0) * Vector3.forward * (dist + F() * 25f);
                // an irregular ridge profile: a shoulder, a saddle, a peak
                var prof = new[]
                {
                    new Vector2(1f, 0f), new Vector2(0.78f, 0.18f + F() * 0.1f), new Vector2(0.62f, 0.3f), new Vector2(0.5f, 0.42f + F() * 0.08f),
                    new Vector2(0.3f, 0.62f + F() * 0.1f), new Vector2(0.14f, 0.86f), new Vector2(0.001f, 1f),
                };
                M(Meshes.Lathe(prof, 14, false, $"mtn{seed}_{i}"), parent, p + Vector3.down * 2f, m,
                    new Vector3(F() * 6f - 3f, F() * 360f, F() * 6f - 3f), new Vector3(w * (0.8f + F() * 0.8f), h, w * (0.6f + F() * 0.6f)));
            }
        }

        static Transform Barrier(Area a, Transform gate, Color c)
        {
            a.barrierMat = Mat.Additive(c * 0.55f, Tex.Band);
            var t = Build.Prim(PrimitiveType.Quad, gate, new Vector3(0, 0.01f, 0), new Vector3(3.3f, 0.01f, 1), a.barrierMat, default, false).transform;
            var back = Build.Prim(PrimitiveType.Quad, t, Vector3.zero, Vector3.one, a.barrierMat, new Vector3(0, 180, 0), false);
            back.name = "BarrierBack";
            t.SetParent(a.dyn, true);
            return t;
        }

        // ------------------------------------------------------------------------------------ hub

        public static Area Hub()
        {
            var a = NewArea("Hub_HallOfGates");
            a.spawn = new Vector3(0, 0, -4f);
            a.clamp = p => new Vector3(Mathf.Clamp(p.x, -7.6f, 7.6f), p.y, Mathf.Clamp(p.z, -7.6f, 7.4f));
            a.room = Sfx.Room.Hall;
            a.mood = new Mood
            {
                skyTint = new Color(0.5f, 0.48f, 0.55f), ground = new Color(0.22f, 0.16f, 0.16f), atmosphere = 1.15f, skyExposure = 1.1f, sunSize = 0.035f,
                sun = new Color(1f, 0.6f, 0.4f), sunIntensity = 1.5f, sunEuler = new Vector3(9, 150, 0),
                ambientSky = new Color(0.34f, 0.31f, 0.44f), ambientEquator = new Color(0.36f, 0.26f, 0.24f), ambientGround = new Color(0.08f, 0.07f, 0.07f),
                fog = new Color(0.42f, 0.3f, 0.34f), fogStart = 16f, fogEnd = 85f,
                contrast = 14f, saturation = -4f, bloom = 0.85f, bloomThreshold = 0.95f, vignette = 0.3f, filter = new Color(1f, 0.96f, 0.93f),
            };
            var s = a.stat;

            var flag = Mat.Lit(new Color(0.5f, 0.47f, 0.45f), 0.2f, 0f, Surf.Flagstone, 7f);
            var stone = Mat.Lit(new Color(0.46f, 0.45f, 0.44f), 0.15f, 0f, Surf.Stone, 2f);
            var ground = Mat.Lit(new Color(0.3f, 0.28f, 0.22f), 0.05f, 0f, Surf.Ground, 12f);
            var lacquer = Mat.Lit(new Color(0.6f, 0.1f, 0.06f), 0.6f, 0f, Surf.Lacquer);
            var black = Mat.Lit(new Color(0.06f, 0.06f, 0.07f), 0.4f, 0f, Surf.Lacquer);
            var wood = Mat.Lit(new Color(0.32f, 0.22f, 0.15f), 0.25f, 0f, Surf.Wood, 1.5f);
            var bark = Mat.Lit(new Color(0.22f, 0.17f, 0.15f), 0.1f, 0f, Surf.Bark, 2f);
            var blossom = Mat.Lit(new Color(0.95f, 0.62f, 0.72f), 0.1f, 0f, Surf.Cloth, 2f);
            var lantern = Mat.Glow(new Color(1f, 0.62f, 0.3f), 3.5f);

            Build.Prim(PrimitiveType.Cube, s, new Vector3(0, -0.1f, 0), new Vector3(16.4f, 0.2f, 16.4f), flag);
            Build.Prim(PrimitiveType.Cylinder, s, new Vector3(0, -0.25f, 0), new Vector3(120, 0.1f, 120), ground);
            for (int side = 0; side < 4; side++)
            {
                var wall = Build.Empty("Wall", s, Vector3.zero, new Vector3(0, side * 90, 0));
                M(Meshes.RoundedBox(new Vector3(17.2f, 0.25f, 0.9f), 0.06f), wall, new Vector3(0, 0.02f, 8.6f), stone);
                if (side == 0) continue; // the far side opens onto the gates
                M(Meshes.RoundedBox(new Vector3(17.2f, 1.0f, 0.5f), 0.08f), wall, new Vector3(0, 0.5f, 9.0f), stone);
                M(Meshes.RoundedBox(new Vector3(17.6f, 0.14f, 0.8f), 0.05f), wall, new Vector3(0, 1.06f, 9.0f), black);
            }
            foreach (var p in new[] { new Vector3(-7.4f, 0, -7.4f), new Vector3(7.4f, 0, -7.4f), new Vector3(-2.6f, 0, 7.3f), new Vector3(2.6f, 0, 7.3f) })
                StoneLantern(s, p, 1.15f, stone, lantern);
            PointLight(a.dyn, new Vector3(-2.6f, 1.25f, 7.0f), new Color(1f, 0.6f, 0.3f), 2.2f, 6f);
            PointLight(a.dyn, new Vector3(2.6f, 1.25f, 7.0f), new Color(1f, 0.6f, 0.3f), 2.2f, 6f);

            Color[] colors = { new Color(1f, 0.5f, 0.18f), new Color(0.4f, 0.65f, 1f) };
            for (int i = 0; i < 2; i++)
            {
                var pos = new Vector3(i == 0 ? -5.4f : 5.4f, 0, 6.2f);
                Torii(s, pos, 3f, 3.6f, lacquer, black);
                var pm = Mat.Additive(colors[i], Tex.Ring);
                var swirl = Build.Prim(PrimitiveType.Quad, a.dyn, pos + new Vector3(0, 1.55f, 0), new Vector3(2.6f, 2.6f, 1), pm, new Vector3(0, 180, 0), false).transform;
                var veil = Build.Prim(PrimitiveType.Quad, a.dyn, pos + new Vector3(0, 1.55f, 0.01f), new Vector3(2.8f, 3.2f, 1), Mat.Additive(colors[i] * 0.6f, Tex.SoftDot), new Vector3(0, 180, 0), false);
                veil.name = "Veil";
                Fx.Field(a.dyn, pos + new Vector3(0, 1.4f, 0), new Vector3(2.6f, 3f, 0.4f), 14, new Fx.Burst
                {
                    life = 2.5f, lifeJitter = 0.4f, speed = 0.15f, size = 0.05f, sizeJitter = 0.5f, gravity = -0.02f, spread = 0.3f,
                    color = colors[i] * 2f, additive = true, texture = Tex.SoftDot,
                });
                var light = PointLight(a.dyn, pos + new Vector3(0, 1.6f, -0.6f), colors[i], 3f, 7f);
                Build.Text(a.dyn, Build.Spaced(Bosses.Names[i]), pos + new Vector3(0, 4.55f, -0.3f), 0.2f, new Color(1f, 0.93f, 0.8f));
                Build.Text(a.dyn, Bosses.Subtitles[i], pos + new Vector3(0, 4.25f, -0.3f), 0.11f, new Color(0.85f, 0.82f, 0.75f));
                var best = Build.Text(a.dyn, "", pos + new Vector3(0, 0.3f, -0.5f), 0.12f, new Color(1f, 0.9f, 0.6f));
                a.portals.Add(new Portal { pos = pos, boss = i, mat = pm, color = colors[i], best = best, swirl = swirl, light = light });
            }

            // How-to-play board between the gates: a roofed notice board.
            var board = Build.Empty("Board", s, new Vector3(0, 0, 7.6f));
            M(Meshes.RoundedBox(new Vector3(5.4f, 2.7f, 0.12f), 0.03f), board, new Vector3(0, 2.0f, 0.05f), black);
            M(Meshes.RoundedBox(new Vector3(5.6f, 2.9f, 0.08f), 0.03f), board, new Vector3(0, 2.0f, 0.12f), wood);
            for (int k = -1; k <= 1; k += 2)
                M(Meshes.RoundedBox(new Vector3(0.18f, 3.7f, 0.18f), 0.03f), board, new Vector3(k * 2.85f, 1.85f, 0.1f), wood);
            M(Meshes.RoundedBox(new Vector3(6.4f, 0.14f, 0.9f), 0.04f), board, new Vector3(0, 3.62f, 0.05f), black, new Vector3(12, 0, 0));
            var txt = Build.Empty("BoardText", a.dyn, new Vector3(0, 0, 7.58f));
            Build.Text(txt, "B R E A K P O I N T", new Vector3(0, 3.05f, 0), 0.24f, new Color(1f, 0.86f, 0.58f));
            Build.Text(txt,
                "Walk into a gate to face its guardian.\n\n" +
                "DEFLECT: guard just as a blow lands. Listen for the chime.\n" +
                "Deflects fill the guardian's POSTURE. Fill it, then STRIKE.\n" +
                "Wounds slow its recovery: health damage makes posture stick.\n" +
                "RED attacks can't be blocked: DUCK sweeps, SIDESTEP thrusts.\n\n" +
                "VR  L-stick move | R-stick turn | A dash | X drink (gourd to mouth)\n" +
                "      hold the blade across your body to guard, swing it to strike\n" +
                "PC  WASD | mouse | LMB strike (x3 combo) | RMB guard | Q lock on\n" +
                "      Space dash | Ctrl duck | R drink | Backspace leave a fight",
                new Vector3(0, 1.75f, 0), 0.1f, new Color(0.92f, 0.9f, 0.85f));

            Tree(s, new Vector3(-6.4f, 0, -1.5f), 1.1f, bark, blossom, 3);
            Tree(s, new Vector3(6.6f, 0, -2.5f), 1.0f, bark, blossom, 7);
            Tree(s, new Vector3(-10.5f, 0, 6f), 1.4f, bark, blossom, 9);
            Tree(s, new Vector3(11f, 0, 7f), 1.3f, bark, blossom, 12);
            Mountains(s, new Color(0.2f, 0.18f, 0.24f), 85f, 26, 4);
            var rr = new System.Random(5);
            for (int i = 0; i < 14; i++)
            {
                var p = Quaternion.Euler(0, rr.Next(360), 0) * Vector3.forward * (12f + (float)rr.NextDouble() * 10f);
                Rock(s, p, new Vector3(1f + (float)rr.NextDouble() * 2f, 0.6f + (float)rr.NextDouble(), 1f + (float)rr.NextDouble() * 2f), stone, rr);
            }

            Fx.Field(a.dyn, new Vector3(0, 4f, 0), new Vector3(18f, 4f, 18f), 10, new Fx.Burst
            {
                life = 7f, lifeJitter = 0.3f, speed = 0.3f, size = 0.06f, sizeJitter = 0.4f, gravity = 0.015f, spread = 0.6f,
                color = new Color(1f, 0.75f, 0.82f, 0.9f), texture = Tex.Petal,
            });
            Finish(a, AudioReverbPreset.Plain);
            return a;
        }

        // ------------------------------------------------------------------------------------ arenas

        public static Area Arena(int index) => index == 0 ? Courtyard() : Pond();

        /// <summary>The Warden's ruined temple courtyard at sunset, the great bell behind it.</summary>
        static Area Courtyard()
        {
            var a = NewArea("Arena_BellfallCourtyard");
            a.spawn = new Vector3(0, 0, -8f);
            a.bossSpawn = new Vector3(0, 0, 4.5f);
            a.clamp = Circle(10.5f);
            a.room = Sfx.Room.Courtyard;
            a.mood = new Mood
            {
                skyTint = new Color(0.55f, 0.48f, 0.46f), ground = new Color(0.3f, 0.2f, 0.16f), atmosphere = 1.5f, skyExposure = 1.25f, sunSize = 0.045f,
                sun = new Color(1f, 0.56f, 0.3f), sunIntensity = 2.1f, sunEuler = new Vector3(12, 205, 0),
                ambientSky = new Color(0.42f, 0.34f, 0.38f), ambientEquator = new Color(0.5f, 0.32f, 0.24f), ambientGround = new Color(0.1f, 0.07f, 0.06f),
                fog = new Color(0.66f, 0.4f, 0.3f), fogStart = 22f, fogEnd = 95f,
                contrast = 16f, saturation = 2f, bloom = 1.0f, bloomThreshold = 0.9f, vignette = 0.34f, filter = new Color(1f, 0.95f, 0.88f),
                bloomTint = new Color(1f, 0.85f, 0.7f),
            };
            var s = a.stat;
            var flag = Mat.Lit(new Color(0.55f, 0.5f, 0.46f), 0.22f, 0f, Surf.Flagstone, 11f);
            var stone = Mat.Lit(new Color(0.5f, 0.47f, 0.44f), 0.15f, 0f, Surf.Stone, 2f);
            var darkStone = Mat.Lit(new Color(0.3f, 0.29f, 0.28f), 0.2f, 0f, Surf.Stone, 2f);
            var ground = Mat.Lit(new Color(0.32f, 0.3f, 0.2f), 0.05f, 0f, Surf.Ground, 14f);
            var bronze = Mat.Lit(new Color(0.42f, 0.3f, 0.17f), 0.55f, 0.85f, Surf.Bronze, 2f);
            var wood = Mat.Lit(new Color(0.24f, 0.15f, 0.1f), 0.3f, 0f, Surf.Wood, 2f);
            var roof = Mat.Lit(new Color(0.12f, 0.12f, 0.14f), 0.35f, 0.2f, Surf.Planks, 4f);
            var lacquer = Mat.Lit(new Color(0.55f, 0.1f, 0.06f), 0.6f, 0f, Surf.Lacquer);
            var banner = Mat.Cloth(new Color(0.5f, 0.07f, 0.05f));
            banner.SetFloat("_Cull", 0f);
            var lantern = Mat.Glow(new Color(1f, 0.58f, 0.25f), 4f);

            Build.Prim(PrimitiveType.Cylinder, s, new Vector3(0, -0.05f, 0), new Vector3(24, 0.05f, 24), flag);
            M(Meshes.Torus(12f, 0.25f, 64, 8), s, new Vector3(0, -0.02f, 0), darkStone, default, new Vector3(1f, 0.6f, 1f));
            Build.Prim(PrimitiveType.Cylinder, s, new Vector3(0, -0.3f, 0), new Vector3(160, 0.2f, 160), ground);

            var rng = new System.Random(21);
            for (int i = 0; i < 12; i++)
            {
                float ang = i * 30f + 15f;
                var p = Quaternion.Euler(0, ang, 0) * new Vector3(0, 0, 13.2f);
                if (p.z < -11f) continue; // the entrance
                bool broken = i % 4 == 1;
                float h = broken ? 2.2f + (float)rng.NextDouble() * 1.5f : 5.6f;
                M(Meshes.Lathe(new[] { new Vector2(0.75f, 0f), new Vector2(0.72f, 0.35f), new Vector2(0.5f, 0.45f), new Vector2(0.44f, h - 0.4f), new Vector2(0.58f, h - 0.2f), new Vector2(0.001f, h) }, 12), s, p, stone);
                if (broken)
                {
                    var fall = Quaternion.Euler(0, ang + 70f, 0) * Vector3.forward;
                    M(Meshes.Lathe(new[] { new Vector2(0.44f, 0f), new Vector2(0.44f, 2.4f) }, 12), s, p + fall * 1.5f + Vector3.up * 0.4f, stone, Quaternion.LookRotation(fall).eulerAngles + new Vector3(88, 0, 0));
                }
                else
                {
                    M(Meshes.RoundedBox(new Vector3(1.4f, 0.3f, 1.4f), 0.05f), s, p + Vector3.up * (h + 0.1f), darkStone);
                    if (i % 2 == 0) StoneLantern(s, p + Vector3.up * (h + 0.25f), 0.8f, darkStone, lantern, ang);
                }
            }

            // The great bell, hung in a timber frame behind the Warden.
            var frame = Build.Empty("BellFrame", s, new Vector3(0, 0, 16.5f));
            for (int k = -1; k <= 1; k += 2)
            {
                M(Meshes.RoundedBox(new Vector3(0.6f, 8f, 0.6f), 0.06f), frame, new Vector3(k * 3f, 4f, 0), wood);
                M(Meshes.RoundedBox(new Vector3(1.6f, 0.5f, 1.6f), 0.08f), frame, new Vector3(k * 3f, 0.25f, 0), darkStone);
            }
            M(Meshes.RoundedBox(new Vector3(7.4f, 0.6f, 0.8f), 0.06f), frame, new Vector3(0, 7.6f, 0), wood);
            M(Meshes.RoundedBox(new Vector3(9f, 0.25f, 3.6f), 0.06f), frame, new Vector3(0, 8.4f, -0.7f), roof, new Vector3(-18, 0, 0));
            M(Meshes.RoundedBox(new Vector3(9f, 0.25f, 3.6f), 0.06f), frame, new Vector3(0, 8.4f, 0.7f), roof, new Vector3(18, 0, 0));
            M(Meshes.RoundedBox(new Vector3(9.2f, 0.25f, 0.4f), 0.06f), frame, new Vector3(0, 9.0f, 0), roof);
            a.bell = Build.Empty("Bell", a.dyn, new Vector3(0, 7.3f, 16.5f));
            a.bell.gameObject.AddComponent<Dangle>().stiffness = 2f;
            M(Meshes.Lathe(new[]
            {
                new Vector2(1.45f, -4.0f), new Vector2(1.4f, -3.75f), new Vector2(1.25f, -3.2f), new Vector2(1.15f, -2.0f),
                new Vector2(1.05f, -1.0f), new Vector2(0.85f, -0.5f), new Vector2(0.4f, -0.3f), new Vector2(0.001f, -0.28f),
            }, 32), a.bell, Vector3.zero, bronze);
            M(Meshes.Torus(1.43f, 0.08f, 40, 8), a.bell, new Vector3(0, -3.85f, 0), bronze);
            M(Meshes.Torus(1.2f, 0.05f, 40, 6), a.bell, new Vector3(0, -2.6f, 0), bronze);
            M(Meshes.Torus(0.25f, 0.08f, 16, 8), a.bell, new Vector3(0, -0.1f, 0), bronze, new Vector3(0, 0, 90));

            // Temple hall silhouette beyond the bell.
            var hall = Build.Empty("Hall", s, new Vector3(0, 0, 30f));
            M(Meshes.RoundedBox(new Vector3(22f, 1.2f, 10f), 0.1f), hall, new Vector3(0, 0.6f, 0), darkStone);
            M(Meshes.RoundedBox(new Vector3(18f, 6f, 8f), 0.1f), hall, new Vector3(0, 4.2f, 0), wood);
            M(Meshes.Lathe(new[] { new Vector2(1f, 0f), new Vector2(0.92f, 0.08f), new Vector2(0.55f, 0.5f), new Vector2(0.001f, 0.75f) }, 4), hall, new Vector3(0, 7.2f, 0), roof, new Vector3(0, 45, 0), new Vector3(16f, 8f, 9f));
            for (int k = -2; k <= 2; k++)
                M(Meshes.RoundedBox(new Vector3(0.5f, 6f, 0.5f), 0.04f), hall, new Vector3(k * 4f, 4.2f, -4.1f), lacquer);
            Mountains(s, new Color(0.24f, 0.19f, 0.21f), 100f, 26, 9);

            for (int i = 0; i < 18; i++)
            {
                var p = Quaternion.Euler(0, rng.Next(360), 0) * Vector3.forward * (15f + (float)rng.NextDouble() * 12f);
                if (p.z < -12f && Mathf.Abs(p.x) < 4f) continue;
                Rock(s, p, new Vector3(0.6f + (float)rng.NextDouble() * 2.2f, 0.4f + (float)rng.NextDouble() * 1.4f, 0.6f + (float)rng.NextDouble() * 2.2f), darkStone, rng);
            }

            // Banners on poles either side of the bell.
            for (int k = -1; k <= 1; k += 2)
            {
                var pole = Build.Empty("Banner", a.dyn, new Vector3(k * 7.5f, 0, 11.5f));
                M(Meshes.Lathe(new[] { new Vector2(0.07f, 0f), new Vector2(0.05f, 6.5f) }, 8), pole, Vector3.zero, wood);
                M(Meshes.RoundedBox(new Vector3(1.4f, 0.08f, 0.08f), 0.02f), pole, new Vector3(0, 6.3f, 0), wood);
                var rb = Ribbon.Create(pole, new Vector3(0, 6.25f, 0.05f), banner, 12, 0.3f, 1.2f);
                rb.transform.SetParent(a.dyn, false);
                rb.taper = 0.9f;
                rb.gravity = 5f;
                rb.wind = new Vector3(-1.5f, 0f, -2.5f);
            }

            var gate = Torii(s, new Vector3(0, 0, -11.6f), 3.4f, 4f, lacquer, darkStone);
            a.barrier = Barrier(a, gate, new Color(1f, 0.45f, 0.15f));
            PointLight(a.dyn, new Vector3(0, 2.5f, -11f), new Color(1f, 0.5f, 0.2f), 2f, 6f);

            Fx.Field(a.dyn, new Vector3(0, 1.5f, 0), new Vector3(26f, 3f, 26f), 22, new Fx.Burst
            {
                life = 5f, lifeJitter = 0.4f, speed = 0.4f, size = 0.035f, sizeJitter = 0.5f, gravity = -0.03f, spread = 0.8f,
                color = new Color(1f, 0.55f, 0.2f) * 2.5f, additive = true, texture = Tex.SoftDot,
            });
            Fx.Field(a.dyn, new Vector3(0, 0.6f, 0), new Vector3(28f, 1f, 28f), 4, new Fx.Burst
            {
                life = 9f, lifeJitter = 0.3f, speed = 0.15f, size = 3.5f, sizeJitter = 0.4f, spread = 0.2f,
                color = new Color(0.75f, 0.55f, 0.45f, 0.12f), texture = Tex.SoftDot,
            });
            Finish(a, AudioReverbPreset.Arena);
            return a;
        }

        /// <summary>The Lancer's moonlit deck over still water.</summary>
        static Area Pond()
        {
            var a = NewArea("Arena_MoonmirrorPond");
            a.spawn = new Vector3(0, 0, -7.5f);
            a.bossSpawn = new Vector3(0, 0, 4.5f);
            a.clamp = Circle(9.5f);
            a.room = Sfx.Room.Pond;
            a.wood = true;
            a.mood = new Mood
            {
                skyTint = new Color(0.22f, 0.3f, 0.62f), ground = new Color(0.02f, 0.03f, 0.06f), atmosphere = 0.55f, skyExposure = 0.4f, sunSize = 0.045f, reflections = 0.35f,
                sun = new Color(0.62f, 0.74f, 1f), sunIntensity = 1.0f, sunEuler = new Vector3(24, 185, 0),
                ambientSky = new Color(0.17f, 0.22f, 0.4f), ambientEquator = new Color(0.1f, 0.13f, 0.24f), ambientGround = new Color(0.03f, 0.03f, 0.05f),
                fog = new Color(0.07f, 0.1f, 0.2f), fogStart = 14f, fogEnd = 80f,
                contrast = 18f, saturation = -8f, bloom = 1.25f, bloomThreshold = 0.8f, vignette = 0.38f, filter = new Color(0.9f, 0.96f, 1.06f),
                bloomTint = new Color(0.8f, 0.9f, 1f),
            };
            var s = a.stat;
            var planks = Mat.Lit(new Color(0.36f, 0.27f, 0.2f), 0.35f, 0f, Surf.Planks, 5f);
            var wood = Mat.Lit(new Color(0.18f, 0.12f, 0.09f), 0.35f, 0f, Surf.Wood, 2f);
            var water = Mat.Lit(new Color(0.01f, 0.02f, 0.045f), 0.9f, 0f, Surf.Water, 30f, 0.5f);
            var stone = Mat.Lit(new Color(0.36f, 0.37f, 0.42f), 0.25f, 0f, Surf.Stone, 2f);
            var reed = Mat.Cloth(new Color(0.16f, 0.22f, 0.15f));
            reed.SetFloat("_Cull", 0f);
            var lacquer = Mat.Lit(new Color(0.1f, 0.12f, 0.26f), 0.6f, 0f, Surf.Lacquer);
            var red = Mat.Lit(new Color(0.5f, 0.08f, 0.06f), 0.6f, 0f, Surf.Lacquer);
            var roof = Mat.Lit(new Color(0.06f, 0.06f, 0.08f), 0.35f, 0.2f, Surf.Planks, 4f);
            var lantern = Mat.Glow(new Color(0.6f, 0.82f, 1f), 3.5f);
            var paperLantern = Mat.Glow(new Color(1f, 0.65f, 0.35f), 3f);

            Build.Prim(PrimitiveType.Plane, s, new Vector3(0, -0.5f, 0), new Vector3(40, 1, 40), water);
            Build.Prim(PrimitiveType.Cylinder, s, new Vector3(0, -0.12f, 0), new Vector3(21, 0.12f, 21), planks);
            M(Meshes.Torus(10.5f, 0.14f, 64, 6), s, new Vector3(0, 0.0f, 0), wood);
            for (int i = 0; i < 16; i++)
            {
                var p = Quaternion.Euler(0, i * 22.5f, 0) * Vector3.forward * 10.4f;
                M(Meshes.Lathe(new[] { new Vector2(0.14f, -1.2f), new Vector2(0.12f, 0.5f), new Vector2(0.001f, 0.56f) }, 8), s, p, wood);
            }

            var rng = new System.Random(11);
            for (int i = 0; i < 60; i++)
            {
                float ang = (float)rng.NextDouble() * 360f;
                if (Mathf.Abs(Mathf.DeltaAngle(ang, 180f)) < 14f) continue; // keep the entrance view clear
                float dist = 12f + (float)rng.NextDouble() * 14f;
                var c = Quaternion.Euler(0, ang, 0) * Vector3.forward * dist;
                for (int k = 0; k < 5; k++)
                {
                    float h = 0.8f + (float)rng.NextDouble() * 1.5f;
                    var off = new Vector3((float)rng.NextDouble() - 0.5f, 0, (float)rng.NextDouble() - 0.5f) * 0.8f;
                    M(Meshes.Lathe(new[] { new Vector2(0.025f, 0f), new Vector2(0.012f, h), new Vector2(0.001f, h + 0.05f) }, 4), s, c + off + Vector3.down * 0.5f, reed,
                        new Vector3((float)rng.NextDouble() * 16f - 8f, (float)rng.NextDouble() * 360f, (float)rng.NextDouble() * 16f - 8f));
                }
            }
            for (int i = 0; i < 6; i++)
            {
                var p = Quaternion.Euler(0, i * 60f + 30f, 0) * new Vector3(0, 0, 13.5f);
                Rock(s, p + Vector3.down * 0.4f, new Vector3(1.6f, 0.8f, 1.4f), stone, rng);
                StoneLantern(s, p + Vector3.up * 0.0f, 1.0f, stone, lantern, i * 60f);
            }
            PointLight(a.dyn, Quaternion.Euler(0, 30f, 0) * new Vector3(0, 1f, 13.5f), new Color(0.55f, 0.75f, 1f), 3f, 9f);
            PointLight(a.dyn, Quaternion.Euler(0, -30f, 0) * new Vector3(0, 1f, 13.5f), new Color(0.55f, 0.75f, 1f), 3f, 9f);

            // Floating paper lanterns on the water.
            for (int i = 0; i < 14; i++)
            {
                var p = Quaternion.Euler(0, rng.Next(360), 0) * Vector3.forward * (11.5f + (float)rng.NextDouble() * 9f);
                M(Meshes.RoundedBox(new Vector3(0.28f, 0.22f, 0.28f), 0.05f), a.dyn, p + Vector3.down * 0.38f, paperLantern, new Vector3(0, rng.Next(90), 0));
            }

            // A pagoda across the water.
            var pagoda = Build.Empty("Pagoda", s, new Vector3(-9f, -0.5f, 34f));
            M(Meshes.RoundedBox(new Vector3(9f, 1f, 9f), 0.1f), pagoda, new Vector3(0, 0.5f, 0), stone);
            for (int tier = 0; tier < 4; tier++)
            {
                float w = 5.6f - tier * 0.9f, y = 1f + tier * 3.1f;
                M(Meshes.RoundedBox(new Vector3(w, 2.5f, w), 0.05f), pagoda, new Vector3(0, y + 1.25f, 0), red);
                M(Meshes.Lathe(new[] { new Vector2(1f, 0f), new Vector2(0.85f, 0.12f), new Vector2(0.45f, 0.42f), new Vector2(0.3f, 0.5f) }, 4), pagoda, new Vector3(0, y + 2.5f, 0), roof, new Vector3(0, 45, 0), new Vector3(w * 1.0f, 1.6f, w * 1.0f));
            }
            M(Meshes.Lathe(new[] { new Vector2(0.15f, 0f), new Vector2(0.08f, 4f), new Vector2(0.001f, 4.2f) }, 8), pagoda, new Vector3(0, 13.4f, 0), Mat.Lit(new Color(0.6f, 0.45f, 0.2f), 0.6f, 0.9f, Surf.Bronze));
            PointLight(a.dyn, new Vector3(-9f, 3f, 29f), new Color(1f, 0.6f, 0.3f), 4f, 10f);
            Mountains(s, new Color(0.06f, 0.08f, 0.13f), 90f, 24, 2);

            var gate = Torii(s, new Vector3(0, 0, -10.4f), 3.2f, 3.8f, lacquer, roof);
            a.barrier = Barrier(a, gate, new Color(0.4f, 0.65f, 1f));

            Fx.Field(a.dyn, new Vector3(0, 1.2f, 0), new Vector3(30f, 2.2f, 30f), 18, new Fx.Burst
            {
                life = 6f, lifeJitter = 0.4f, speed = 0.2f, size = 0.05f, sizeJitter = 0.5f, spread = 0.6f,
                color = new Color(0.6f, 1f, 0.8f) * 2.2f, additive = true, texture = Tex.SoftDot,
            });
            Fx.Field(a.dyn, new Vector3(0, -0.1f, 0), new Vector3(46f, 0.6f, 46f), 8, new Fx.Burst
            {
                life = 12f, lifeJitter = 0.3f, speed = 0.1f, size = 5f, sizeJitter = 0.4f, spread = 0.15f,
                color = new Color(0.55f, 0.65f, 0.85f, 0.1f), texture = Tex.SoftDot,
            });
            Finish(a, AudioReverbPreset.Mountains);
            return a;
        }
    }
}
