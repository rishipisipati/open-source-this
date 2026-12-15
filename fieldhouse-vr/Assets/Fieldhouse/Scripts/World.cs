using System.Collections.Generic;
using UnityEngine;

namespace Fieldhouse
{
    /// <summary>A room that is loaded: its geometry, lighting mood, collision shapes and named anchors.</summary>
    public class Area
    {
        public Transform root, dyn;
        public Mood mood;
        public Sfx.Room room;
        public Vector3 spawn;
        public float spawnYaw;
        public System.Func<Vector3, Vector3> clamp = p => p;
        public readonly List<Shape> shapes = new List<Shape>();
        public readonly List<Pad> pads = new List<Pad>();
        public readonly Dictionary<string, Transform> anchors = new Dictionary<string, Transform>();
    }

    /// <summary>A glowing floor pad you walk onto to go somewhere.</summary>
    public class Pad
    {
        public Vector3 pos;
        public int target;
        public Transform ring;
        public Material mat;
        public Color color;
    }

    /// <summary>Builds the three rooms. Everything is generated: no imported models or textures.</summary>
    public static class World
    {
        // ---------------------------------------------------------------- dimensions (meters, regulation)

        public const float MoundDist = 18.44f;   // 60 ft 6 in
        public const float BaseDist = 27.43f;    // 90 ft
        public const float PlateHalf = 0.216f;   // 17 in plate
        public const float RimHeight = 3.05f;    // 10 ft
        public const float RimRadius = 0.2286f;  // 18 in inner diameter
        public static readonly Vector3 RimCenter = new Vector3(0, RimHeight, 12.425f);
        public const float BoardFront = 12.425f + 0.38f; // backboard face: 15 in behind the rim center

        /// <summary>Outfield fence distance along a bearing (degrees from straightaway center, + toward right field).</summary>
        public static float FenceAt(float bearing)
        {
            float a = Mathf.Clamp01(Mathf.Abs(bearing) / 45f);
            return Mathf.Lerp(122f, 99f, a * a); // 400 ft to center, 325 ft down the lines
        }
        public const float FenceHeight = 2.6f;

        // ---------------------------------------------------------------- lobby

        public static Area Lobby()
        {
            var a = NewArea("Lobby");
            a.room = Sfx.Room.Lobby;
            a.mood = new Mood
            {
                skyTint = new Color(0.45f, 0.55f, 0.7f), ground = new Color(0.4f, 0.38f, 0.36f), atmosphere = 0.9f, skyExposure = 1.2f,
                sun = new Color(1f, 0.95f, 0.88f), sunIntensity = 1.3f, sunEuler = new Vector3(42, 150, 0),
                ambientSky = new Color(0.55f, 0.6f, 0.68f), ambientEquator = new Color(0.45f, 0.44f, 0.42f), ambientGround = new Color(0.25f, 0.22f, 0.2f),
                fog = new Color(0.6f, 0.66f, 0.72f), fogStart = 30f, fogEnd = 120f,
                exposure = 0.2f, contrast = 10f, saturation = 0f, bloom = 0.5f, bloomThreshold = 1.1f, vignette = 0.2f,
            };
            var floor = Mat.Lit(new Color(0.75f, 0.72f, 0.68f), 0.55f, 0f, Surf.Hardwood, 6f, 0.6f);
            var wall = Mat.Lit(new Color(0.88f, 0.87f, 0.85f), 0.2f, 0f, Surf.Paper, 4f, 0.3f);
            var navy = Mat.Lit(new Color(0.08f, 0.14f, 0.3f), 0.3f, 0f, Surf.Cloth, 3f);
            var gold = Mat.Glow(new Color(1f, 0.75f, 0.3f), 1.4f);
            var s = a.root;

            Build.Prim(PrimitiveType.Cube, s, new Vector3(0, -0.05f, 2f), new Vector3(22, 0.1f, 18), floor);
            // walls: back and sides solid, front open to a glass-like light band so the sun comes in
            Build.Prim(PrimitiveType.Cube, s, new Vector3(0, 3f, 11f), new Vector3(22, 6, 0.3f), wall);
            Build.Prim(PrimitiveType.Cube, s, new Vector3(-11f, 3f, 2f), new Vector3(0.3f, 6, 18), wall);
            Build.Prim(PrimitiveType.Cube, s, new Vector3(11f, 3f, 2f), new Vector3(0.3f, 6, 18), wall);
            Build.Prim(PrimitiveType.Cube, s, new Vector3(0, 6.1f, 2f), new Vector3(22, 0.2f, 18), wall, default, true);
            Build.Prim(PrimitiveType.Cube, s, new Vector3(0, 0.6f, -7f), new Vector3(22, 1.2f, 0.3f), wall);
            Build.Prim(PrimitiveType.Cube, s, new Vector3(0, 5.6f, -7f), new Vector3(22, 1.0f, 0.3f), wall);
            Build.Prim(PrimitiveType.Cube, s, new Vector3(0, 1.0f, 10.8f), new Vector3(21.5f, 2.0f, 0.1f), navy);
            for (int i = -2; i <= 2; i++)
                Build.Prim(PrimitiveType.Cube, s, new Vector3(i * 4.2f, 3.2f, -7f), new Vector3(0.25f, 4.2f, 0.35f), wall);
            // ceiling light strips
            for (int i = -1; i <= 1; i++)
            {
                Build.Prim(PrimitiveType.Cube, s, new Vector3(i * 6f, 6f, 2f), new Vector3(0.3f, 0.05f, 14f), Mat.Glow(new Color(1f, 0.97f, 0.9f), 2.2f), default, false);
                var l = new GameObject("Light").AddComponent<Light>();
                l.transform.SetParent(s, false);
                l.transform.localPosition = new Vector3(i * 6f, 5.6f, 2f);
                l.type = LightType.Point;
                l.range = 12f;
                l.intensity = 1.6f;
                l.color = new Color(1f, 0.95f, 0.88f);
            }
            var title = Build.Text(s, "F I E L D H O U S E", new Vector3(0, 4.3f, 10.8f), 0.7f, new Color(1f, 0.82f, 0.45f), TextAnchor.MiddleCenter, true);
            title.transform.localRotation = Quaternion.identity;
            Build.Text(s, "sports academy  -  training floor", new Vector3(0, 3.55f, 10.8f), 0.22f, new Color(0.85f, 0.88f, 0.95f), TextAnchor.MiddleCenter, true);
            Build.Prim(PrimitiveType.Cube, s, new Vector3(0, 3.9f, 10.82f), new Vector3(9f, 0.04f, 0.02f), gold, default, false);

            // two pads: batting (left), shooting (right)
            AddPad(a, new Vector3(-5.5f, 0, 6f), 1, new Color(0.35f, 0.85f, 0.45f), "BATTING", "Diamond  -  swing practice");
            AddPad(a, new Vector3(5.5f, 0, 6f), 2, new Color(1f, 0.55f, 0.2f), "SHOOTING", "Gym  -  shot practice");
            DecorBat(s, new Vector3(-5.5f, 0, 8.6f));
            DecorHoop(s, new Vector3(5.5f, 0, 9.4f));

            a.anchors["roster"] = Build.Empty("Roster", s, new Vector3(0, 2.4f, 10.6f));
            a.spawn = new Vector3(0, 0, -3f);
            a.spawnYaw = 0f;
            a.clamp = p => new Vector3(Mathf.Clamp(p.x, -10.4f, 10.4f), p.y, Mathf.Clamp(p.z, -6.4f, 10.3f));
            return a;
        }

