using System.Collections.Generic;
using UnityEngine;
using UnityEngine.Rendering;

namespace Fieldhouse
{
    /// <summary>
    /// The art kit for the venues: generated textures (mowed grass, maple boards, block walls, wall padding, a crowd
    /// atlas, a night sky with a skyline), mesh builders (swept seating bowls, light cones, crowds) and the cheap
    /// tricks that carry the look in VR: contact shadows instead of AO, one reflection probe rendered once at load,
    /// additive halos and cones instead of volumetrics, and static batching of everything that doesn't move.
    /// Everything is generated once and cached.
    /// </summary>
    public static class Art
    {
        static readonly Dictionary<string, Texture2D> cache = new Dictionary<string, Texture2D>();

        // ================================================================== texture helpers

        delegate void Pixel(float u, float v, out float h, out Color c);

        /// <summary>Albedo + normal map from one function (u, v in [0,1), tileable if the function is).</summary>
        static Texture2D Surface(string key, int n, Pixel f, float normalStrength, out Texture2D normal, bool alpha = false)
        {
            if (cache.TryGetValue(key, out var a) && a != null) { normal = cache[key + "_n"]; return a; }
            var h = new float[n * n];
            var col = new Color[n * n];
            for (int y = 0; y < n; y++)
            for (int x = 0; x < n; x++)
            {
                f((x + 0.5f) / n, (y + 0.5f) / n, out float hh, out Color c);
                h[y * n + x] = hh;
                col[y * n + x] = c;
            }
            a = new Texture2D(n, n, TextureFormat.RGBA32, true, false) { name = key, wrapMode = TextureWrapMode.Repeat, anisoLevel = 8, filterMode = FilterMode.Trilinear };
            a.SetPixels(col);
            a.Apply(true, true);
            normal = NormalFrom(h, n, normalStrength, key + "_n");
            cache[key] = a;
            cache[key + "_n"] = normal;
            return a;
        }

        static Texture2D NormalFrom(float[] h, int n, float strength, string name)
        {
            var nc = new Color[n * n];
            for (int y = 0; y < n; y++)
            for (int x = 0; x < n; x++)
            {
                float hl = h[y * n + (x + n - 1) % n], hr = h[y * n + (x + 1) % n];
                float hd = h[((y + n - 1) % n) * n + x], hu = h[((y + 1) % n) * n + x];
                var nn = new Vector3((hl - hr) * strength, (hd - hu) * strength, 8f / n).normalized;
                nc[y * n + x] = new Color(nn.x * 0.5f + 0.5f, nn.y * 0.5f + 0.5f, nn.z * 0.5f + 0.5f, 1f);
            }
            var t = new Texture2D(n, n, TextureFormat.RGBA32, true, true) { name = name, wrapMode = TextureWrapMode.Repeat, anisoLevel = 8 };
            t.SetPixels(nc);
            t.Apply(true, true);
            return t;
        }

        static float Fbm(float u, float v, int p, int oct, int seed) => Tex.Fbm(u, v, p, oct, seed);
        static float Hash(int x, int y, int seed) => Tex.Hash(x, y, seed);
        static float Sat(float x) => Mathf.Clamp01(x);
        static float Smooth(float e0, float e1, float x) { float t = Sat((x - e0) / (e1 - e0)); return t * t * (3f - 2f * t); }

        // ================================================================== surfaces

        /// <summary>
        /// The mowing pattern: a checkerboard of light and dark (grass bent toward and away from you), with soft
        /// edges and a little patchiness. Use it as the base map at ~9 m per cell, rotated 45 degrees.
        /// </summary>
        public static Texture2D Mow => Surface("mow", 256, (float u, float v, out float h, out Color c) =>
        {
            float cx = u * 2f, cy = v * 2f;
            float ex = Mathf.Abs(cx - Mathf.Round(cx)), ey = Mathf.Abs(cy - Mathf.Round(cy));
            int cell = (Mathf.FloorToInt(cx) + Mathf.FloorToInt(cy)) & 1;
            float k = cell == 0 ? 1f : 0f;
            // blend the stripe edges a touch so they read as mowing, not paint
            float edge = Mathf.Min(ex, ey);
            if (edge < 0.04f) k = Mathf.Lerp(0.5f, k, edge / 0.04f);
            float patch = Fbm(u, v, 4, 4, 17) - 0.5f;
            var light = new Color(0.25f, 0.4f, 0.15f);
            var dark = new Color(0.17f, 0.3f, 0.1f);
            c = Color.Lerp(dark, light, k) * (1f + patch * 0.16f);
            c.a = 1f;
            h = 0f;
        }, 1f, out _);

