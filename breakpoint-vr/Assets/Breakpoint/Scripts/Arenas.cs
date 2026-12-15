using System.Collections.Generic;
using UnityEngine;

namespace Breakpoint
{
    /// <summary>Arenas 3 to 10, one per new guardian. Same shape as the first two: a round floor, the entrance gate at -Z,
    /// the guardian waiting at +Z, set dressing all around. Static geometry is batched; each room has at most two lights.</summary>
    public static partial class World
    {
        /// <summary>The common base: floor, rim, ground, entrance gate with its barrier.</summary>
        static Area Open(string name, float r, Mood mood, Sfx.Room room, Material floor, Material rim, Material ground, int boss, Material gateA, Material gateB)
        {
            var a = NewArea(name);
            a.spawn = new Vector3(0, 0, -(r - 2.5f));
            a.bossSpawn = new Vector3(0, 0, 4.5f);
            a.clamp = Circle(r);
            a.room = room;
            a.mood = mood;
            var s = a.stat;
            Build.Prim(PrimitiveType.Cylinder, s, new Vector3(0, -0.05f, 0), new Vector3(2f * r + 3f, 0.05f, 2f * r + 3f), floor);
            if (rim != null) M(Meshes.Torus(r + 1.5f, 0.25f, 64, 8), s, new Vector3(0, -0.02f, 0), rim, default, new Vector3(1f, 0.6f, 1f));
            if (ground != null) Build.Prim(PrimitiveType.Cylinder, s, new Vector3(0, -0.3f, 0), new Vector3(160, 0.2f, 160), ground);
            var gate = Torii(s, new Vector3(0, 0, -(r + 1.1f)), 3.4f, 4f, gateA, gateB);
            a.barrier = Barrier(a, gate, Bosses.GateColors[boss]);
            return a;
        }

        /// <summary>Points on a circle, skipping the entrance (the -Z side) so the way in stays clear.</summary>
        static List<(Vector3 p, float ang)> Around(int n, float radius, System.Random rng, float jitterR = 0f, float jitterA = 0f, float skip = 22f)
        {
            var list = new List<(Vector3, float)>();
            for (int i = 0; i < n; i++)
            {
                float ang = i * 360f / n + (float)(rng.NextDouble() * 2 - 1) * jitterA;
                if (Mathf.Abs(Mathf.DeltaAngle(ang, 180f)) < skip) continue;
                float rr = radius + (float)(rng.NextDouble() * 2 - 1) * jitterR;
                list.Add((Quaternion.Euler(0, ang, 0) * Vector3.forward * rr, ang));
            }
            return list;
        }

        static Mesh Disc(float r, float h = 0.04f) => Meshes.Lathe(new[] { new Vector2(r, 0f), new Vector2(r, h) }, 28);

        static float F(System.Random r) => (float)r.NextDouble();

        // ------------------------------------------------------------------ 3. the Ashen Ronin: a burned village at dusk

        static Area CinderVillage()
        {
            var mood = new Mood
            {
                skyTint = new Color(0.55f, 0.42f, 0.38f), ground = new Color(0.2f, 0.14f, 0.12f), atmosphere = 1.6f, skyExposure = 0.95f, sunSize = 0.05f,
                sun = new Color(1f, 0.45f, 0.25f), sunIntensity = 1.6f, sunEuler = new Vector3(8, 200, 0),
                ambientSky = new Color(0.36f, 0.28f, 0.3f), ambientEquator = new Color(0.42f, 0.26f, 0.2f), ambientGround = new Color(0.08f, 0.06f, 0.05f),
                fog = new Color(0.42f, 0.3f, 0.26f), fogStart = 12f, fogEnd = 70f,
                contrast = 16f, saturation = -6f, bloom = 1f, bloomThreshold = 0.9f, vignette = 0.36f, filter = new Color(1f, 0.92f, 0.86f), bloomTint = new Color(1f, 0.8f, 0.65f),
            };
            var earth = Mat.Lit(new Color(0.3f, 0.25f, 0.2f), 0.05f, 0f, Surf.Ground, 10f);
            var char_ = Mat.Lit(new Color(0.06f, 0.05f, 0.05f), 0.15f, 0f, Surf.Wood, 2f);
            var planks = Mat.Lit(new Color(0.16f, 0.12f, 0.1f), 0.2f, 0f, Surf.Planks, 2f);
            var roof = Mat.Lit(new Color(0.1f, 0.1f, 0.11f), 0.3f, 0.1f, Surf.Planks, 3f);
            var stone = Mat.Lit(new Color(0.34f, 0.32f, 0.3f), 0.15f, 0f, Surf.Stone, 2f);
            var ember = Mat.Glow(new Color(1f, 0.35f, 0.1f), 2.5f);
            var a = Open("Arena_CinderVillage", 10f, mood, Sfx.Room.Courtyard, earth, char_, Mat.Lit(new Color(0.18f, 0.15f, 0.12f), 0.05f, 0f, Surf.Ground, 14f), 2, char_, roof);
            var s = a.stat;
            var rng = new System.Random(31);

            // burned houses around the square: posts, half-walls, collapsed roofs, glowing embers in the beams
            foreach (var (p, ang) in Around(8, 17f, rng, 2f, 8f, 30f))
            {
                var h = Build.Empty("House", s, p, new Vector3(0, ang + 180f + (F(rng) - 0.5f) * 20f, 0));
                float wdt = 5f + F(rng) * 2f, dep = 4f + F(rng) * 1.5f;
                M(Meshes.RoundedBox(new Vector3(wdt + 0.6f, 0.4f, dep + 0.6f), 0.05f), h, new Vector3(0, 0.2f, 0), stone);
                for (int cx = -1; cx <= 1; cx += 2)
                for (int cz = -1; cz <= 1; cz += 2)
                {
                    float ph = F(rng) < 0.35f ? 1.2f + F(rng) * 1.2f : 3.2f;
                    M(Meshes.RoundedBox(new Vector3(0.28f, ph, 0.28f), 0.03f), h, new Vector3(cx * wdt * 0.5f, 0.4f + ph * 0.5f, cz * dep * 0.5f), char_, new Vector3(F(rng) * 6f, 0, F(rng) * 6f));
                }
                M(Meshes.RoundedBox(new Vector3(wdt, 1.1f + F(rng), 0.12f), 0.02f), h, new Vector3(0, 0.95f, dep * 0.5f), planks, new Vector3(0, 0, (F(rng) - 0.5f) * 8f));
                M(Meshes.RoundedBox(new Vector3(0.12f, 0.8f + F(rng), dep), 0.02f), h, new Vector3(-wdt * 0.5f, 0.8f, 0), planks);
                M(Meshes.RoundedBox(new Vector3(wdt * 0.7f, 0.12f, dep * 0.8f), 0.03f), h, new Vector3(wdt * 0.15f, 1.6f, 0.2f), roof, new Vector3(28f + F(rng) * 10f, 0, 12f));
                M(Meshes.RoundedBox(new Vector3(wdt + 0.4f, 0.22f, 0.22f), 0.03f), h, new Vector3(0, 3.5f, -dep * 0.5f), char_, new Vector3(0, 0, -8f + F(rng) * 16f));
                M(Meshes.RoundedBox(new Vector3(wdt * 0.5f, 0.06f, 0.24f), 0.02f), h, new Vector3(-wdt * 0.15f, 3.6f, -dep * 0.5f + 0.02f), ember);
                M(Meshes.RoundedBox(new Vector3(0.9f, 0.2f, 0.7f), 0.05f), h, new Vector3(wdt * 0.2f, 0.5f, -0.6f), ember);
            }
            // a broken fence around the square
            foreach (var (p, ang) in Around(30, 11.6f, rng, 0.1f, 2f, 14f))
            {
                if (F(rng) < 0.25f) continue;
                float ph = 0.6f + F(rng) * 0.7f;
                M(Meshes.RoundedBox(new Vector3(0.14f, ph, 0.14f), 0.02f), s, p + Vector3.up * ph * 0.5f, char_, new Vector3(F(rng) * 14f - 7f, ang, F(rng) * 14f - 7f));
            }
            // a well in the square's far corner
            var well = Build.Empty("Well", s, new Vector3(-6.5f, 0, 7f));
            M(Meshes.Lathe(new[] { new Vector2(0.75f, 0f), new Vector2(0.75f, 0.8f), new Vector2(0.6f, 0.8f), new Vector2(0.6f, 0.1f) }, 16), well, Vector3.zero, stone);
            for (int k = -1; k <= 1; k += 2) M(Meshes.RoundedBox(new Vector3(0.14f, 2f, 0.14f), 0.02f), well, new Vector3(k * 0.7f, 1f, 0), char_);
            M(Meshes.RoundedBox(new Vector3(1.8f, 0.12f, 0.9f), 0.02f), well, new Vector3(0, 2.05f, 0), roof, new Vector3(0, 0, 9f));
            Mountains(s, new Color(0.2f, 0.15f, 0.15f), 90f, 18, 31);

            PointLight(a.dyn, Quaternion.Euler(0, 40f, 0) * new Vector3(0, 1.2f, 14f), new Color(1f, 0.45f, 0.15f), 3f, 10f);
            Fx.Field(a.dyn, new Vector3(0, 1.5f, 0), new Vector3(34f, 3f, 34f), 26, new Fx.Burst
            {
                life = 5f, lifeJitter = 0.4f, speed = 0.5f, size = 0.035f, sizeJitter = 0.5f, gravity = -0.05f, spread = 0.9f,
                color = new Color(1f, 0.45f, 0.15f) * 2.5f, additive = true, texture = Tex.SoftDot,
            });
            Fx.Field(a.dyn, new Vector3(0, 3f, 12f), new Vector3(30f, 2f, 14f), 5, new Fx.Burst
            {
                life = 10f, lifeJitter = 0.3f, speed = 0.4f, size = 3.5f, sizeJitter = 0.4f, gravity = -0.02f, spread = 0.3f,
                color = new Color(0.22f, 0.2f, 0.2f, 0.16f), texture = Tex.SoftDot,
            });
            Finish(a, AudioReverbPreset.Plain);
            return a;
        }