        static void AddPad(Area a, Vector3 pos, int target, Color c, string label, string sub)
        {
            var pad = new Pad { pos = pos, target = target, color = c };
            pad.mat = Mat.Additive(c, Tex.Ring);
            pad.ring = Build.Prim(PrimitiveType.Quad, a.root, pos + Vector3.up * 0.02f, Vector3.one * 2.2f, pad.mat, new Vector3(90, 0, 0), false).transform;
            Build.Prim(PrimitiveType.Cylinder, a.root, pos + Vector3.up * 0.005f, new Vector3(1.9f, 0.005f, 1.9f), Mat.Lit(c * 0.35f, 0.6f), default, false);
            var t = Build.Text(a.root, label, pos + new Vector3(0, 2.3f, 0.6f), 0.36f, c, TextAnchor.MiddleCenter, true);
            t.transform.localRotation = Quaternion.identity;
            var st = Build.Text(a.root, sub, pos + new Vector3(0, 1.95f, 0.6f), 0.13f, new Color(0.9f, 0.9f, 0.92f), TextAnchor.MiddleCenter, true);
            st.transform.localRotation = Quaternion.identity;
            a.pads.Add(pad);
        }

        static void DecorBat(Transform s, Vector3 at)
        {
            var b = Bat.Create(s, new Color(0.78f, 0.6f, 0.38f), new Color(0.1f, 0.1f, 0.12f));
            b.transform.localPosition = at + new Vector3(-0.3f, 0.05f, 0);
            b.transform.localRotation = Quaternion.Euler(-80, 20, 0);
            Object.Destroy(b);
            var ball = BallView.Baseball(s);
            ball.transform.localPosition = at + new Vector3(0.3f, 0.04f, 0);
            Object.Destroy(ball);
        }

        static void DecorHoop(Transform s, Vector3 at)
        {
            var ball = BallView.Basketball(s);
            ball.transform.localPosition = at + new Vector3(0, 0.12f, 0);
            Object.Destroy(ball);
        }

        // ---------------------------------------------------------------- the diamond