        /// <summary>Fine grass for the detail slot: grey around 0.5 (x2 multiply is neutral), tufts and blades.</summary>
        public static Texture2D GrassDetail(out Texture2D normal) => Surface("grassDetail", 256, (float u, float v, out float h, out Color c) =>
        {
            float n1 = Fbm(u, v, 16, 3, 5), n2 = Fbm(u * 1f, v, 64, 2, 9);
            float speck = Hash((int)(u * 256), (int)(v * 256), 3);
            float g = 0.5f + (n1 - 0.5f) * 0.35f + (n2 - 0.5f) * 0.25f + (speck - 0.5f) * 0.18f;
            h = n2 * 0.6f + speck * 0.4f;
            c = new Color(g * 0.97f, g, g * 0.94f, 1f);
        }, 3f, out normal);

        /// <summary>Clay for the infield, mound and warning track: raked, with footprints and darker damp patches.</summary>
        public static Texture2D Clay(out Texture2D normal) => Surface("clay", 256, (float u, float v, out float h, out Color c) =>
        {
            float n = Fbm(u, v, 8, 4, 31);
            float fine = Hash((int)(u * 256), (int)(v * 256), 7);
            float rake = Mathf.Sin((u + Fbm(u, v, 4, 2, 3) * 0.05f) * Mathf.PI * 2f * 42f) * 0.5f + 0.5f;
            Tex.Voronoi(u, v, 10, 41, out float f1, out _, out _);
            float pebble = Sat(1f - f1 * 9f) * (Hash((int)(u * 10), (int)(v * 10), 2) > 0.6f ? 1f : 0f);
            h = rake * 0.25f + n * 0.4f + fine * 0.25f + pebble * 0.4f;
            float l = 0.92f + (n - 0.5f) * 0.3f + (fine - 0.5f) * 0.12f - rake * 0.04f;
            c = new Color(l, l, l, 1f);
        }, 2.5f, out normal);

        /// <summary>
        /// Maple court boards, 57 mm strips of random length running along v, each board its own shade, with grain,
        /// end joints and seams. The texture covers 2.4 m.
        /// </summary>
        public static Texture2D Maple(out Texture2D normal) => Surface("maple", 512, (float u, float v, out float h, out Color c) =>
        {
            const int strips = 42;
            float sx = u * strips;
            int strip = Mathf.FloorToInt(sx);
            float fx = sx - strip;
            // board joints at a random offset per strip, boards 0.6-1.2 tile-thirds long
            float off = Hash(strip, 0, 5);
            float bv = v * 3f + off * 3f;
            int board = Mathf.FloorToInt(bv);
            float fy = bv - board;
            float tone = Hash(strip, board, 11);
            float grain = Fbm(u * 6f, v * 0.5f, 8, 3, 3) * 0.6f + Mathf.Sin((v * 90f + Fbm(u, v, 8, 2, 4) * 6f + tone * 9f)) * 0.08f;
            float seam = Sat(Mathf.Min(fx, 1f - fx) * 22f);
            float joint = Sat(Mathf.Min(fy, 1f - fy) * 160f);
            var light = new Color(0.98f, 0.82f, 0.6f);
            var dark = new Color(0.82f, 0.6f, 0.38f);
            c = Color.Lerp(dark, light, 0.35f + tone * 0.55f) * (0.9f + grain * 0.18f);
            c *= Mathf.Lerp(0.6f, 1f, Mathf.Min(seam, joint));
            c.a = 1f;
            h = Mathf.Min(seam, joint) * 0.7f + grain * 0.1f;
        }, 3f, out normal);

        /// <summary>Painted concrete block (CMU), running bond: 4 blocks across, 8 courses per tile (1.6 m).</summary>
        public static Texture2D Block(out Texture2D normal) => Surface("block", 256, (float u, float v, out float h, out Color c) =>
        {
            float rv = v * 8f;
            int row = Mathf.FloorToInt(rv);
            float ru = u * 4f + (row % 2) * 0.5f;
            float fx = ru - Mathf.Floor(ru), fy = rv - row;
            float mortar = Sat(Mathf.Min(Mathf.Min(fx, 1f - fx) * 40f, Mathf.Min(fy, 1f - fy) * 20f));
            float pores = Fbm(u, v, 32, 2, 13);
            float l = 0.95f - (1f - mortar) * 0.18f + (pores - 0.5f) * 0.06f;
            c = new Color(l, l, l * 0.99f, 1f);
            h = mortar * 0.8f + pores * 0.15f;
        }, 3f, out normal);