        // ------------------------------------------------------------------ 4. the Frostbound Abbot: a snowbound shrine on a peak

        static Area SilentPeak()
        {
            var mood = new Mood
            {
                skyTint = new Color(0.6f, 0.68f, 0.8f), ground = new Color(0.7f, 0.72f, 0.76f), atmosphere = 0.8f, skyExposure = 1.35f, sunSize = 0.03f,
                sun = new Color(0.9f, 0.95f, 1f), sunIntensity = 1.3f, sunEuler = new Vector3(35, 160, 0),
                ambientSky = new Color(0.55f, 0.62f, 0.75f), ambientEquator = new Color(0.5f, 0.55f, 0.62f), ambientGround = new Color(0.3f, 0.32f, 0.36f),
                fog = new Color(0.72f, 0.78f, 0.86f), fogStart = 10f, fogEnd = 70f,
                contrast = 10f, saturation = -18f, bloom = 0.7f, bloomThreshold = 1f, vignette = 0.28f, filter = new Color(0.95f, 1f, 1.06f),
            };
            var flag = Mat.Lit(new Color(0.62f, 0.66f, 0.7f), 0.25f, 0f, Surf.Flagstone, 10f);
            var snow = Mat.Lit(new Color(0.86f, 0.89f, 0.93f), 0.35f, 0f, Surf.Ground, 14f);
            var stone = Mat.Lit(new Color(0.42f, 0.44f, 0.48f), 0.2f, 0f, Surf.Stone, 2f);
            var wood = Mat.Lit(new Color(0.25f, 0.17f, 0.12f), 0.3f, 0f, Surf.Wood, 2f);
            var lacquer = Mat.Lit(new Color(0.55f, 0.1f, 0.07f), 0.6f, 0f, Surf.Lacquer);
            var a = Open("Arena_SilentPeak", 10f, mood, Sfx.Room.Courtyard, flag, stone, snow, 3, lacquer, stone);
            var s = a.stat;
            var rng = new System.Random(41);

            // standing stones with snow caps, prayer flags strung between them
            var tops = new List<Vector3>();
            foreach (var (p, ang) in Around(9, 13f, rng, 0.4f, 4f, 24f))
            {
                float h = 3.2f + F(rng) * 1.4f;
                M(Meshes.RoundedBox(new Vector3(1.1f, h, 0.8f), 0.15f, 3), s, p + Vector3.up * (h * 0.5f - 0.1f), stone, new Vector3(0, ang, (F(rng) - 0.5f) * 6f));
                M(Meshes.RoundedBox(new Vector3(1.2f, 0.18f, 0.9f), 0.08f, 3), s, p + Vector3.up * (h - 0.05f), snow, new Vector3(0, ang, 0));
                tops.Add(p + Vector3.up * (h - 0.4f));
            }
            Color[] flags = { new Color(0.2f, 0.35f, 0.75f), new Color(0.9f, 0.9f, 0.88f), new Color(0.75f, 0.15f, 0.12f), new Color(0.2f, 0.55f, 0.3f), new Color(0.9f, 0.75f, 0.2f) };
            for (int i = 0; i + 1 < tops.Count; i++)
            {
                var p0 = tops[i]; var p1 = tops[i + 1];
                for (int k = 1; k < 10; k++)
                {
                    float t = k / 10f;
                    var p = Vector3.Lerp(p0, p1, t) + Vector3.down * Mathf.Sin(t * Mathf.PI) * 0.9f;
                    var dir = p1 - p0; dir.y = 0;
                    M(Meshes.RoundedBox(new Vector3(0.32f, 0.4f, 0.015f), 0.005f), s, p + Vector3.down * 0.2f, TwoSidedCloth(flags[k % flags.Length]),
                        Quaternion.LookRotation(Vector3.Cross(dir, Vector3.up)).eulerAngles + new Vector3(0, 0, (F(rng) - 0.5f) * 10f));
                }
            }
            // a small roofed shrine behind the abbot
            var shrine = Build.Empty("Shrine", s, new Vector3(0, 0, 15f));
            M(Meshes.RoundedBox(new Vector3(4.4f, 0.8f, 3.4f), 0.08f), shrine, new Vector3(0, 0.4f, 0), stone);
            M(Meshes.RoundedBox(new Vector3(2.6f, 2.2f, 2f), 0.05f), shrine, new Vector3(0, 1.9f, 0), wood);
            M(Meshes.RoundedBox(new Vector3(1.2f, 1.4f, 0.05f), 0.02f), shrine, new Vector3(0, 1.8f, -1.02f), lacquer);
            M(Meshes.Lathe(new[] { new Vector2(1f, 0f), new Vector2(0.9f, 0.1f), new Vector2(0.4f, 0.45f), new Vector2(0.001f, 0.55f) }, 4), shrine, new Vector3(0, 3f, 0), snow, new Vector3(0, 45, 0), new Vector3(2.6f, 1.8f, 2.2f));
            StoneLantern(s, new Vector3(-2.8f, 0, 13.2f), 1.1f, stone, Mat.Glow(new Color(1f, 0.7f, 0.4f), 3f));
            StoneLantern(s, new Vector3(2.8f, 0, 13.2f), 1.1f, stone, Mat.Glow(new Color(1f, 0.7f, 0.4f), 3f));
            // snow-laden trees and drifts
            var snowLeaves = Mat.Lit(new Color(0.78f, 0.82f, 0.86f), 0.2f, 0f, Surf.Ground, 3f);
            var bark = Mat.Lit(new Color(0.2f, 0.16f, 0.14f), 0.1f, 0f, Surf.Bark, 2f);
            foreach (var (p, _) in Around(7, 19f, rng, 3f, 12f, 30f)) Tree(s, p, 1f + F(rng) * 0.4f, bark, snowLeaves, rng.Next(1000));
            foreach (var (p, _) in Around(12, 15.5f, rng, 2f, 10f, 18f)) Rock(s, p, new Vector3(1.4f + F(rng) * 2f, 0.4f + F(rng) * 0.6f, 1.2f + F(rng) * 2f), snow, rng);
            Mountains(s, new Color(0.62f, 0.66f, 0.74f), 70f, 20, 41);

            Fx.Field(a.dyn, new Vector3(0, 7f, 0), new Vector3(36f, 1f, 36f), 40, new Fx.Burst
            {
                life = 9f, lifeJitter = 0.3f, speed = 0.2f, size = 0.04f, sizeJitter = 0.5f, gravity = 0.06f, spread = 0.5f,
                color = new Color(1f, 1f, 1f, 0.9f), texture = Tex.SoftDot,
            });
            Fx.Field(a.dyn, new Vector3(0, 0.4f, 0), new Vector3(30f, 0.8f, 30f), 3, new Fx.Burst
            {
                life = 10f, lifeJitter = 0.3f, speed = 0.3f, size = 4f, sizeJitter = 0.4f, spread = 0.3f,
                color = new Color(0.9f, 0.94f, 1f, 0.12f), texture = Tex.SoftDot,
            });
            Finish(a, AudioReverbPreset.Mountains);
            return a;
        }