        public static Area Diamond()
        {
            var a = NewArea("Diamond");
            a.room = Sfx.Room.Stadium;
            a.mood = new Mood
            {
                // a summer night game under the lights
                skyTint = new Color(0.12f, 0.16f, 0.32f), ground = new Color(0.05f, 0.06f, 0.08f), atmosphere = 0.6f, skyExposure = 0.25f, sunSize = 0.0f,
                sun = new Color(1f, 0.97f, 0.92f), sunIntensity = 1.35f, sunEuler = new Vector3(58, 200, 0),
                ambientSky = new Color(0.2f, 0.24f, 0.36f), ambientEquator = new Color(0.16f, 0.18f, 0.2f), ambientGround = new Color(0.06f, 0.08f, 0.05f),
                fog = new Color(0.06f, 0.08f, 0.14f), fogStart = 60f, fogEnd = 260f,
                exposure = 0.35f, contrast = 14f, saturation = 8f, bloom = 1.0f, bloomThreshold = 0.95f, vignette = 0.28f,
            };
            var s = a.root;
            var grass = Mat.Lit(new Color(0.22f, 0.42f, 0.16f), 0.15f, 0f, Surf.Grass, 30f, 0.6f);
            var dirt = Mat.Lit(new Color(0.58f, 0.38f, 0.24f), 0.1f, 0f, Surf.Clay, 14f, 0.7f);
            var chalk = Mat.Lit(new Color(0.95f, 0.95f, 0.93f), 0.2f);
            var white = Mat.Lit(new Color(0.96f, 0.96f, 0.94f), 0.35f);

            // ground: outfield grass, the infield skin, the infield grass diamond, the mound and home circle
            Build.Mesh(Disc(150f, 64), s, Vector3.zero, grass, default, null, false).GetComponent<Renderer>().receiveShadows = true;
            Build.Mesh(Fan(Vector3.zero, 29f, -50f, 50f, 40), s, new Vector3(0, 0.01f, 0), dirt, default, null, false);
            var d = BaseDist / Mathf.Sqrt(2f);
            Build.Mesh(Poly(new[] { new Vector3(0, 0, 1.6f), new Vector3(d - 1.3f, 0, d), new Vector3(0, 0, 2 * d - 1.6f), new Vector3(-d + 1.3f, 0, d) }), s, new Vector3(0, 0.02f, 0), grass, default, null, false);
            Build.Mesh(Disc(2.74f, 32), s, new Vector3(0, 0.03f, MoundDist), dirt, default, null, false);
            Build.Mesh(Disc(3.96f, 40), s, new Vector3(0, 0.025f, 0), dirt, default, null, false);
            // mound rise
            Build.Mesh(Meshes.Lathe(new[] { new Vector2(2.6f, 0f), new Vector2(1.5f, 0.18f), new Vector2(0.6f, 0.25f), new Vector2(0.001f, 0.25f) }, 32), s, new Vector3(0, 0.03f, MoundDist), dirt, default, null, false);

            // home plate (pentagon), bases, rubber, foul lines, batter's boxes
            Build.Mesh(Poly(new[] { new Vector3(-PlateHalf, 0, 0.43f), new Vector3(PlateHalf, 0, 0.43f), new Vector3(PlateHalf, 0, 0.215f), new Vector3(0, 0, 0f), new Vector3(-PlateHalf, 0, 0.215f) }), s, new Vector3(0, 0.04f, -0.43f + 0.0f), white, default, null, false);
            foreach (var bpos in new[] { new Vector3(d, 0, d), new Vector3(0, 0, 2 * d), new Vector3(-d, 0, d) })
                Build.Prim(PrimitiveType.Cube, s, bpos + Vector3.up * 0.04f, new Vector3(0.38f, 0.08f, 0.38f), white, new Vector3(0, 45, 0));
            Build.Prim(PrimitiveType.Cube, s, new Vector3(0, 0.3f, MoundDist), new Vector3(0.61f, 0.04f, 0.15f), white);
            Line(s, new Vector3(0, 0, -0.43f), new Vector3(110f, 0, 110f - 0.43f), 0.08f, chalk);
            Line(s, new Vector3(0, 0, -0.43f), new Vector3(-110f, 0, 110f - 0.43f), 0.08f, chalk);
            for (int side = -1; side <= 1; side += 2)
                Rect(s, new Vector3(side * 0.97f, 0, -0.215f), 1.22f, 1.83f, 0.06f, chalk);
            // coach's / on-deck circles
            Ring(s, new Vector3(-9f, 0.035f, -3f), 0.76f, 0.05f, chalk);
            Ring(s, new Vector3(9f, 0.035f, -3f), 0.76f, 0.05f, chalk);

            // outfield fence with a yellow home-run line, padded green
            var pad = Mat.Lit(new Color(0.08f, 0.2f, 0.14f), 0.25f, 0f, Surf.Cloth, 2f);
            var yellow = Mat.Glow(new Color(1f, 0.85f, 0.15f), 0.6f);
            const int segs = 60;
            for (int i = 0; i < segs; i++)
            {
                float b0 = Mathf.Lerp(-46f, 46f, i / (float)segs), b1 = Mathf.Lerp(-46f, 46f, (i + 1) / (float)segs);
                var p0 = Bearing(b0) * FenceAt(b0);
                var p1 = Bearing(b1) * FenceAt(b1);
                var mid = (p0 + p1) / 2f;
                float len = (p1 - p0).magnitude + 0.05f;
                var rot = Quaternion.LookRotation(p1 - p0).eulerAngles;
                Build.Prim(PrimitiveType.Cube, s, mid + Vector3.up * FenceHeight / 2f, new Vector3(0.35f, FenceHeight, len), pad, rot);
                Build.Prim(PrimitiveType.Cube, s, mid + Vector3.up * (FenceHeight + 0.04f), new Vector3(0.38f, 0.08f, len), yellow, rot, false);
                // distance markers
                if (i == 0 || i == segs / 2 || i == segs - 1 || i == segs / 4 || i == 3 * segs / 4)
                {
                    float bm = i == segs - 1 ? b1 : b0;
                    int feet = Mathf.RoundToInt(FenceAt(bm) * 3.281f);
                    var t = Build.Text(s, feet.ToString(), Bearing(bm) * (FenceAt(bm) - 0.2f) + Vector3.up * 1.4f, 1.1f, new Color(1f, 0.95f, 0.85f), TextAnchor.MiddleCenter, true);
                    t.transform.rotation = Quaternion.LookRotation(Bearing(bm));
                }
            }
            // foul poles
            foreach (float b in new[] { -45f, 45f })
            {
                var p = Bearing(b) * FenceAt(b);
                Build.Prim(PrimitiveType.Cylinder, s, p + Vector3.up * 11f, new Vector3(0.25f, 11f, 0.25f), Mat.Glow(new Color(1f, 0.8f, 0.1f), 0.8f));
            }
            // grandstands behind home and down the lines, crowd as speckled blocks
            var stand = Mat.Lit(new Color(0.12f, 0.13f, 0.16f), 0.2f, 0f, Surf.Stone, 6f);
            var crowd = Mat.Lit(new Color(0.5f, 0.45f, 0.42f), 0.1f, 0f, Surf.Ground, 20f, 1.5f);
            for (int k = 0; k < 9; k++)
            {
                float bear = -100f + k * 25f;
                if (Mathf.Abs(bear) < 50f && Mathf.Abs(bear) > 10f) continue;
                var dir = Bearing(bear + 180f);
                for (int tier = 0; tier < 6; tier++)
                {
                    var c = dir * (24f + tier * 1.6f) + Vector3.up * (1f + tier * 1.1f);
                    Build.Prim(PrimitiveType.Cube, s, c, new Vector3(1.6f, 1.1f, 11f), tier % 2 == 0 ? stand : crowd, Quaternion.LookRotation(dir).eulerAngles + new Vector3(0, 90, 0));
                }
            }
            for (int side = -1; side <= 1; side += 2)
                for (int tier = 0; tier < 6; tier++)
                {
                    var c = new Vector3(side * (34f + tier * 1.6f), 1f + tier * 1.1f, 26f);
                    Build.Prim(PrimitiveType.Cube, s, Quaternion.Euler(0, -side * 45f, 0) * c, new Vector3(1.6f, 1.1f, 40f), tier % 2 == 0 ? stand : crowd, new Vector3(0, -side * 45f, 0));
                }

            // light towers: a mast, a bank of glowing lamps, and a real light pointing at the infield
            foreach (var tp in new[] { new Vector3(-62f, 0, 30f), new Vector3(62f, 0, 30f), new Vector3(-45f, 0, -20f), new Vector3(45f, 0, -20f), new Vector3(-75f, 0, 95f), new Vector3(75f, 0, 95f) })
                LightTower(s, tp);

            // the batting-practice turtle cage behind home, and the pitching machine with its L-screen
            Turtle(s);
            a.anchors["machine"] = Machine(s);
            a.anchors["board"] = Build.Empty("Scoreboard", s, Bearing(0) * 128f + Vector3.up * 9f);
            Scoreboard(s, a.anchors["board"].localPosition);

            // collision: the ground (the fence is handled by the drill, which also scores home runs)
            a.shapes.Add(new PlaneShape { point = Vector3.zero, normal = Vector3.up, surface = Surface.Grass, restitution = 0.42f, friction = 0.55f });

            a.spawn = new Vector3(-0.97f, 0, -0.2f);
            a.spawnYaw = 90f;
            a.clamp = p => new Vector3(Mathf.Clamp(p.x, -14f, 14f), p.y, Mathf.Clamp(p.z, -6f, 10f));
            return a;
        }