        /// <summary>Wall padding: vinyl pads 1.2 m wide (two per tile), pillowed, with seams.</summary>
        public static Texture2D Padding(out Texture2D normal) => Surface("padding", 256, (float u, float v, out float h, out Color c) =>
        {
            float pu = u * 2f;
            float fx = pu - Mathf.Floor(pu);
            float pillow = Mathf.Sin(fx * Mathf.PI);
            float seam = Sat(Mathf.Min(fx, 1f - fx) * 30f);
            float wrinkle = Fbm(u, v, 8, 3, 21);
            h = pillow * 0.6f * seam + wrinkle * 0.1f;
            float l = 0.9f + pillow * 0.1f - (1f - seam) * 0.45f + (wrinkle - 0.5f) * 0.05f;
            c = new Color(l, l, l, 1f);
        }, 2.5f, out normal);

        /// <summary>Weathered poured concrete, light: stands, concourses, bases.</summary>
        public static Texture2D Concrete(out Texture2D normal) => Surface("concrete", 256, (float u, float v, out float h, out Color c) =>
        {
            float n = Fbm(u, v, 4, 5, 61), fine = Fbm(u, v, 64, 2, 63);
            float stain = Sat((Fbm(u, v, 2, 3, 67) - 0.55f) * 4f);
            float l = 0.82f + (n - 0.5f) * 0.18f + (fine - 0.5f) * 0.1f - stain * 0.12f;
            c = new Color(l, l * 0.99f, l * 0.97f, 1f);
            h = n * 0.3f + fine * 0.5f;
        }, 2f, out normal);

        // ================================================================== crowd

        /// <summary>
        /// A 4x4 atlas of seated spectators as seen from the field: shirts in home colours and everything else,
        /// caps, a few arms up, and two empty seats. Alpha-tested.
        /// </summary>
        public static Texture2D CrowdAtlas
        {
            get
            {
                if (cache.TryGetValue("crowd", out var t) && t != null) return t;
                const int S = 512, C = 128;
                var px = new Color[S * S];
                var shirts = new[]
                {
                    new Color(0.1f, 0.17f, 0.4f), new Color(0.75f, 0.12f, 0.12f), new Color(0.92f, 0.92f, 0.9f), new Color(0.1f, 0.17f, 0.4f),
                    new Color(0.15f, 0.15f, 0.17f), new Color(0.95f, 0.75f, 0.2f), new Color(0.3f, 0.55f, 0.8f), new Color(0.75f, 0.12f, 0.12f),
                    new Color(0.45f, 0.45f, 0.48f), new Color(0.2f, 0.5f, 0.3f), new Color(0.92f, 0.92f, 0.9f), new Color(0.6f, 0.3f, 0.55f),
                    new Color(0.1f, 0.17f, 0.4f), new Color(0.9f, 0.5f, 0.2f),
                };
                var skins = new[] { new Color(0.95f, 0.78f, 0.65f), new Color(0.78f, 0.57f, 0.42f), new Color(0.55f, 0.38f, 0.26f), new Color(0.36f, 0.24f, 0.17f) };
                var seat = new Color(0.12f, 0.2f, 0.42f);
                for (int cell = 0; cell < 16; cell++)
                {
                    int cx0 = (cell % 4) * C, cy0 = (cell / 4) * C;
                    bool empty = cell >= 14;
                    var shirt = empty ? Color.clear : shirts[cell];
                    var skin = skins[cell % 4];
                    bool cap = !empty && Hash(cell, 1, 3) > 0.5f;
                    var capC = Hash(cell, 2, 3) > 0.5f ? new Color(0.1f, 0.17f, 0.4f) : new Color(0.75f, 0.12f, 0.12f);
                    bool armUp = !empty && (cell == 3 || cell == 9);
                    float lean = (Hash(cell, 3, 3) - 0.5f) * 0.08f;
                    for (int y = 0; y < C; y++)
                    for (int x = 0; x < C; x++)
                    {
                        float u = (x + 0.5f) / C, v = (y + 0.5f) / C; // v up
                        Color col = Color.clear;
                        // seat back
                        if (Mathf.Abs(u - 0.5f) < 0.4f && v < 0.5f) col = seat * (0.75f + v * 0.5f);
                        if (!empty)
                        {
                            float bx = u - 0.5f - lean * v;
                            // torso: shoulders at 0.62, widening to the lap
                            float halfW = Mathf.Lerp(0.33f, 0.27f, Sat(v / 0.62f));
                            float sh = 0.62f - Mathf.Pow(Mathf.Abs(bx) / 0.33f, 4f) * 0.08f;
                            if (v < sh && Mathf.Abs(bx) < halfW) col = shirt * (0.7f + v * 0.5f) * (1f - Mathf.Abs(bx) * 0.6f);
                            // neck and head
                            if (Mathf.Abs(bx) < 0.06f && v > 0.58f && v < 0.68f) col = skin * 0.8f;
                            float hx = bx, hy = v - 0.77f;
                            if (hx * hx / 0.017f + hy * hy / 0.022f < 1f)
                            {
                                col = skin * (0.85f + hy * 1.5f);
                                if (hy > 0.03f) col = cap ? capC : skin * 0.35f; // cap or hair
                                if (cap && hy > 0.0f && hy < 0.035f && hx > -0.02f) col = capC * 0.8f; // brim
                            }
                            // one arm up, cheering
                            if (armUp && Mathf.Abs(u - 0.78f) < 0.05f && v > 0.5f && v < 0.98f) col = v > 0.88f ? skin : shirt * 0.9f;
                        }
                        px[(cy0 + y) * S + cx0 + x] = col;
                    }
                }
                t = new Texture2D(S, S, TextureFormat.RGBA32, true) { name = "crowd", wrapMode = TextureWrapMode.Clamp, anisoLevel = 4 };
                t.SetPixels(px);
                t.Apply(true, true);
                cache["crowd"] = t;
                return t;
            }
        }