        static readonly Dictionary<Color, Material> clothCache = new Dictionary<Color, Material>();
        static Material TwoSidedCloth(Color c)
        {
            if (clothCache.TryGetValue(c, out var m) && m != null) return m;
            m = Mat.Cloth(c);
            m.SetFloat("_Cull", 0f);
            return clothCache[c] = m;
        }

        // ------------------------------------------------------------------ 5. the Iron Maw: a forge sunk among lava channels

        static Area SunkenForge()
        {
            var mood = new Mood
            {
                skyTint = new Color(0.35f, 0.12f, 0.08f), ground = new Color(0.05f, 0.02f, 0.02f), atmosphere = 1.8f, skyExposure = 0.35f, sunSize = 0.02f,
                sun = new Color(1f, 0.42f, 0.22f), sunIntensity = 0.85f, sunEuler = new Vector3(22, 40, 0),
                ambientSky = new Color(0.18f, 0.08f, 0.07f), ambientEquator = new Color(0.3f, 0.12f, 0.07f), ambientGround = new Color(0.05f, 0.02f, 0.02f),
                fog = new Color(0.16f, 0.06f, 0.04f), fogStart = 10f, fogEnd = 60f,
                contrast = 18f, saturation = 4f, bloom = 1.3f, bloomThreshold = 0.85f, vignette = 0.4f, filter = new Color(1.05f, 0.9f, 0.82f), bloomTint = new Color(1f, 0.7f, 0.5f),
            };
            var iron = Mat.Lit(new Color(0.16f, 0.15f, 0.15f), 0.45f, 0.7f, Surf.Metal, 6f);
            var rock = Mat.Lit(new Color(0.12f, 0.1f, 0.1f), 0.2f, 0f, Surf.Stone, 2f);
            var brick = Mat.Lit(new Color(0.3f, 0.14f, 0.1f), 0.15f, 0f, Surf.Stone, 3f);
            var dark = Mat.Lit(new Color(0.07f, 0.07f, 0.075f), 0.5f, 0.8f, Surf.Metal, 2f);
            var lava = Mat.Glow(new Color(1f, 0.32f, 0.06f), 2.2f);
            var a = Open("Arena_SunkenForge", 10.5f, mood, Sfx.Room.Hall, iron, null, Mat.Lit(new Color(0.08f, 0.06f, 0.06f), 0.1f, 0f, Surf.Ground, 14f), 4, dark, rock);
            var s = a.stat;
            var rng = new System.Random(51);

            // a glowing channel of molten metal around the floor, and pools beyond
            M(Meshes.Torus(12f, 0.35f, 64, 8), s, new Vector3(0, -0.12f, 0), lava, default, new Vector3(1f, 0.3f, 1f));
            M(Meshes.Torus(12.6f, 0.3f, 64, 8), s, new Vector3(0, 0f, 0), rock, default, new Vector3(1f, 0.6f, 1f));
            foreach (var (p, _) in Around(7, 18f, rng, 3f, 14f, 25f)) M(Disc(1.8f + F(rng) * 1.6f), s, p + Vector3.down * 0.15f, lava, default, new Vector3(1f, 1f, 0.6f + F(rng) * 0.5f));
            foreach (var (p, _) in Around(14, 15f, rng, 3f, 10f, 16f)) Rock(s, p, new Vector3(1.6f + F(rng) * 2.5f, 1f + F(rng) * 2.5f, 1.6f + F(rng) * 2.5f), rock, rng);

            // kilns behind the Maw, glowing at the mouth
            for (int k = -1; k <= 1; k += 2)
            {
                var kiln = Build.Empty("Kiln", s, new Vector3(k * 6.5f, 0, 15.5f));
                M(Meshes.Lathe(new[] { new Vector2(2.2f, 0f), new Vector2(2.1f, 3f), new Vector2(1.4f, 5f), new Vector2(0.8f, 7.5f), new Vector2(0.8f, 11f) }, 12), kiln, Vector3.zero, brick);
                M(Meshes.RoundedBox(new Vector3(1.4f, 1.2f, 0.4f), 0.08f), kiln, new Vector3(0, 1.1f, -2f), lava);
                M(Meshes.Torus(0.85f, 0.12f, 16, 6), kiln, new Vector3(0, 11f, 0), dark);
                PointLight(a.dyn, new Vector3(k * 6.5f, 1.4f, 13.2f), new Color(1f, 0.45f, 0.15f), 3.2f, 10f);
            }
            // an iron gantry between them with hanging chains
            M(Meshes.RoundedBox(new Vector3(13f, 0.5f, 0.6f), 0.05f), s, new Vector3(0, 7.2f, 15.5f), dark);
            for (int c = -2; c <= 2; c += 2)
                for (int l = 0; l < 9; l++)
                    M(Meshes.Torus(0.12f, 0.03f, 12, 5), s, new Vector3(c * 1.6f, 6.85f - l * 0.21f, 15.5f), dark, new Vector3(0, l % 2 == 0 ? 0 : 90, 90));
            // anvils and quench tubs around the floor
            foreach (var (p, ang) in Around(5, 13.6f, rng, 0.3f, 10f, 40f))
            {
                var anv = Build.Empty("Anvil", s, p, new Vector3(0, ang + 90f, 0));
                M(Meshes.RoundedBox(new Vector3(0.7f, 0.6f, 0.7f), 0.05f), anv, new Vector3(0, 0.3f, 0), rock);
                M(Meshes.RoundedBox(new Vector3(0.4f, 0.4f, 0.35f), 0.04f), anv, new Vector3(0, 0.8f, 0), dark);
                M(Meshes.RoundedBox(new Vector3(1.3f, 0.25f, 0.45f), 0.05f), anv, new Vector3(0.1f, 1.1f, 0), dark);
                M(Meshes.Lathe(new[] { new Vector2(0.2f, 0f), new Vector2(0.001f, 0.45f) }, 8), anv, new Vector3(-0.75f, 1.1f, 0), dark, new Vector3(0, 0, 90));
            }
            Mountains(s, new Color(0.08f, 0.05f, 0.05f), 80f, 18, 51);

            Fx.Field(a.dyn, new Vector3(0, 1f, 0), new Vector3(30f, 2f, 30f), 36, new Fx.Burst
            {
                life = 4.5f, lifeJitter = 0.5f, speed = 0.8f, size = 0.04f, sizeJitter = 0.5f, gravity = -0.12f, spread = 1f,
                color = new Color(1f, 0.4f, 0.1f) * 2.6f, additive = true, texture = Tex.SoftDot,
            });
            Fx.Field(a.dyn, new Vector3(0, 4f, 14f), new Vector3(20f, 3f, 6f), 4, new Fx.Burst
            {
                life = 9f, lifeJitter = 0.3f, speed = 0.5f, size = 4f, sizeJitter = 0.4f, gravity = -0.03f, spread = 0.3f,
                color = new Color(0.12f, 0.08f, 0.07f, 0.2f), texture = Tex.SoftDot,
            });
            Finish(a, AudioReverbPreset.Cave);
            return a;
        }