        public static Vector3 Bearing(float deg)
        {
            // 0 = straightaway center (+z), + = toward right field (+x)
            float r = deg * Mathf.Deg2Rad;
            return new Vector3(Mathf.Sin(r), 0, Mathf.Cos(r));
        }

        static void LightTower(Transform s, Vector3 p)
        {
            var steel = Mat.Lit(new Color(0.3f, 0.32f, 0.35f), 0.5f, 0.7f, Surf.Metal);
            Build.Prim(PrimitiveType.Cylinder, s, p + Vector3.up * 16f, new Vector3(0.7f, 16f, 0.7f), steel);
            var head = Build.Empty("Lamps", s, p + Vector3.up * 33f);
            var toField = Geo.Flat(new Vector3(0, 0, 30f) - p).normalized;
            head.localRotation = Quaternion.LookRotation(toField) * Quaternion.Euler(20, 0, 0);
            Build.Prim(PrimitiveType.Cube, head, Vector3.zero, new Vector3(7f, 3.6f, 0.4f), steel, default, false);
            var lamp = Mat.Glow(new Color(1f, 0.97f, 0.9f), 5f);
            for (int r = 0; r < 3; r++)
                for (int c = 0; c < 6; c++)
                    Build.Prim(PrimitiveType.Quad, head, new Vector3(-2.75f + c * 1.1f, -1.1f + r * 1.1f, 0.22f), Vector3.one * 0.8f, lamp, new Vector3(0, 180, 0), false);
            var l = new GameObject("Flood").AddComponent<Light>();
            l.transform.SetParent(head, false);
            l.type = LightType.Spot;
            l.spotAngle = 70f;
            l.range = 140f;
            l.intensity = 2.2f;
            l.color = new Color(1f, 0.96f, 0.9f);
            l.transform.localRotation = Quaternion.Euler(18, 0, 0);
        }

        static void Turtle(Transform s)
        {
            // a portable BP cage: open toward the pitcher, netted on the back and both sides
            var frame = Mat.Lit(new Color(0.12f, 0.12f, 0.13f), 0.4f, 0.6f, Surf.Metal);
            var net = Mat.AlphaBlend(new Color(0.15f, 0.15f, 0.15f, 0.9f), Tex.Netting);
            net.mainTextureScale = new Vector2(30, 12);
            float w = 3.6f, depth = 3.2f, h = 3f, zBack = -2.6f;
            var corners = new[] { new Vector3(-w / 2, 0, zBack), new Vector3(w / 2, 0, zBack), new Vector3(-w / 2, 0, zBack + depth), new Vector3(w / 2, 0, zBack + depth) };
            foreach (var c in corners) Build.Prim(PrimitiveType.Cylinder, s, c + Vector3.up * h / 2, new Vector3(0.06f, h / 2, 0.06f), frame);
            Build.Prim(PrimitiveType.Cube, s, new Vector3(-w / 2, h, zBack + depth / 2), new Vector3(0.06f, 0.06f, depth), frame);
            Build.Prim(PrimitiveType.Cube, s, new Vector3(w / 2, h, zBack + depth / 2), new Vector3(0.06f, 0.06f, depth), frame);
            Build.Prim(PrimitiveType.Cube, s, new Vector3(0, h, zBack), new Vector3(w, 0.06f, 0.06f), frame);
            Build.Prim(PrimitiveType.Cube, s, new Vector3(0, h, zBack + depth), new Vector3(w, 0.06f, 0.06f), frame);
            Build.Prim(PrimitiveType.Quad, s, new Vector3(0, h / 2, zBack), new Vector3(w, h, 1), net, new Vector3(0, 180, 0), false);
            Build.Prim(PrimitiveType.Quad, s, new Vector3(-w / 2, h / 2, zBack + depth / 2), new Vector3(depth, h, 1), net, new Vector3(0, -90, 0), false);
            Build.Prim(PrimitiveType.Quad, s, new Vector3(w / 2, h / 2, zBack + depth / 2), new Vector3(depth, h, 1), net, new Vector3(0, 90, 0), false);
            Build.Prim(PrimitiveType.Quad, s, new Vector3(0, h, zBack + depth / 2), new Vector3(w, depth, 1), net, new Vector3(-90, 0, 0), false);
        }