        /// <summary>
        /// One mesh of crowd cards for a row of seats along a curve (points on the tread, outward normals).
        /// fill is the chance a seat is taken. Aisles every aisleEvery seats.
        /// </summary>
        public static void CrowdRow(List<Vector3> v, List<Vector3> n, List<Vector2> uv, List<int> t, List<Vector3> path, List<Vector3> outward,
            float spacing, float fill, int seed, int aisleEvery = 16)
        {
            float acc = spacing * 0.5f;
            int seatIndex = 0;
            for (int i = 1; i < path.Count; i++)
            {
                var a = path[i - 1];
                var b = path[i];
                float len = (b - a).magnitude;
                while (acc <= len)
                {
                    var p = Vector3.Lerp(a, b, acc / Mathf.Max(len, 1e-5f));
                    var o = Vector3.Lerp(outward[i - 1], outward[i], acc / Mathf.Max(len, 1e-5f)).normalized;
                    acc += spacing;
                    seatIndex++;
                    if (aisleEvery > 0 && seatIndex % aisleEvery == 0) continue;
                    float r = Hash(seatIndex, seed, 77);
                    int cell = r < fill ? Mathf.FloorToInt(Hash(seatIndex, seed, 78) * 14f) : 14 + (seatIndex & 1);
                    var face = -o; // toward the field
                    var right = Vector3.Cross(Vector3.up, face).normalized;
                    float w = spacing * 0.98f, h = spacing * 1.25f;
                    var jitter = right * (Hash(seatIndex, seed, 79) - 0.5f) * 0.06f;
                    int k = v.Count;
                    v.Add(p - right * w / 2 + jitter);
                    v.Add(p + right * w / 2 + jitter);
                    v.Add(p - right * w / 2 + Vector3.up * h + jitter);
                    v.Add(p + right * w / 2 + Vector3.up * h + jitter);
                    var nn = (face + Vector3.up * 0.6f).normalized;
                    n.Add(nn); n.Add(nn); n.Add(nn); n.Add(nn);
                    float cu = (cell % 4) / 4f, cv = (cell / 4) / 4f, d = 1f / 4f, pad = 0.004f;
                    uv.Add(new Vector2(cu + pad, cv + pad)); uv.Add(new Vector2(cu + d - pad, cv + pad));
                    uv.Add(new Vector2(cu + pad, cv + d - pad)); uv.Add(new Vector2(cu + d - pad, cv + d - pad));
                    t.Add(k); t.Add(k + 2); t.Add(k + 1);
                    t.Add(k + 1); t.Add(k + 2); t.Add(k + 3);
                }
                acc -= len;
            }
        }