        // ------------------------------------------------------------------ 6. the Vermilion Widow: a maple garden in autumn

        static Area MapleGarden()
        {
            var mood = new Mood
            {
                skyTint = new Color(0.6f, 0.5f, 0.45f), ground = new Color(0.3f, 0.2f, 0.14f), atmosphere = 1.3f, skyExposure = 1.2f, sunSize = 0.04f,
                sun = new Color(1f, 0.68f, 0.42f), sunIntensity = 1.9f, sunEuler = new Vector3(14, 120, 0),
                ambientSky = new Color(0.45f, 0.4f, 0.42f), ambientEquator = new Color(0.55f, 0.38f, 0.26f), ambientGround = new Color(0.1f, 0.07f, 0.05f),
                fog = new Color(0.66f, 0.48f, 0.38f), fogStart = 18f, fogEnd = 90f,
                contrast = 14f, saturation = 8f, bloom = 0.9f, bloomThreshold = 0.95f, vignette = 0.3f, filter = new Color(1f, 0.96f, 0.9f),
            };
            var gravel = Mat.Lit(new Color(0.6f, 0.56f, 0.48f), 0.05f, 0f, Surf.Ground, 16f);
            var stone = Mat.Lit(new Color(0.4f, 0.38f, 0.35f), 0.15f, 0f, Surf.Stone, 2f);
            var moss = Mat.Lit(new Color(0.22f, 0.26f, 0.14f), 0.05f, 0f, Surf.Ground, 12f);
            var wood = Mat.Lit(new Color(0.3f, 0.2f, 0.13f), 0.3f, 0f, Surf.Wood, 2f);
            var lacquer = Mat.Lit(new Color(0.6f, 0.08f, 0.05f), 0.6f, 0f, Surf.Lacquer);
            var roof = Mat.Lit(new Color(0.12f, 0.12f, 0.14f), 0.35f, 0.2f, Surf.Planks, 4f);
            var a = Open("Arena_MapleGarden", 10f, mood, Sfx.Room.Courtyard, gravel, stone, moss, 5, lacquer, roof);
            var s = a.stat;
            var rng = new System.Random(61);

            // raked rings in the gravel and stepping stones
            for (int k = 1; k <= 3; k++) M(Meshes.Torus(k * 3f, 0.04f, 64, 4), s, new Vector3(0, 0.005f, 0), stone, default, new Vector3(1f, 0.3f, 1f));
            // red and orange maples all around
            var bark = Mat.Lit(new Color(0.2f, 0.14f, 0.12f), 0.1f, 0f, Surf.Bark, 2f);
            Material[] leaves =
            {
                Mat.Lit(new Color(0.78f, 0.12f, 0.06f), 0.1f, 0f, Surf.Cloth, 2f), Mat.Lit(new Color(0.9f, 0.38f, 0.08f), 0.1f, 0f, Surf.Cloth, 2f),
                Mat.Lit(new Color(0.62f, 0.06f, 0.08f), 0.1f, 0f, Surf.Cloth, 2f),
            };
            int t = 0;
            foreach (var (p, _) in Around(11, 15f, rng, 2.5f, 10f, 22f)) Tree(s, p, 1.1f + F(rng) * 0.4f, bark, leaves[t++ % 3], rng.Next(1000));
            foreach (var (p, _) in Around(6, 22f, rng, 2f, 12f, 30f)) Tree(s, p, 1.4f, bark, leaves[t++ % 3], rng.Next(1000));
            // a pavilion behind the Widow
            var pav = Build.Empty("Pavilion", s, new Vector3(0, 0, 16f));
            M(Meshes.RoundedBox(new Vector3(8f, 0.6f, 5f), 0.05f), pav, new Vector3(0, 0.3f, 0), wood);
            for (int x = -1; x <= 1; x += 2)
                for (int z = -1; z <= 1; z += 2)
                    M(Meshes.Lathe(new[] { new Vector2(0.16f, 0f), new Vector2(0.14f, 3.4f) }, 10), pav, new Vector3(x * 3.6f, 0.6f, z * 2.1f), lacquer);
            M(Meshes.Lathe(new[] { new Vector2(1f, 0f), new Vector2(0.88f, 0.12f), new Vector2(0.45f, 0.5f), new Vector2(0.001f, 0.62f) }, 4), pav, new Vector3(0, 3.9f, 0), roof, new Vector3(0, 45, 0), new Vector3(7.4f, 2.4f, 5f));
            var glow = Mat.Glow(new Color(1f, 0.62f, 0.3f), 3f);
            foreach (var p in new[] { new Vector3(-7f, 0, 9f), new Vector3(7f, 0, 9f), new Vector3(-9f, 0, -3f), new Vector3(9f, 0, -3f) })
                StoneLantern(s, p, 1f, stone, glow);
            foreach (var (p, _) in Around(10, 12.8f, rng, 0.6f, 8f, 20f)) Rock(s, p, new Vector3(0.8f + F(rng), 0.35f + F(rng) * 0.4f, 0.7f + F(rng)), stone, rng);
            Mountains(s, new Color(0.3f, 0.22f, 0.24f), 90f, 20, 61);

            Fx.Field(a.dyn, new Vector3(0, 5f, 0), new Vector3(34f, 3f, 34f), 18, new Fx.Burst
            {
                life = 8f, lifeJitter = 0.3f, speed = 0.3f, size = 0.08f, sizeJitter = 0.4f, gravity = 0.02f, spread = 0.7f,
                color = new Color(0.95f, 0.32f, 0.1f, 0.95f), texture = Tex.Petal,
            });
            Finish(a, AudioReverbPreset.Forest);
            return a;
        }