        static Transform Machine(Transform s)
        {
            // an arm-style pitching machine on the mound, behind an L-screen: you can time its arm like a pitcher's
            var root = Build.Empty("Machine", s, new Vector3(0, 0.25f, MoundDist - 0.3f));
            var steel = Mat.Lit(new Color(0.2f, 0.36f, 0.75f), 0.5f, 0.4f, Surf.Metal);
            var dark = Mat.Lit(new Color(0.08f, 0.08f, 0.09f), 0.4f, 0.5f, Surf.Metal);
            Build.Mesh(Meshes.RoundedBox(new Vector3(0.7f, 0.5f, 0.9f), 0.08f), root, new Vector3(0, 0.25f, 0), steel, default, null, true);
            Build.Prim(PrimitiveType.Cylinder, root, new Vector3(0, 0.85f, 0), new Vector3(0.12f, 0.35f, 0.12f), dark);
            var hub = Build.Empty("ArmHub", root, new Vector3(0, 1.25f, 0));
            Build.Prim(PrimitiveType.Cylinder, hub, Vector3.zero, new Vector3(0.22f, 0.06f, 0.22f), dark, new Vector3(0, 0, 90));
            var arm = Build.Empty("Arm", hub, Vector3.zero);
            Build.Mesh(Meshes.Limb(0.65f, 0.04f, 0.03f), arm, Vector3.zero, steel, new Vector3(-90, 0, 0), null, true);
            Build.Mesh(Meshes.Lathe(new[] { new Vector2(0.03f, 0f), new Vector2(0.06f, 0.05f), new Vector2(0.065f, 0.08f) }, 16), arm, new Vector3(0, 0.65f, 0), dark, new Vector3(90, 0, 0), null, false);
            // ready light: amber while loading, green on the release
            var lamp = Build.Prim(PrimitiveType.Sphere, root, new Vector3(0.28f, 0.6f, -0.3f), Vector3.one * 0.12f, Mat.Glow(new Color(1f, 0.6f, 0.1f), 2f, false), default, false);
            lamp.name = "Lamp";
            // the L-screen: protects the "pitcher", leaves the arm's release visible over the short side
            var net = Mat.AlphaBlend(new Color(0.1f, 0.1f, 0.1f, 0.9f), Tex.Netting);
            net.mainTextureScale = new Vector2(10, 10);
            var frame = Mat.Lit(new Color(0.85f, 0.85f, 0.85f), 0.4f, 0.6f, Surf.Metal);
            var sc = Build.Empty("Screen", s, new Vector3(0, 0.25f, MoundDist - 1.4f));
            Build.Prim(PrimitiveType.Quad, sc, new Vector3(-0.35f, 0.65f, 0), new Vector3(1.6f, 1.3f, 1), net, new Vector3(0, 180, 0), false);
            Build.Prim(PrimitiveType.Quad, sc, new Vector3(-0.75f, 1.75f, 0), new Vector3(0.8f, 0.9f, 1), net, new Vector3(0, 180, 0), false);
            foreach (var x in new[] { -1.15f, 0.45f })
                Build.Prim(PrimitiveType.Cylinder, sc, new Vector3(x, 0.65f, 0), new Vector3(0.04f, 0.65f, 0.04f), frame);
            Build.Prim(PrimitiveType.Cylinder, sc, new Vector3(-1.15f, 1.75f, 0), new Vector3(0.04f, 0.45f, 0.04f), frame);
            Build.Prim(PrimitiveType.Cylinder, sc, new Vector3(-0.35f, 0.6f, 0), new Vector3(0.04f, 1.2f, 0.04f), frame, new Vector3(0, 0, 90));
            return root;
        }

        static void Scoreboard(Transform s, Vector3 at)
        {
            var dark = Mat.Lit(new Color(0.05f, 0.06f, 0.08f), 0.3f, 0.2f, Surf.Metal);
            Build.Prim(PrimitiveType.Cube, s, at + new Vector3(0, 0, 0.6f), new Vector3(30f, 12f, 1f), dark);
            Build.Prim(PrimitiveType.Cube, s, at + new Vector3(-10f, -9f, 0.6f), new Vector3(1f, 8f, 1f), dark);
            Build.Prim(PrimitiveType.Cube, s, at + new Vector3(10f, -9f, 0.6f), new Vector3(1f, 8f, 1f), dark);
        }

        // ---------------------------------------------------------------- the gym