        public static Mesh MakeMesh(string name, List<Vector3> v, List<Vector3> n, List<Vector2> uv, List<int> t, List<Color> col = null)
        {
            var m = new Mesh { name = name, indexFormat = IndexFormat.UInt32 };
            m.SetVertices(v);
            if (n != null) m.SetNormals(n);
            m.SetUVs(0, uv);
            if (col != null) m.SetColors(col);
            m.SetTriangles(t, 0);
            if (n == null) m.RecalculateNormals();
            m.RecalculateTangents();
            m.RecalculateBounds();
            return m;
        }

        // ================================================================== sweeps

        /// <summary>
        /// Sweeps a 2D profile (outward offset, height) along a path on the ground with outward normals. Faces point
        /// to the left of the profile's direction of travel when walking the path forward: a profile that goes out
        /// and up (stairs) faces up and toward the field. Hard edges between profile segments; u is metres along each
        /// profile line, v is metres along the profile (or vScale per segment if given).
        /// </summary>
        public static Mesh Sweep(string name, List<Vector3> path, List<Vector3> outward, Vector2[] profile, float[] vAt = null)
        {
            var v = new List<Vector3>();
            var uv = new List<Vector2>();
            var t = new List<int>();
            int P = path.Count;
            if (vAt == null)
            {
                vAt = new float[profile.Length];
                for (int j = 1; j < profile.Length; j++) vAt[j] = vAt[j - 1] + (profile[j] - profile[j - 1]).magnitude;
            }
            for (int j = 0; j < profile.Length - 1; j++)
            {
                int start = v.Count;
                float ua = 0f, ub = 0f;
                for (int i = 0; i < P; i++)
                {
                    var a = path[i] + outward[i] * profile[j].x + Vector3.up * profile[j].y;
                    var b = path[i] + outward[i] * profile[j + 1].x + Vector3.up * profile[j + 1].y;
                    if (i > 0)
                    {
                        ua += (a - v[v.Count - 2]).magnitude;
                        ub += (b - v[v.Count - 1]).magnitude;
                    }
                    v.Add(a); v.Add(b);
                    uv.Add(new Vector2(ua, vAt[j])); uv.Add(new Vector2(ub, vAt[j + 1]));
                }
                for (int i = 0; i < P - 1; i++)
                {
                    int a0 = start + i * 2, b0 = a0 + 1, a1 = a0 + 2, b1 = a0 + 3;
                    t.Add(a0); t.Add(a1); t.Add(b0);
                    t.Add(a1); t.Add(b1); t.Add(b0);
                }
            }
            return MakeMesh(name, v, null, uv, t);
        }

        /// <summary>The flat end cap of a swept profile (a staircase seen side-on), closed down to the ground.</summary>
        public static Mesh ProfileCap(Vector3 origin, Vector3 outward, Vector2[] profile, bool flip, float ground = 0f)
        {
            var v = new List<Vector3>();
            var uv = new List<Vector2>();
            var t = new List<int>();
            var last = profile[profile.Length - 1];
            var corner = new Vector2(last.x, ground);
            v.Add(origin + outward * corner.x + Vector3.up * corner.y);
            uv.Add(new Vector2(corner.x, corner.y));
            var pts = new List<Vector2> { new Vector2(profile[0].x, ground) };
            pts.AddRange(profile);
            foreach (var p in pts) { v.Add(origin + outward * p.x + Vector3.up * p.y); uv.Add(new Vector2(p.x, p.y)); }
            for (int i = 1; i < pts.Count; i++)
            {
                if (flip) { t.Add(0); t.Add(i + 1); t.Add(i); }
                else { t.Add(0); t.Add(i); t.Add(i + 1); }
            }
            return MakeMesh("cap", v, null, uv, t);
        }

        /// <summary>A stair profile: rows of (tread, riser), starting at (o0, h0).</summary>
        public static Vector2[] Stairs(float o0, float h0, int rows, float tread, float rise, out float[] vAt)
        {
            var p = new List<Vector2>();
            var vv = new List<float>();
            float o = o0, h = h0;
            for (int r = 0; r < rows; r++)
            {
                p.Add(new Vector2(o, h)); vv.Add(r);
                p.Add(new Vector2(o + tread, h)); vv.Add(r + 0.45f);
                h += rise;
                o += tread;
            }
            p.Add(new Vector2(o, h)); vv.Add(rows);
            vAt = vv.ToArray();
            return p.ToArray();
        }

        /// <summary>Points of a path offset outward (for crowd rows and railings).</summary>
        public static List<Vector3> Offset(List<Vector3> path, List<Vector3> outward, float o, float h)
        {
            var r = new List<Vector3>(path.Count);
            for (int i = 0; i < path.Count; i++) r.Add(path[i] + outward[i] * o + Vector3.up * h);
            return r;
        }