        // ------------------------------------------------------------------ 7. the Bamboo Shade: a bamboo grove at night

        static Area SwayingGrove()
        {
            var mood = new Mood
            {
                skyTint = new Color(0.2f, 0.3f, 0.35f), ground = new Color(0.02f, 0.03f, 0.03f), atmosphere = 0.5f, skyExposure = 0.35f, sunSize = 0.04f, reflections = 0.4f,
                sun = new Color(0.6f, 0.75f, 0.9f), sunIntensity = 0.9f, sunEuler = new Vector3(32, 200, 0),
                ambientSky = new Color(0.12f, 0.18f, 0.2f), ambientEquator = new Color(0.08f, 0.12f, 0.1f), ambientGround = new Color(0.02f, 0.03f, 0.02f),
                fog = new Color(0.05f, 0.09f, 0.08f), fogStart = 8f, fogEnd = 45f,
                contrast = 18f, saturation = -6f, bloom = 1.2f, bloomThreshold = 0.8f, vignette = 0.42f, filter = new Color(0.9f, 1.02f, 1f),
            };
            var earth = Mat.Lit(new Color(0.16f, 0.2f, 0.13f), 0.1f, 0f, Surf.Ground, 12f);
            var stone = Mat.Lit(new Color(0.3f, 0.32f, 0.3f), 0.2f, 0f, Surf.Stone, 2f);
            var bamboo = Mat.Lit(new Color(0.32f, 0.42f, 0.18f), 0.45f, 0f, Surf.Wood, 1f);
            var bamboo2 = Mat.Lit(new Color(0.42f, 0.44f, 0.2f), 0.45f, 0f, Surf.Wood, 1f);
            var leafMat = Mat.Lit(new Color(0.1f, 0.2f, 0.08f), 0.2f, 0f, Surf.Cloth, 2f);
            var black = Mat.Lit(new Color(0.05f, 0.05f, 0.06f), 0.4f, 0f, Surf.Lacquer);
            var a = Open("Arena_SwayingGrove", 9.5f, mood, Sfx.Room.Pond, earth, stone, Mat.Lit(new Color(0.1f, 0.12f, 0.08f), 0.05f, 0f, Surf.Ground, 14f), 6, black, stone);
            var s = a.stat;
            var rng = new System.Random(71);

            // the grove: thin jointed stalks, denser further out
            for (int i = 0; i < 150; i++)
            {
                float ang = F(rng) * 360f;
                float d = 11.5f + Mathf.Pow(F(rng), 0.7f) * 14f;
                if (Mathf.Abs(Mathf.DeltaAngle(ang, 180f)) < 10f && d < 16f) continue; // the path in
                var p = Quaternion.Euler(0, ang, 0) * Vector3.forward * d;
                float h = 7f + F(rng) * 6f, r = 0.05f + F(rng) * 0.05f;
                int joints = (int)(h / 1.1f);
                var prof = new List<Vector2> { new Vector2(r * 1.1f, -0.2f) };
                for (int j = 1; j <= joints; j++)
                {
                    float y = j * h / joints;
                    prof.Add(new Vector2(r, y - 0.05f));
                    prof.Add(new Vector2(r * 1.18f, y));
                    prof.Add(new Vector2(r, y + 0.05f));
                }
                prof.Add(new Vector2(0.001f, h + 0.1f));
                var stalk = M(Meshes.Lathe(prof.ToArray(), 7), s, p, i % 3 == 0 ? bamboo2 : bamboo, new Vector3((F(rng) - 0.5f) * 8f, F(rng) * 360f, (F(rng) - 0.5f) * 8f));
                if (i % 3 == 0)
                    Build.Prim(PrimitiveType.Sphere, stalk.transform, new Vector3(0.3f, h - 0.6f, 0), new Vector3(1.6f, 0.5f, 1.2f), leafMat);
            }
            // a stone path in, a small stone basin and two lanterns
            for (int k = 0; k < 6; k++) M(Meshes.RoundedBox(new Vector3(1f, 0.12f, 0.7f), 0.08f, 3), s, new Vector3((F(rng) - 0.5f) * 0.4f, 0.02f, -10f - k * 1.2f), stone, new Vector3(0, (F(rng) - 0.5f) * 20f, 0));
            var basin = Build.Empty("Basin", s, new Vector3(5.5f, 0, 8.5f));
            M(Meshes.Lathe(new[] { new Vector2(0.55f, 0f), new Vector2(0.6f, 0.5f), new Vector2(0.45f, 0.55f), new Vector2(0.4f, 0.4f) }, 12), basin, Vector3.zero, stone);
            M(Meshes.Lathe(new[] { new Vector2(0.06f, 0f), new Vector2(0.06f, 1.3f) }, 8), basin, new Vector3(0.7f, 0, 0), bamboo, new Vector3(0, 0, 70));
            var glow = Mat.Glow(new Color(0.75f, 0.85f, 1f), 3f);
            StoneLantern(s, new Vector3(-3f, 0, -10f), 1f, stone, glow);
            StoneLantern(s, new Vector3(3f, 0, -10f), 1f, stone, glow);
            Mountains(s, new Color(0.03f, 0.05f, 0.05f), 80f, 16, 71);

            Fx.Field(a.dyn, new Vector3(0, 1.4f, 0), new Vector3(30f, 2.4f, 30f), 14, new Fx.Burst
            {
                life = 6f, lifeJitter = 0.4f, speed = 0.2f, size = 0.05f, sizeJitter = 0.5f, spread = 0.7f,
                color = new Color(0.7f, 1f, 0.45f) * 2.2f, additive = true, texture = Tex.SoftDot,
            });
            Fx.Field(a.dyn, new Vector3(0, 0.3f, 0), new Vector3(34f, 0.6f, 34f), 5, new Fx.Burst
            {
                life = 12f, lifeJitter = 0.3f, speed = 0.1f, size = 4.5f, sizeJitter = 0.4f, spread = 0.15f,
                color = new Color(0.5f, 0.65f, 0.6f, 0.1f), texture = Tex.SoftDot,
            });
            Finish(a, AudioReverbPreset.Forest);
            return a;
        }

        // ------------------------------------------------------------------ 8. the Storm Herald: a cliff-top stone circle in a storm