        public static Area Gym()
        {
            var a = NewArea("Gym");
            a.room = Sfx.Room.Gym;
            a.mood = new Mood
            {
                skyTint = new Color(0.4f, 0.45f, 0.55f), ground = new Color(0.3f, 0.28f, 0.26f), atmosphere = 1f, skyExposure = 0.8f,
                sun = new Color(1f, 0.96f, 0.9f), sunIntensity = 0.9f, sunEuler = new Vector3(65, 30, 0),
                ambientSky = new Color(0.62f, 0.62f, 0.66f), ambientEquator = new Color(0.5f, 0.46f, 0.42f), ambientGround = new Color(0.3f, 0.24f, 0.18f),
                fog = new Color(0.35f, 0.33f, 0.32f), fogStart = 40f, fogEnd = 120f,
                exposure = 0.15f, contrast = 12f, saturation = 4f, bloom = 0.6f, bloomThreshold = 1.0f, vignette = 0.22f,
            };
            var s = a.root;
            var maple = Mat.Lit(new Color(0.92f, 0.74f, 0.5f), 0.7f, 0f, Surf.Hardwood, 7f, 0.5f);
            var paint = Mat.Lit(new Color(0.1f, 0.22f, 0.5f), 0.6f, 0f, Surf.Hardwood, 3f, 0.4f);
            var line = Mat.Lit(new Color(0.96f, 0.96f, 0.95f), 0.6f);
            var wall = Mat.Lit(new Color(0.86f, 0.85f, 0.82f), 0.15f, 0f, Surf.Paper, 6f, 0.25f);
            var navy = Mat.Lit(new Color(0.08f, 0.14f, 0.3f), 0.25f, 0f, Surf.Cloth, 4f);

            // floor (court 28 x 15, with run-off), painted keys, lines
            Build.Prim(PrimitiveType.Cube, s, new Vector3(0, -0.05f, 0), new Vector3(24f, 0.1f, 36f), maple);
            for (int end = -1; end <= 1; end += 2)
            {
                float bz = end * 14f;
                Build.Mesh(Poly(new[] { new Vector3(-2.45f, 0, bz), new Vector3(2.45f, 0, bz), new Vector3(2.45f, 0, bz - end * 5.8f), new Vector3(-2.45f, 0, bz - end * 5.8f) }), s, new Vector3(0, 0.003f, 0), paint, default, null, false);
                Rect(s, new Vector3(0, 0, bz - end * 2.9f), 4.9f, 5.8f, 0.05f, line);
                Ring(s, new Vector3(0, 0.006f, bz - end * 5.8f), 1.8f, 0.05f, line);
                // three-point line: 6.75 m arc with straight corners 0.9 m in from the sidelines
                var hoop = new Vector3(0, 0, bz - end * 1.575f);
                float cornerX = 6.6f;
                float startAng = Mathf.Asin(cornerX / 6.75f) * Mathf.Rad2Deg;
                Arc(s, hoop + Vector3.up * 0.006f, 6.75f, end > 0 ? 180f - startAng : -startAng, end > 0 ? 180f + startAng : startAng, 0.05f, line);
                float cz = hoop.z - end * Mathf.Cos(startAng * Mathf.Deg2Rad) * 6.75f;
                Line(s, new Vector3(-cornerX, 0, bz), new Vector3(-cornerX, 0, cz), 0.05f, line);
                Line(s, new Vector3(cornerX, 0, bz), new Vector3(cornerX, 0, cz), 0.05f, line);
            }
            Rect(s, Vector3.zero, 15f, 28f, 0.06f, line);
            Line(s, new Vector3(-7.5f, 0, 0), new Vector3(7.5f, 0, 0), 0.05f, line);
            Ring(s, new Vector3(0, 0.006f, 0), 1.8f, 0.05f, line);
            var logo = Build.Text(s, "F H", new Vector3(0, 0.012f, 0), 1.4f, new Color(0.1f, 0.2f, 0.45f), TextAnchor.MiddleCenter, true);
            logo.transform.localRotation = Quaternion.Euler(90, 0, 0);

            // walls, padding, bleachers, banners, ceiling and lights
            Build.Prim(PrimitiveType.Cube, s, new Vector3(0, 6f, 18f), new Vector3(24f, 12f, 0.3f), wall);
            Build.Prim(PrimitiveType.Cube, s, new Vector3(0, 6f, -18f), new Vector3(24f, 12f, 0.3f), wall);
            Build.Prim(PrimitiveType.Cube, s, new Vector3(-12f, 6f, 0), new Vector3(0.3f, 12f, 36f), wall);
            Build.Prim(PrimitiveType.Cube, s, new Vector3(12f, 6f, 0), new Vector3(0.3f, 12f, 36f), wall);
            Build.Prim(PrimitiveType.Cube, s, new Vector3(0, 1f, 17.8f), new Vector3(23.5f, 2f, 0.12f), navy);
            Build.Prim(PrimitiveType.Cube, s, new Vector3(0, 12.1f, 0), new Vector3(24f, 0.2f, 36f), wall, default, false);
            var bleach = Mat.Lit(new Color(0.62f, 0.5f, 0.34f), 0.4f, 0f, Surf.Planks, 4f);
            for (int side = -1; side <= 1; side += 2)
                for (int row = 0; row < 7; row++)
                    Build.Prim(PrimitiveType.Cube, s, new Vector3(side * (9.2f + row * 0.4f), 0.2f + row * 0.4f, 0), new Vector3(0.42f, 0.4f + row * 0.0f, 26f), bleach);
            string[] banners = { "STATE CHAMPS", "BALL DON'T LIE", "FUNDAMENTALS", "ARC  DEPTH  CENTER" };
            for (int i = 0; i < banners.Length; i++)
            {
                float x = -8.5f + i * (17f / (banners.Length - 1));
                var b = Build.Prim(PrimitiveType.Quad, s, new Vector3(-11.8f, 8.5f, -9f + i * 6f), new Vector3(4.6f, 1.6f, 1), Mat.Lit(i % 2 == 0 ? new Color(0.1f, 0.2f, 0.5f) : new Color(0.7f, 0.12f, 0.1f), 0.2f, 0f, Surf.Cloth), new Vector3(0, -90, 0), false);
                var t = Build.Text(s, banners[i], new Vector3(-11.7f, 8.5f, -9f + i * 6f), 0.32f, new Color(1f, 0.93f, 0.75f), TextAnchor.MiddleCenter, true);
                t.transform.localRotation = Quaternion.Euler(0, -90, 0);
            }
            for (int i = -1; i <= 1; i++)
                for (int j = -2; j <= 2; j++)
                {
                    Build.Prim(PrimitiveType.Cube, s, new Vector3(i * 7f, 11.8f, j * 6.5f), new Vector3(1.6f, 0.1f, 1.6f), Mat.Glow(new Color(1f, 0.97f, 0.9f), 3f), default, false);
                    if (j % 2 != 0) continue;
                    var l = new GameObject("Light").AddComponent<Light>();
                    l.transform.SetParent(s, false);
                    l.transform.localPosition = new Vector3(i * 7f, 11.4f, j * 6.5f);
                    l.type = LightType.Point;
                    l.range = 16f;
                    l.intensity = 1.4f;
                    l.color = new Color(1f, 0.95f, 0.88f);
                }

            Hoop(s, a, +1, true);
            Hoop(s, a, -1, false);
            a.anchors["board"] = Build.Empty("Scoreboard", s, new Vector3(0, 7.4f, 17.75f));

            // collision: floor and walls (rim and board were added by Hoop)
            a.shapes.Add(new PlaneShape { point = Vector3.zero, normal = Vector3.up, surface = Surface.Floor, restitution = 0.8f, friction = 0.35f });
            a.shapes.Add(new PlaneShape { point = new Vector3(0, 0, 17.85f), normal = Vector3.back, surface = Surface.Wall, restitution = 0.5f });
            a.shapes.Add(new PlaneShape { point = new Vector3(0, 0, -17.85f), normal = Vector3.forward, surface = Surface.Wall, restitution = 0.5f });
            a.shapes.Add(new PlaneShape { point = new Vector3(11.85f, 0, 0), normal = Vector3.left, surface = Surface.Wall, restitution = 0.5f });
            a.shapes.Add(new PlaneShape { point = new Vector3(-11.85f, 0, 0), normal = Vector3.right, surface = Surface.Wall, restitution = 0.5f });

            a.spawn = new Vector3(0, 0, 8.2f);
            a.spawnYaw = 0f;
            a.clamp = p => new Vector3(Mathf.Clamp(p.x, -8.6f, 8.6f), p.y, Mathf.Clamp(p.z, -14f, 13.6f));
            return a;
        }