        // ================================================================== light

        /// <summary>
        /// A faint additive light cone (haze in the beam) from apex along dir. Vertex alpha fades to the base and
        /// to the silhouette edge, so it reads as a soft shaft from any side.
        /// </summary>
        public static GameObject Cone(Transform parent, Vector3 apex, Vector3 dir, float length, float radius, Color tint, int seg = 20)
        {
            var v = new List<Vector3>();
            var uv = new List<Vector2>();
            var col = new List<Color>();
            var t = new List<int>();
            var q = Quaternion.LookRotation(dir);
            const int rings = 6;
            for (int r = 0; r <= rings; r++)
            {
                float k = r / (float)rings;
                for (int s = 0; s <= seg; s++)
                {
                    float a = s / (float)seg * Mathf.PI * 2f;
                    v.Add(apex + q * new Vector3(Mathf.Cos(a) * radius * k, Mathf.Sin(a) * radius * k, length * k));
                    uv.Add(new Vector2(0.5f, 0.5f));
                    float fade = Mathf.Sin(k * Mathf.PI * 0.5f + 0.25f) * (1f - k) * (1f - k * 0.3f);
                    col.Add(new Color(1, 1, 1, Sat(fade)));
                    if (r < rings && s < seg)
                    {
                        int i0 = r * (seg + 1) + s;
                        t.Add(i0); t.Add(i0 + seg + 1); t.Add(i0 + 1);
                        t.Add(i0 + 1); t.Add(i0 + seg + 1); t.Add(i0 + seg + 2);
                    }
                }
            }
            var mesh = MakeMesh("cone", v, null, uv, t, col);
            var m = Mat.Additive(tint, WhiteTex);
            return Build.Mesh(mesh, parent, Vector3.zero, m, default, null, false);
        }

        /// <summary>
        /// A shaft of light from a window (centre a, width along side) to where it lands (b): two crossed additive
        /// planes, brightest in the middle, fading at both ends and both edges. Reads as dust in the sun.
        /// </summary>
        public static GameObject Beam(Transform parent, Vector3 a, Vector3 b, Vector3 side, float width, float depth, Color tint)
        {
            var v = new List<Vector3>(); var uv = new List<Vector2>(); var col = new List<Color>(); var t = new List<int>();
            var along = (b - a);
            var across2 = Vector3.Cross(along.normalized, side).normalized * depth;
            foreach (var ax in new[] { side.normalized * width, across2 })
            {
                const int L = 6, W = 4;
                int start = v.Count;
                for (int i = 0; i <= L; i++)
                    for (int j = 0; j <= W; j++)
                    {
                        float fi = i / (float)L, fj = j / (float)W;
                        v.Add(a + along * fi + ax * (fj - 0.5f));
                        uv.Add(new Vector2(0.5f, 0.5f));
                        float ends = Mathf.Sin(fi * Mathf.PI) * (1f - fi * 0.35f);
                        float edge = Mathf.Sin(fj * Mathf.PI);
                        col.Add(new Color(1, 1, 1, ends * edge));
                        if (i < L && j < W)
                        {
                            int k = start + i * (W + 1) + j;
                            t.Add(k); t.Add(k + W + 1); t.Add(k + 1);
                            t.Add(k + 1); t.Add(k + W + 1); t.Add(k + W + 2);
                        }
                    }
            }
            var mesh = MakeMesh("beam", v, null, uv, t, col);
            return Build.Mesh(mesh, parent, Vector3.zero, Mat.Additive(tint, WhiteTex), default, null, false);
        }

        static Texture2D white;
        static Texture2D WhiteTex
        {
            get
            {
                if (white != null) return white;
                white = new Texture2D(4, 4, TextureFormat.RGBA32, false);
                var px = new Color[16];
                for (int i = 0; i < 16; i++) px[i] = Color.white;
                white.SetPixels(px);
                white.Apply();
                return white;
            }
        }

        /// <summary>A glow sprite: an additive soft disc facing dir (static, aimed at where the players are).</summary>
        public static GameObject Halo(Transform parent, Vector3 pos, Vector3 facing, float size, Color c)
        {
            var g = Build.Prim(PrimitiveType.Quad, parent, pos, Vector3.one * size, Mat.Additive(c, Tex.SoftDot), default, false);
            g.transform.rotation = Quaternion.LookRotation(-facing);
            return g;
        }