        static Area StormCliff()
        {
            var mood = new Mood
            {
                skyTint = new Color(0.3f, 0.33f, 0.4f), ground = new Color(0.12f, 0.13f, 0.15f), atmosphere = 1f, skyExposure = 0.55f, sunSize = 0.02f,
                sun = new Color(0.7f, 0.75f, 0.85f), sunIntensity = 0.9f, sunEuler = new Vector3(40, 60, 0),
                ambientSky = new Color(0.3f, 0.33f, 0.4f), ambientEquator = new Color(0.22f, 0.24f, 0.28f), ambientGround = new Color(0.06f, 0.06f, 0.07f),
                fog = new Color(0.25f, 0.27f, 0.32f), fogStart = 10f, fogEnd = 60f,
                contrast = 16f, saturation = -25f, bloom = 0.8f, bloomThreshold = 0.9f, vignette = 0.4f, filter = new Color(0.92f, 0.97f, 1.05f),
            };
            var wet = Mat.Lit(new Color(0.25f, 0.25f, 0.27f), 0.6f, 0f, Surf.Stone, 6f);
            var rock = Mat.Lit(new Color(0.22f, 0.22f, 0.24f), 0.35f, 0f, Surf.Stone, 2f);
            var grass = Mat.Lit(new Color(0.16f, 0.2f, 0.14f), 0.2f, 0f, Surf.Ground, 12f);
            var a = Open("Arena_StormCliff", 10f, mood, Sfx.Room.Courtyard, wet, rock, null, 7, rock, Mat.Lit(new Color(0.08f, 0.08f, 0.09f), 0.4f));
            var s = a.stat;
            var rng = new System.Random(81);

            // the plateau, falling away to nothing on every side
            M(Meshes.Lathe(new[] { new Vector2(15f, -0.25f), new Vector2(14.5f, -3f), new Vector2(12f, -9f), new Vector2(7f, -16f), new Vector2(2f, -22f) }, 18), s, Vector3.zero, rock);
            M(Disc(15f, 0.2f), s, new Vector3(0, -0.4f, 0), grass);
            // standing stones, a few fallen, and a broken arch behind the Herald
            foreach (var (p, ang) in Around(10, 13f, rng, 0.3f, 5f, 22f))
            {
                if (F(rng) < 0.25f)
                    M(Meshes.RoundedBox(new Vector3(1f, 0.8f, 3.6f), 0.2f, 3), s, p + Vector3.up * 0.3f, rock, new Vector3(4f, ang + 70f, 0));
                else
                {
                    float h = 3.6f + F(rng) * 2f;
                    M(Meshes.RoundedBox(new Vector3(1.2f, h, 0.8f), 0.25f, 3), s, p + Vector3.up * (h * 0.5f - 0.2f), rock, new Vector3((F(rng) - 0.5f) * 8f, ang, (F(rng) - 0.5f) * 8f));
                }
            }
            for (int k = -1; k <= 1; k += 2) M(Meshes.RoundedBox(new Vector3(1.4f, 6f, 1.2f), 0.25f, 3), s, new Vector3(k * 2.6f, 2.9f, 15.5f), rock);
            M(Meshes.RoundedBox(new Vector3(4f, 1f, 1.3f), 0.25f, 3), s, new Vector3(-1.2f, 6.3f, 15.5f), rock, new Vector3(0, 0, -12f));
            // tattered banners whipping in the wind
            var banner = TwoSidedCloth(new Color(0.18f, 0.2f, 0.28f));
            for (int k = -1; k <= 1; k += 2)
            {
                var pole = Build.Empty("Banner", a.dyn, new Vector3(k * 7f, 0, 10f));
                M(Meshes.Lathe(new[] { new Vector2(0.07f, 0f), new Vector2(0.05f, 6f) }, 8), pole, Vector3.zero, rock);
                var rb = Ribbon.Create(pole, new Vector3(0, 5.8f, 0.05f), banner, 12, 0.3f, 1.0f);
                rb.transform.SetParent(a.dyn, false);
                rb.taper = 0.6f; rb.gravity = 3f;
                rb.wind = new Vector3(4f, 0.5f, -3f);
            }
            // distant peaks far below the plateau
            var below = Build.Empty("Below", s, new Vector3(0, -26f, 0));
            Mountains(below, new Color(0.18f, 0.2f, 0.24f), 90f, 18, 81);

            // rain: the box emits along its +Z, so tip it to point down (slightly slanted by the wind)
            var rain = Fx.Field(a.dyn, new Vector3(0, 9f, 0), new Vector3(30f, 30f, 1f), 260, new Fx.Burst
            {
                life = 1.4f, lifeJitter = 0.2f, speed = 9f, speedJitter = 0.2f, size = 0.02f, gravity = 1f, spread = 0.05f, stretch = 0.04f,
                color = new Color(0.55f, 0.6f, 0.7f, 0.5f), additive = true, texture = Tex.Streak,
            });
            rain.transform.rotation = Quaternion.Euler(78f, 30f, 0f);
            Fx.Field(a.dyn, new Vector3(0, 1.5f, 0), new Vector3(36f, 3f, 36f), 4, new Fx.Burst
            {
                life = 8f, lifeJitter = 0.3f, speed = 1.2f, size = 4f, sizeJitter = 0.4f, spread = 0.6f,
                color = new Color(0.45f, 0.48f, 0.55f, 0.12f), texture = Tex.SoftDot,
            });
            a.root.gameObject.AddComponent<Storm>();
            Finish(a, AudioReverbPreset.Mountains);
            return a;
        }

        /// <summary>Distant lightning: a brief cold flash of the sky light and a late roll of thunder.</summary>
        class Storm : MonoBehaviour
        {
            Light flash;
            float next = 4f, t = -1f;

            void Start()
            {
                flash = new GameObject("Lightning").AddComponent<Light>();
                flash.transform.SetParent(transform, false);
                flash.type = LightType.Directional;
                flash.shadows = LightShadows.None;
                flash.color = new Color(0.75f, 0.82f, 1f);
                flash.intensity = 0f;
                flash.enabled = false;
                flash.transform.rotation = Quaternion.Euler(60, Random.Range(0f, 360f), 0);
            }

            void Update()
            {
                next -= Time.deltaTime;
                if (next <= 0f)
                {
                    next = Random.Range(6f, 12f);
                    t = 0f;
                    flash.enabled = true;
                    flash.transform.rotation = Quaternion.Euler(Random.Range(35f, 70f), Random.Range(0f, 360f), 0);
                    StartCoroutine(Thunder(Random.Range(0.6f, 1.6f), flash.transform.forward * -60f));
                }
                if (t < 0f) return;
                t += Time.deltaTime;
                // two quick pulses, then fade
                float i = t < 0.08f ? 1.3f : t < 0.16f ? 0.3f : t < 0.24f ? 1f : Mathf.Max(0f, 1f - (t - 0.24f) / 0.4f) * 0.8f;
                flash.intensity = i;
                if (t > 0.7f) { t = -1f; flash.enabled = false; }
            }

            System.Collections.IEnumerator Thunder(float delay, Vector3 at)
            {
                yield return new WaitForSeconds(delay);
                Sfx.DeathRumble(at);
            }
        }

        // ------------------------------------------------------------------ 9. the Jade Sentinel: a terrace below a great stair