        static void Hoop(Transform s, Area a, int end, bool live)
        {
            var steel = Mat.Lit(new Color(0.15f, 0.16f, 0.18f), 0.5f, 0.6f, Surf.Metal);
            var orange = Mat.Lit(new Color(0.95f, 0.35f, 0.08f), 0.55f, 0.7f, Surf.Metal);
            var padM = Mat.Lit(new Color(0.08f, 0.14f, 0.3f), 0.2f, 0f, Surf.Cloth);
            var glass = Mat.AlphaBlend(new Color(0.85f, 0.92f, 1f, 0.25f));
            glass.mainTexture = Texture2D.whiteTexture;
            var white = Mat.Glow(new Color(0.95f, 0.95f, 0.95f), 0.7f);
            var rim = new Vector3(0, RimHeight, end * 12.425f);
            float boardZ = end * BoardFront;
            var q = Quaternion.Euler(0, end > 0 ? 0 : 180, 0);

            // stanchion behind the baseline and the arm to the board
            Build.Mesh(Meshes.RoundedBox(new Vector3(1.4f, 1.0f, 1.8f), 0.2f), s, new Vector3(0, 0.5f, end * 16.4f), padM, default, null, true);
            Build.Prim(PrimitiveType.Cylinder, s, new Vector3(0, 2f, end * 16.4f), new Vector3(0.22f, 2f, 0.22f), padM);
            Build.Prim(PrimitiveType.Cube, s, new Vector3(0, 3.7f, end * 14.9f), new Vector3(0.2f, 0.2f, 3.1f), steel);

            // backboard: 1.83 x 1.07 glass, bottom 0.15 below the rim; border and shooter's square
            var boardC = new Vector3(0, RimHeight - 0.15f + 0.535f, boardZ + end * 0.025f);
            Build.Prim(PrimitiveType.Cube, s, boardC, new Vector3(1.83f, 1.07f, 0.05f), glass, default, false);
            Frame(s, boardC - Vector3.forward * end * 0.03f, 1.8f, 1.04f, 0.05f, white, q);
            Frame(s, new Vector3(0, RimHeight + 0.225f, boardZ - end * 0.005f), 0.59f, 0.45f, 0.05f, white, q);

            // rim, its neck to the board, and the net
            Build.Mesh(Meshes.Torus(RimRadius + 0.01f, 0.01f, 40, 8), s, rim, orange, default, null, true);
            Build.Prim(PrimitiveType.Cube, s, new Vector3(0, RimHeight - 0.02f, end * (12.425f + 0.28f)), new Vector3(0.12f, 0.03f, 0.18f), orange);
            var netM = Mat.AlphaBlend(new Color(1f, 1f, 1f, 0.85f), Tex.Netting);
            netM.mainTextureScale = new Vector2(6, 2);
            var netT = Build.Mesh(Meshes.Lathe(new[] { new Vector2(0.15f, -0.42f), new Vector2(0.17f, -0.3f), new Vector2(0.2f, -0.15f), new Vector2(RimRadius + 0.005f, 0f) }, 24), s, rim, netM, default, null, false);
            if (!live) return;
            a.anchors["net"] = netT.transform;

            a.shapes.Add(new RingShape { center = rim, ringRadius = RimRadius + 0.01f, tube = 0.01f, surface = Surface.Rim, restitution = 0.55f, friction = 0.2f });
            a.shapes.Add(new BoxShape { center = boardC, half = new Vector3(0.915f, 0.535f, 0.025f), surface = Surface.Board, restitution = 0.62f, friction = 0.25f });
            a.shapes.Add(new CapsuleShape { a = new Vector3(0, RimHeight - 0.02f, end * (12.425f + RimRadius + 0.02f)), b = new Vector3(0, RimHeight - 0.02f, end * (BoardFront - 0.01f)), radius = 0.02f, surface = Surface.Rim, restitution = 0.4f });

            // the rebounder: a net funnel under the hoop that catches every shot and passes it back (like a shooting machine)
            var funnel = Mat.AlphaBlend(new Color(0.08f, 0.08f, 0.1f, 0.75f), Tex.Netting);
            funnel.mainTextureScale = new Vector2(16, 6);
            var fc = new Vector3(0, 0, end * 12.6f);
            Build.Mesh(Meshes.Lathe(new[] { new Vector2(0.35f, 0.9f), new Vector2(1.0f, 1.6f), new Vector2(1.65f, 2.35f) }, 28), s, fc, funnel, default, null, false);
            var baseM = Mat.Lit(new Color(0.12f, 0.2f, 0.45f), 0.4f, 0.4f, Surf.Metal);
            Build.Mesh(Meshes.RoundedBox(new Vector3(0.7f, 0.9f, 0.7f), 0.1f), s, fc + Vector3.up * 0.45f, baseM, default, null, true);
            Build.Prim(PrimitiveType.Cylinder, s, fc + new Vector3(0, 0.95f, -end * 0.35f), new Vector3(0.28f, 0.12f, 0.28f), steel, new Vector3(end * 70f, 0, 0));
            a.anchors["rebounder"] = Build.Empty("Rebounder", s, fc + new Vector3(0, 1.0f, -end * 0.45f));
            for (int i = 0; i < 4; i++)
            {
                float ang = i * 90f + 45f;
                var dir = Quaternion.Euler(0, ang, 0) * Vector3.forward;
                // struts from the base out to the funnel's lip, leaning outward
                Build.Prim(PrimitiveType.Cylinder, s, fc + dir * 1.0f + Vector3.up * 1.62f, new Vector3(0.03f, 0.98f, 0.03f), steel, Quaternion.LookRotation(dir).eulerAngles + new Vector3(45, 0, 0));
            }
        }