        /// <summary>A soft dark contact shadow on the ground (stands in for AO under props and people).</summary>
        public static GameObject Blob(Transform parent, Vector3 pos, Vector2 size, float strength = 0.55f, float yaw = 0f)
        {
            var m = BlobMat(strength);
            var g = Build.Prim(PrimitiveType.Quad, parent, pos + Vector3.up * 0.012f, new Vector3(size.x, size.y, 1f), m, new Vector3(90, yaw, 0), false);
            return g;
        }

        static readonly Dictionary<int, Material> blobMats = new Dictionary<int, Material>();
        static Material BlobMat(float strength)
        {
            int k = Mathf.RoundToInt(strength * 20f);
            if (blobMats.TryGetValue(k, out var m) && m != null) return m;
            m = Mat.AlphaBlend(new Color(0, 0, 0, strength * 2f), Tex.SoftDot);
            blobMats[k] = m;
            return m;
        }

        // ================================================================== sky

        /// <summary>
        /// A night sky over a city: deep blue to a warm light-polluted horizon, stars, and a downtown skyline with lit
        /// windows and red beacons, centred on the bearing given (degrees, 0 = +z).
        /// </summary>
        static Cubemap nightSky;

        public static Cubemap NightSky(float skylineBearing, int size = 512)
        {
            // built once per run (about a second of CPU), under the fade, and kept for later visits
            if (nightSky != null) return nightSky;
            var cube = nightSky = new Cubemap(size, TextureFormat.RGBAHalf, true) { name = "nightSky", filterMode = FilterMode.Trilinear };
            var px = new Color[size * size];
            for (int face = 0; face < 6; face++)
            {
                for (int y = 0; y < size; y++)
                for (int x = 0; x < size; x++)
                {
                    float a = 2f * (x + 0.5f) / size - 1f, b = 2f * (y + 0.5f) / size - 1f;
                    Vector3 d;
                    switch ((CubemapFace)face)
                    {
                        case CubemapFace.PositiveX: d = new Vector3(1, -b, -a); break;
                        case CubemapFace.NegativeX: d = new Vector3(-1, -b, a); break;
                        case CubemapFace.PositiveY: d = new Vector3(a, 1, b); break;
                        case CubemapFace.NegativeY: d = new Vector3(a, -1, -b); break;
                        case CubemapFace.PositiveZ: d = new Vector3(a, -b, 1); break;
                        default: d = new Vector3(-a, -b, -1); break;
                    }
                    px[y * size + x] = NightColor(d.normalized, skylineBearing);
                }
                cube.SetPixels(px, (CubemapFace)face);
            }
            cube.Apply(true, true);
            return cube;
        }