        static Area EmeraldStair()
        {
            var mood = new Mood
            {
                skyTint = new Color(0.45f, 0.55f, 0.5f), ground = new Color(0.15f, 0.2f, 0.16f), atmosphere = 1.1f, skyExposure = 1f, sunSize = 0.035f,
                sun = new Color(1f, 0.92f, 0.75f), sunIntensity = 1.6f, sunEuler = new Vector3(40, 150, 0),
                ambientSky = new Color(0.38f, 0.48f, 0.44f), ambientEquator = new Color(0.3f, 0.36f, 0.3f), ambientGround = new Color(0.06f, 0.08f, 0.06f),
                fog = new Color(0.4f, 0.52f, 0.46f), fogStart = 16f, fogEnd = 85f,
                contrast = 12f, saturation = 0f, bloom = 0.8f, bloomThreshold = 1f, vignette = 0.3f, filter = new Color(0.96f, 1.03f, 0.98f),
            };
            var jadeFloor = Mat.Lit(new Color(0.18f, 0.32f, 0.26f), 0.7f, 0f, Surf.Flagstone, 10f);
            var jade = Mat.Lit(new Color(0.08f, 0.38f, 0.26f), 0.85f, 0f, Surf.Lacquer, 1f);
            var gold = Mat.Lit(new Color(0.78f, 0.6f, 0.26f), 0.7f, 0.95f, Surf.Bronze, 1f);
            var stone = Mat.Lit(new Color(0.5f, 0.52f, 0.48f), 0.2f, 0f, Surf.Stone, 2f);
            var glow = Mat.Glow(new Color(0.4f, 1f, 0.7f), 2.5f);
            var a = Open("Arena_EmeraldStair", 10f, mood, Sfx.Room.Courtyard, jadeFloor, gold, Mat.Lit(new Color(0.2f, 0.26f, 0.16f), 0.05f, 0f, Surf.Ground, 14f), 8, jade, gold);
            var s = a.stat;
            var rng = new System.Random(91);

            M(Meshes.Torus(6f, 0.06f, 64, 4), s, new Vector3(0, 0.005f, 0), gold, default, new Vector3(1f, 0.3f, 1f));
            // jade columns with gold capitals, each holding a glowing orb
            foreach (var (p, _) in Around(10, 12.6f, rng, 0f, 0f, 22f))
            {
                M(Meshes.Lathe(new[] { new Vector2(0.7f, 0f), new Vector2(0.7f, 0.4f), new Vector2(0.5f, 0.5f), new Vector2(0.45f, 4.6f), new Vector2(0.62f, 4.8f), new Vector2(0.62f, 5.1f), new Vector2(0.001f, 5.1f) }, 16), s, p, jade);
                M(Meshes.Torus(0.55f, 0.08f, 20, 6), s, p + Vector3.up * 4.85f, gold);
                Build.Prim(PrimitiveType.Sphere, s, p + Vector3.up * 5.4f, Vector3.one * 0.5f, glow);
            }
            // the great stair rising behind the Sentinel to a jade gate
            for (int k = 0; k < 10; k++)
                M(Meshes.RoundedBox(new Vector3(10f - k * 0.3f, 0.4f, 1.1f), 0.04f), s, new Vector3(0, 0.2f + k * 0.4f, 13.5f + k * 1f), stone);
            M(Meshes.RoundedBox(new Vector3(9f, 0.4f, 6f), 0.04f), s, new Vector3(0, 4f, 25.5f), stone);
            Torii(s, new Vector3(0, 4.2f, 25f), 5f, 6f, jade, gold);
            for (int k = -1; k <= 1; k += 2)
            {
                // guardian statues flanking the stair: abstract crouching beasts in stone
                var st = Build.Empty("Statue", s, new Vector3(k * 6.2f, 0, 12.2f), new Vector3(0, 180f - k * 10f, 0));
                M(Meshes.RoundedBox(new Vector3(1.4f, 1f, 1.4f), 0.08f), st, new Vector3(0, 0.5f, 0), stone);
                M(Meshes.RoundedBox(new Vector3(1f, 1.1f, 1.3f), 0.35f, 3), st, new Vector3(0, 1.55f, 0), jade);
                M(Meshes.RoundedBox(new Vector3(0.8f, 0.7f, 0.8f), 0.3f, 3), st, new Vector3(0, 2.3f, -0.35f), jade);
                M(Meshes.RoundedBox(new Vector3(0.5f, 0.12f, 0.1f), 0.03f), st, new Vector3(0, 2.35f, -0.76f), glow);
            }
            var bark = Mat.Lit(new Color(0.2f, 0.16f, 0.13f), 0.1f, 0f, Surf.Bark, 2f);
            var leaves = Mat.Lit(new Color(0.16f, 0.3f, 0.14f), 0.1f, 0f, Surf.Cloth, 2f);
            foreach (var (p, _) in Around(8, 18f, rng, 3f, 12f, 30f)) if (p.z < 10f) Tree(s, p, 1.2f + F(rng) * 0.4f, bark, leaves, rng.Next(1000));
            Mountains(s, new Color(0.24f, 0.32f, 0.3f), 90f, 20, 91);

            Fx.Field(a.dyn, new Vector3(0, 2.5f, 0), new Vector3(30f, 4f, 30f), 12, new Fx.Burst
            {
                life = 7f, lifeJitter = 0.4f, speed = 0.2f, size = 0.05f, sizeJitter = 0.5f, gravity = -0.02f, spread = 0.6f,
                color = new Color(0.45f, 1f, 0.7f) * 2f, additive = true, texture = Tex.SoftDot,
            });
            Finish(a, AudioReverbPreset.Stoneroom);
            return a;
        }

        // ------------------------------------------------------------------ 10. the Hollow Shogun: an empty throne under a black sun