        // ---------------------------------------------------------------- helpers

        static Area NewArea(string name)
        {
            var a = new Area { root = new GameObject(name).transform };
            a.dyn = Build.Empty("Dynamic", a.root, Vector3.zero);
            return a;
        }

        /// <summary>A flat disc in the XZ plane, facing up.</summary>
        public static Mesh Disc(float r, int seg) => Fan(Vector3.zero, r, -180f, 180f, seg);

        /// <summary>A flat pie slice centered on c, from bearing a0 to a1 (degrees; 0 = +z, + toward +x).</summary>
        public static Mesh Fan(Vector3 c, float r, float a0, float a1, int seg)
        {
            var v = new List<Vector3> { c };
            var uv = new List<Vector2> { new Vector2(c.x, c.z) * 0.1f };
            for (int i = 0; i <= seg; i++)
            {
                var p = c + Bearing(Mathf.Lerp(a0, a1, i / (float)seg)) * r;
                v.Add(p);
                uv.Add(new Vector2(p.x, p.z) * 0.1f);
            }
            var t = new List<int>();
            for (int i = 1; i <= seg; i++) { t.Add(0); t.Add(i); t.Add(i + 1); }
            return FlatMesh(v, uv, t);
        }

        /// <summary>A convex flat polygon (points in order).</summary>
        public static Mesh Poly(Vector3[] pts)
        {
            var v = new List<Vector3>(pts);
            var uv = new List<Vector2>();
            foreach (var p in pts) uv.Add(new Vector2(p.x, p.z) * 0.1f);
            var t = new List<int>();
            for (int i = 1; i < pts.Length - 1; i++) { t.Add(0); t.Add(i); t.Add(i + 1); }
            return FlatMesh(v, uv, t);
        }

        static Mesh FlatMesh(List<Vector3> v, List<Vector2> uv, List<int> t)
        {
            // make every triangle face up, whatever order the points came in
            for (int i = 0; i < t.Count; i += 3)
            {
                var n = Vector3.Cross(v[t[i + 1]] - v[t[i]], v[t[i + 2]] - v[t[i]]);
                if (n.y < 0) (t[i + 1], t[i + 2]) = (t[i + 2], t[i + 1]);
            }
            var m = new Mesh { name = "flat" };
            m.indexFormat = UnityEngine.Rendering.IndexFormat.UInt32;
            m.SetVertices(v);
            m.SetUVs(0, uv);
            m.SetTriangles(t, 0);
            var normals = new Vector3[v.Count];
            for (int i = 0; i < normals.Length; i++) normals[i] = Vector3.up;
            m.normals = normals;
            m.RecalculateTangents();
            m.RecalculateBounds();
            return m;
        }

        /// <summary>A painted line on the ground from a to b.</summary>
        public static void Line(Transform s, Vector3 a, Vector3 b, float width, Material m)
        {
            var d = b - a;
            Build.Prim(PrimitiveType.Cube, s, (a + b) / 2f + Vector3.up * 0.035f, new Vector3(width, 0.01f, d.magnitude), m, Quaternion.LookRotation(Geo.Flat(d)).eulerAngles, false);
        }

        static void Rect(Transform s, Vector3 c, float w, float l, float width, Material m)
        {
            Line(s, c + new Vector3(-w / 2, 0, -l / 2), c + new Vector3(w / 2, 0, -l / 2), width, m);
            Line(s, c + new Vector3(-w / 2, 0, l / 2), c + new Vector3(w / 2, 0, l / 2), width, m);
            Line(s, c + new Vector3(-w / 2, 0, -l / 2), c + new Vector3(-w / 2, 0, l / 2), width, m);
            Line(s, c + new Vector3(w / 2, 0, -l / 2), c + new Vector3(w / 2, 0, l / 2), width, m);
        }

        static void Frame(Transform s, Vector3 c, float w, float h, float t, Material m, Quaternion q)
        {
            var e = q.eulerAngles;
            Build.Prim(PrimitiveType.Cube, s, c + q * new Vector3(0, h / 2, 0), new Vector3(w, t, 0.01f), m, e, false);
            Build.Prim(PrimitiveType.Cube, s, c + q * new Vector3(0, -h / 2, 0), new Vector3(w, t, 0.01f), m, e, false);
            Build.Prim(PrimitiveType.Cube, s, c + q * new Vector3(-w / 2, 0, 0), new Vector3(t, h, 0.01f), m, e, false);
            Build.Prim(PrimitiveType.Cube, s, c + q * new Vector3(w / 2, 0, 0), new Vector3(t, h, 0.01f), m, e, false);
        }

        static void Ring(Transform s, Vector3 c, float r, float width, Material m) => Arc(s, c, r, -180f, 180f, width, m);

        /// <summary>A painted arc (bearing degrees, 0 = +z).</summary>
        static void Arc(Transform s, Vector3 c, float r, float a0, float a1, float width, Material m)
        {
            int seg = Mathf.Max(8, Mathf.CeilToInt(Mathf.Abs(a1 - a0) / 4f));
            var v = new List<Vector3>();
            var uv = new List<Vector2>();
            var t = new List<int>();
            for (int i = 0; i <= seg; i++)
            {
                var d = Bearing(Mathf.Lerp(a0, a1, i / (float)seg));
                v.Add(c + d * (r - width / 2)); v.Add(c + d * (r + width / 2));
                uv.Add(Vector2.zero); uv.Add(Vector2.one);
                if (i < seg) { int k = i * 2; t.AddRange(new[] { k, k + 1, k + 2, k + 1, k + 3, k + 2 }); }
            }
            var mesh = FlatMesh(v, uv, t);
            Build.Mesh(mesh, s, Vector3.up * 0.0f, m, default, null, false);
        }
    }
}
