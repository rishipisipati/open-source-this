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
    public static partial class World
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
                sun = new Color(1f, 0.93f, 0.82f), sunIntensity = 2.2f, sunEuler = new Vector3(30, 25, 0),
                ambientSky = new Color(0.55f, 0.6f, 0.68f), ambientEquator = new Color(0.45f, 0.44f, 0.42f), ambientGround = new Color(0.25f, 0.22f, 0.2f),
                fog = new Color(0.6f, 0.66f, 0.72f), fogStart = 30f, fogEnd = 120f,
                exposure = 0.2f, contrast = 10f, saturation = 0f, bloom = 0.5f, bloomThreshold = 1.1f, vignette = 0.2f,
            };
            var s = a.root;
            LobbyRoom(s);

            // two pads: batting (left), shooting (right)
            AddPad(a, new Vector3(-5.5f, 0, 6f), 1, new Color(0.35f, 0.85f, 0.45f), "BATTING", "Diamond  -  swing practice");
            AddPad(a, new Vector3(5.5f, 0, 6f), 2, new Color(1f, 0.55f, 0.2f), "SHOOTING", "Gym  -  shot practice");
            DecorBat(s, new Vector3(-5.5f, 0, 8.6f));
            DecorHoop(s, new Vector3(5.5f, 0, 9.4f));

            a.anchors["roster"] = Build.Empty("Roster", s, new Vector3(0, 2.4f, 10.6f));
            a.spawn = new Vector3(0, 0, -3f);
            a.spawnYaw = 0f;
            a.clamp = p => new Vector3(Mathf.Clamp(p.x, -10.4f, 10.4f), p.y, Mathf.Clamp(p.z, -6.4f, 10.3f));
            var live = new List<Transform> { a.dyn };
            foreach (var pad in a.pads) live.Add(pad.ring);
            Art.Batch(s, live.ToArray());
            // the polished floor's reflections, captured once
            Art.Probe(s, new Vector3(0, 3.05f, 2f), new Vector3(22f, 6.1f, 18f), true, 1f, 128).RenderProbe();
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

        public static Vector3 Bearing(float deg)
        {
            // 0 = straightaway center (+z), + = toward right field (+x)
            float r = deg * Mathf.Deg2Rad;
            return new Vector3(Mathf.Sin(r), 0, Mathf.Cos(r));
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