        static Color NightColor(Vector3 d, float skylineBearing)
        {
            float el = Mathf.Asin(Mathf.Clamp(d.y, -1f, 1f)) * Mathf.Rad2Deg;
            float az = Mathf.Atan2(d.x, d.z) * Mathf.Rad2Deg;
            if (el < -2f) return new Color(0.012f, 0.012f, 0.016f);
            float e = Mathf.Max(el, 0f);
            // gradient: zenith navy -> horizon blue-grey, plus warm city glow low down, strongest toward downtown
            var zen = new Color(0.006f, 0.01f, 0.03f);
            var hor = new Color(0.04f, 0.06f, 0.11f);
            var c = Color.Lerp(hor, zen, Mathf.Pow(Sat(e / 70f), 0.55f));
            float toCity = Mathf.Cos((Mathf.DeltaAngle(az, skylineBearing)) * Mathf.Deg2Rad) * 0.5f + 0.5f;
            c += new Color(0.16f, 0.09f, 0.05f) * Mathf.Exp(-e / 6f) * (0.35f + 0.65f * toCity);
            c += new Color(0.06f, 0.05f, 0.06f) * Mathf.Exp(-e / 20f);
            // thin high clouds catching the glow
            float cl = Fbm(az / 360f + 0.5f, Sat(e / 40f) * 0.5f, 6, 4, 81);
            c += new Color(0.05f, 0.035f, 0.03f) * Sat((cl - 0.55f) * 4f) * Sat(1f - e / 45f) * Sat(e / 3f);

            // stars: brighter higher up, washed out near the horizon
            if (e > 6f)
            {
                var g = d * 700f;
                int gx = Mathf.FloorToInt(g.x), gy = Mathf.FloorToInt(g.y), gz = Mathf.FloorToInt(g.z);
                float s = Hash(gx * 73 + gz, gy, 5);
                if (s > 0.9993f)
                {
                    float mag = (s - 0.9993f) / 0.0007f;
                    c += new Color(0.9f, 0.92f, 1f) * (0.12f + mag * mag * 0.9f) * Sat((e - 6f) / 20f);
                }
            }

            // the skyline: buildings within +-70 deg of downtown, tallest in the middle
            float rel = Mathf.DeltaAngle(skylineBearing, az);
            if (Mathf.Abs(rel) < 75f && el > -2f)
            {
                float bw = 1.6f; // degrees per building slot
                int slot = Mathf.FloorToInt((rel + 200f) / bw);
                float local = (rel + 200f) / bw - slot;
                float centre = Mathf.Exp(-rel * rel / (2f * 22f * 22f));
                float hRand = Hash(slot, 0, 91);
                float top = 1.0f + hRand * 2.5f + centre * (2f + Hash(slot, 1, 91) * 7.5f);
                // set-backs: narrower crown on the tall ones
                bool crown = top > 6f && el > top - 1.2f && Mathf.Abs(local - 0.5f) > 0.28f;
                float gap = Hash(slot, 2, 91) < 0.18f ? 0.35f : 0.06f;
                bool inBuilding = el < top && local > gap && local < 1f - gap * 0.5f && !crown;
                if (inBuilding)
                {
                    var bc = new Color(0.014f, 0.017f, 0.026f) + new Color(0.03f, 0.02f, 0.015f) * Sat(1f - el / 3f);
                    // window grid
                    int wx = Mathf.FloorToInt(local * 6f), wy = Mathf.FloorToInt(el * 4.5f);
                    float wfx = local * 6f - wx, wfy = el * 4.5f - wy;
                    if (wfx > 0.25f && wfx < 0.75f && wfy > 0.3f && wfy < 0.75f && Hash(slot * 13 + wx, wy, 92) > 0.72f)
                    {
                        float warm = Hash(slot * 13 + wx, wy, 93);
                        bc += Color.Lerp(new Color(1f, 0.75f, 0.45f), new Color(0.75f, 0.85f, 1f), warm > 0.7f ? 1f : 0f) * 0.55f;
                    }
                    // aircraft beacons on the tall ones
                    if (top > 7f && Mathf.Abs(local - 0.5f) < 0.06f && Mathf.Abs(el - (top - 0.15f)) < 0.12f) bc = new Color(2.5f, 0.1f, 0.05f);
                    return bc;
                }
            }
            return c;
        }

        // ================================================================== reflections and batching

        /// <summary>
        /// One reflection probe for the area, rendered once after the venue is built (realtime, by script): glossy
        /// floors, metal and glass get real reflections of the room for the cost of a single capture at load.
        /// </summary>
        public static ReflectionProbe Probe(Transform root, Vector3 center, Vector3 size, bool boxProjection, float intensity = 1f, int resolution = 256)
        {
            var go = new GameObject("Reflections");
            go.transform.SetParent(root, false);
            go.transform.localPosition = center;
            var p = go.AddComponent<ReflectionProbe>();
            p.mode = ReflectionProbeMode.Realtime;
            p.refreshMode = ReflectionProbeRefreshMode.ViaScripting;
            p.timeSlicingMode = ReflectionProbeTimeSlicingMode.NoTimeSlicing;
            p.size = size;
            p.boxProjection = boxProjection;
            p.resolution = resolution;
            p.hdr = true;
            p.intensity = intensity;
            p.importance = 1;
            p.nearClipPlane = 0.1f;
            p.farClipPlane = 400f;
            p.clearFlags = ReflectionProbeClearFlags.Skybox;
            return p;
        }

        /// <summary>
        /// Combines every static renderer under root into static batches (one draw per material per batch),
        /// skipping anything under the given live transforms (moving parts, animated materials, the venue's own
        /// dynamic objects). Returns the number of renderers batched.
        /// </summary>
        public static int Batch(Transform root, params Transform[] live)
        {
            var list = new List<GameObject>();
            foreach (var mf in root.GetComponentsInChildren<MeshFilter>(true))
            {
                var r = mf.GetComponent<MeshRenderer>();
                if (r == null || mf.sharedMesh == null) continue;
                bool skip = false;
                foreach (var l in live) if (l != null && mf.transform.IsChildOf(l)) { skip = true; break; }
                if (skip) continue;
                if (r.sharedMaterial != null && r.sharedMaterial.renderQueue >= 3000) continue; // transparents keep their sort order
                list.Add(mf.gameObject);
            }
            StaticBatchingUtility.Combine(list.ToArray(), root.gameObject);
            return list.Count;
        }
    }
}