        static Area BlackSunThrone()
        {
            var mood = new Mood
            {
                skyTint = new Color(0.25f, 0.12f, 0.35f), ground = new Color(0.04f, 0.02f, 0.05f), atmosphere = 1.4f, skyExposure = 0.45f, sunSize = 0.06f,
                sun = new Color(0.7f, 0.45f, 1f), sunIntensity = 0.9f, sunEuler = new Vector3(18, 180, 0),
                ambientSky = new Color(0.2f, 0.12f, 0.28f), ambientEquator = new Color(0.16f, 0.08f, 0.2f), ambientGround = new Color(0.04f, 0.02f, 0.05f),
                fog = new Color(0.12f, 0.06f, 0.16f), fogStart = 12f, fogEnd = 85f,
                contrast = 20f, saturation = -10f, bloom = 1.3f, bloomThreshold = 0.8f, vignette = 0.45f, filter = new Color(0.95f, 0.88f, 1.05f), bloomTint = new Color(0.85f, 0.6f, 1f),
            };
            var floor = Mat.Lit(new Color(0.06f, 0.055f, 0.07f), 0.8f, 0f, Surf.Flagstone, 9f);
            var black = Mat.Lit(new Color(0.05f, 0.045f, 0.06f), 0.6f, 0.2f, Surf.Stone, 2f);
            var gold = Mat.Lit(new Color(0.55f, 0.42f, 0.6f), 0.7f, 0.95f, Surf.Bronze, 1f);
            var lacquer = Mat.Lit(new Color(0.08f, 0.04f, 0.1f), 0.7f, 0f, Surf.Lacquer);
            var glow = Mat.Glow(new Color(0.6f, 0.2f, 1f), 1.8f);
            var a = Open("Arena_BlackSunThrone", 10.5f, mood, Sfx.Room.Hall, floor, black, Mat.Lit(new Color(0.06f, 0.05f, 0.07f), 0.1f, 0f, Surf.Ground, 14f), 9, lacquer, black);
            var s = a.stat;
            var rng = new System.Random(101);

            M(Meshes.Torus(6f, 0.05f, 64, 4), s, new Vector3(0, 0.005f, 0), glow, default, new Vector3(1f, 0.3f, 1f));
            M(Meshes.Torus(11.2f, 0.06f, 64, 4), s, new Vector3(0, 0.005f, 0), glow, default, new Vector3(1f, 0.3f, 1f));
            // broken black pillars with glowing cracks
            foreach (var (p, ang) in Around(8, 13.4f, rng, 0.2f, 0f, 24f))
            {
                float h = F(rng) < 0.4f ? 2.5f + F(rng) * 2f : 7f;
                M(Meshes.Lathe(new[] { new Vector2(0.8f, 0f), new Vector2(0.8f, 0.5f), new Vector2(0.55f, 0.6f), new Vector2(0.5f, h - 0.3f), new Vector2(0.65f, h - 0.1f), new Vector2(0.001f, h) }, 10), s, p, black);
                M(Meshes.RoundedBox(new Vector3(0.06f, h * 0.6f, 0.04f), 0.01f), s, p + Quaternion.Euler(0, ang + 180f, 0) * Vector3.forward * 0.52f + Vector3.up * h * 0.45f, glow, new Vector3(0, ang, 6f));
            }
            // the dais and the empty throne
            var dais = Build.Empty("Dais", s, new Vector3(0, 0, 15f));
            for (int k = 0; k < 4; k++) M(Meshes.RoundedBox(new Vector3(9f - k * 1.2f, 0.35f, 6f - k * 0.8f), 0.04f), dais, new Vector3(0, 0.175f + k * 0.35f, k * 0.3f), black);
            var throne = Build.Empty("Throne", dais, new Vector3(0, 1.4f, 1.2f));
            M(Meshes.RoundedBox(new Vector3(1.6f, 0.6f, 1.2f), 0.06f), throne, new Vector3(0, 0.3f, 0), lacquer);
            M(Meshes.RoundedBox(new Vector3(1.7f, 3.2f, 0.3f), 0.06f), throne, new Vector3(0, 1.6f, 0.55f), lacquer);
            for (int k = -1; k <= 1; k += 2)
            {
                M(Meshes.RoundedBox(new Vector3(0.25f, 1f, 1.2f), 0.05f), throne, new Vector3(k * 0.9f, 0.6f, 0), gold);
                M(Meshes.Limb(1.2f, 0.06f, 0.02f), throne, new Vector3(k * 0.7f, 3.1f, 0.55f), gold, new Vector3(-70, k * 25f, 0));
            }
            M(Meshes.Lathe(new[] { new Vector2(0.001f, 0f), new Vector2(0.3f, 0f), new Vector2(0.3f, 0.03f), new Vector2(0.001f, 0.03f) }, 24), throne, new Vector3(0, 2.6f, 0.38f), glow, new Vector3(90, 0, 0));
            // braziers of violet flame
            for (int k = -1; k <= 1; k += 2)
            {
                var bp = new Vector3(k * 5.5f, 0, 12f);
                M(Meshes.Lathe(new[] { new Vector2(0.4f, 0f), new Vector2(0.18f, 0.3f), new Vector2(0.15f, 1.3f), new Vector2(0.6f, 1.5f), new Vector2(0.7f, 1.8f), new Vector2(0.5f, 1.75f) }, 14), s, bp, gold);
                M(Disc(0.55f, 0.05f), s, bp + Vector3.up * 1.7f, glow);
                Fx.Field(a.dyn, bp + Vector3.up * 1.9f, new Vector3(0.6f, 0.2f, 0.6f), 22, new Fx.Burst
                {
                    life = 1.1f, lifeJitter = 0.4f, speed = 1.2f, size = 0.35f, sizeJitter = 0.4f, gravity = -0.2f, spread = 0.4f,
                    color = new Color(0.6f, 0.25f, 1f) * 1.6f, additive = true, texture = Tex.SoftDot,
                });
                PointLight(a.dyn, bp + Vector3.up * 2.2f, new Color(0.65f, 0.3f, 1f), 3f, 9f);
            }
            // banners behind the dais
            var banner = TwoSidedCloth(new Color(0.22f, 0.07f, 0.3f));
            for (int k = -3; k <= 3; k += 2)
            {
                var pole = Build.Empty("Banner", a.dyn, new Vector3(k * 2.4f, 0, 19.5f));
                M(Meshes.Lathe(new[] { new Vector2(0.07f, 0f), new Vector2(0.05f, 7f) }, 8), pole, Vector3.zero, black);
                var rb = Ribbon.Create(pole, new Vector3(0, 6.8f, 0.05f), banner, 12, 0.32f, 1.1f);
                rb.transform.SetParent(a.dyn, false);
                rb.taper = 0.9f; rb.gravity = 5f;
                rb.wind = new Vector3(0.6f, 0f, -0.8f);
            }
            // the black sun: a dark disc with a violet corona, set exactly where the sky's sun is
            var sunDir = -(Quaternion.Euler(mood.sunEuler) * Vector3.forward);
            var eclipse = Build.Empty("BlackSun", a.dyn, sunDir * 70f);
            eclipse.rotation = Quaternion.LookRotation(sunDir);
            Build.Prim(PrimitiveType.Quad, eclipse, Vector3.zero, Vector3.one * 26f, Mat.Additive(new Color(0.7f, 0.3f, 1f), Tex.Ring), default, false);
            Build.Prim(PrimitiveType.Quad, eclipse, Vector3.forward * -0.2f, Vector3.one * 34f, Mat.Additive(new Color(0.35f, 0.1f, 0.55f), Tex.SoftDot), default, false);
            Build.Prim(PrimitiveType.Quad, eclipse, Vector3.forward * -0.4f, Vector3.one * 15f, Mat.Unlit(Color.black), default, false).GetComponent<Renderer>().sharedMaterial.mainTexture = Tex.SoftDot;
            Mountains(s, new Color(0.08f, 0.05f, 0.1f), 90f, 20, 101);

            Fx.Field(a.dyn, new Vector3(0, 1.5f, 0), new Vector3(30f, 3f, 30f), 14, new Fx.Burst
            {
                life = 7f, lifeJitter = 0.4f, speed = 0.3f, size = 0.04f, sizeJitter = 0.5f, gravity = -0.03f, spread = 0.7f,
                color = new Color(0.7f, 0.3f, 1f) * 2.2f, additive = true, texture = Tex.SoftDot,
            });
            Fx.Field(a.dyn, new Vector3(0, 7f, 0), new Vector3(30f, 1f, 30f), 12, new Fx.Burst
            {
                life = 9f, lifeJitter = 0.3f, speed = 0.15f, size = 0.05f, sizeJitter = 0.5f, gravity = 0.03f, spread = 0.5f,
                color = new Color(0.12f, 0.1f, 0.13f, 0.8f), texture = Tex.SoftDot,
            });
            Finish(a, AudioReverbPreset.Arena);
            return a;
        }
    }
}
