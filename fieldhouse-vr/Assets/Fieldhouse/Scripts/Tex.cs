using System.Collections.Generic;
using UnityEngine;

namespace Fieldhouse
{
    public enum Surf { None, Stone, Flagstone, Planks, Wood, Metal, Bronze, Cloth, Lacquer, Ground, Water, Leather, Rope, Paper, Bark, Hardwood, Grass, Clay, Pebble, Turf, Mesh }

    /// <summary>
    /// Procedural, tileable surface textures (albedo + tangent-space normal) generated at startup.
    /// Albedo is mostly luminance so one texture serves many tints; the material color does the rest.
    /// </summary>
    public static class Tex
    {
        const int N = 256;
        static readonly Dictionary<Surf, Texture2D> albedo = new Dictionary<Surf, Texture2D>();
        static readonly Dictionary<Surf, Texture2D> normal = new Dictionary<Surf, Texture2D>();
        static Texture2D softDot, streak, ring, petal, band;

        public static Texture2D Albedo(Surf s) { Ensure(s); return albedo[s]; }
        public static Texture2D Normal(Surf s) { Ensure(s); return normal[s]; }

        // ------------------------------------------------------------------ noise

        internal static float Hash(int x, int y, int seed)
        {
            unchecked
            {
                int h = x * 374761393 + y * 668265263 + seed * 1442695041;
                h = (h ^ (h >> 13)) * 1274126177;
                return ((h ^ (h >> 16)) & 0x7fffffff) / (float)0x7fffffff;
            }
        }

        /// <summary>Tileable value noise with integer period p over the unit square.</summary>
        internal static float Value(float u, float v, int p, int seed)
        {
            float x = u * p, y = v * p;
            int x0 = Mathf.FloorToInt(x), y0 = Mathf.FloorToInt(y);
            float fx = x - x0, fy = y - y0;
            fx = fx * fx * (3 - 2 * fx);
            fy = fy * fy * (3 - 2 * fy);
            int X0 = ((x0 % p) + p) % p, Y0 = ((y0 % p) + p) % p, X1 = (X0 + 1) % p, Y1 = (Y0 + 1) % p;
            float a = Hash(X0, Y0, seed), b = Hash(X1, Y0, seed), c = Hash(X0, Y1, seed), d = Hash(X1, Y1, seed);
            return Mathf.Lerp(Mathf.Lerp(a, b, fx), Mathf.Lerp(c, d, fx), fy);
        }

        internal static float Fbm(float u, float v, int p, int oct, int seed, float gain = 0.5f)
        {
            float sum = 0, amp = 1, norm = 0;
            for (int i = 0; i < oct; i++)
            {
                sum += Value(u, v, p, seed + i * 31) * amp;
                norm += amp;
                amp *= gain;
                p *= 2;
            }
            return sum / norm;
        }

        /// <summary>Tileable Voronoi: distance to nearest and second-nearest cell point, plus the cell id.</summary>
        internal static void Voronoi(float u, float v, int p, int seed, out float f1, out float f2, out float id)
        {
            float x = u * p, y = v * p;
            int cx = Mathf.FloorToInt(x), cy = Mathf.FloorToInt(y);
            f1 = f2 = 9f;
            id = 0;
            for (int j = -1; j <= 1; j++)
            for (int i = -1; i <= 1; i++)
            {
                int gx = cx + i, gy = cy + j;
                int wx = ((gx % p) + p) % p, wy = ((gy % p) + p) % p;
                float px = gx + 0.15f + 0.7f * Hash(wx, wy, seed);
                float py = gy + 0.15f + 0.7f * Hash(wx, wy, seed + 7);
                float d = Mathf.Sqrt((px - x) * (px - x) + (py - y) * (py - y));
                if (d < f1) { f2 = f1; f1 = d; id = Hash(wx, wy, seed + 99); }
                else if (d < f2) f2 = d;
            }
        }

        // ------------------------------------------------------------------ surfaces

        static void Ensure(Surf s)
        {
            if (albedo.ContainsKey(s)) return;
            var h = new float[N * N];
            var col = new Color[N * N];
            for (int y = 0; y < N; y++)
            for (int x = 0; x < N; x++)
            {
                float u = (x + 0.5f) / N, v = (y + 0.5f) / N;
                Sample(s, u, v, out float height, out Color c);
                h[y * N + x] = height;
                col[y * N + x] = c;
            }

            var a = new Texture2D(N, N, TextureFormat.RGBA32, true, false) { name = s + "_albedo", wrapMode = TextureWrapMode.Repeat, anisoLevel = 4 };
            a.SetPixels(col);
            a.Apply(true, true);
            albedo[s] = a;

            float strength = s == Surf.Water ? 2.5f : s == Surf.Metal || s == Surf.Lacquer ? 1.5f : 4f;
            var nc = new Color[N * N];
            for (int y = 0; y < N; y++)
            for (int x = 0; x < N; x++)
            {
                float hl = h[y * N + (x + N - 1) % N], hr = h[y * N + (x + 1) % N];
                float hd = h[((y + N - 1) % N) * N + x], hu = h[((y + 1) % N) * N + x];
                var n = new Vector3((hl - hr) * strength, (hd - hu) * strength, 1f / N * 8f).normalized;
                // RGB with A=1 decodes correctly through URP's RG-or-AG unpacking on every platform.
                nc[y * N + x] = new Color(n.x * 0.5f + 0.5f, n.y * 0.5f + 0.5f, n.z * 0.5f + 0.5f, 1f);
            }
            var nm = new Texture2D(N, N, TextureFormat.RGBA32, true, true) { name = s + "_normal", wrapMode = TextureWrapMode.Repeat, anisoLevel = 4 };
            nm.SetPixels(nc);
            nm.Apply(true, true);
            normal[s] = nm;
        }

        static void Sample(Surf s, float u, float v, out float h, out Color c)
        {
            switch (s)
            {
                case Surf.Stone:
                {
                    float n = Fbm(u, v, 4, 5, 1);
                    Voronoi(u, v, 6, 3, out float f1, out float f2, out _);
                    float crack = Mathf.Clamp01(1f - (f2 - f1) * 9f);
                    h = n * 0.8f - crack * 0.35f + Fbm(u, v, 32, 2, 5) * 0.15f;
                    float l = 0.72f + n * 0.4f - crack * 0.3f + (Hash((int)(u * 512), (int)(v * 512), 9) - 0.5f) * 0.06f;
                    c = new Color(l, l * 0.98f, l * 0.95f);
                    break;
                }
                case Surf.Flagstone:
                {
                    Voronoi(u, v, 5, 11, out float f1, out float f2, out float id);
                    float edge = f2 - f1;
                    float grout = Mathf.Clamp01(1f - edge * 7f);
                    float n = Fbm(u, v, 8, 4, 2);
                    h = 0.6f + n * 0.35f - Mathf.Pow(grout, 1.5f) * 0.6f;
                    float l = (0.68f + id * 0.3f) * (0.85f + n * 0.3f) * (1f - grout * 0.55f);
                    float moss = Mathf.Clamp01((Fbm(u, v, 4, 3, 17) - 0.55f) * 4f) * grout;
                    c = Color.Lerp(new Color(l, l * 0.97f, l * 0.93f), new Color(0.35f, 0.45f, 0.25f), moss * 0.8f);
                    break;
                }
                case Surf.Planks:
                {
                    const int boards = 6;
                    float bu = u * boards;
                    int bi = Mathf.FloorToInt(bu);
                    float fu = bu - bi;
                    float off = Hash(bi, 0, 4);
                    float vv = (v + off) % 1f;
                    float seam = Mathf.Clamp01(1f - Mathf.Min(fu, 1f - fu) * 40f);
                    float joint = Mathf.Clamp01(1f - Mathf.Abs(vv - 0.5f) * 120f);
                    float grain = Mathf.Sin((fu * 9f + Fbm(fu * 0.2f, vv, 4, 3, bi) * 6f + vv * 2f) * 6.28f) * 0.5f + 0.5f;
                    float n = Fbm(u, v, 16, 3, 8);
                    h = 0.7f + grain * 0.08f + n * 0.1f - (seam + joint) * 0.5f;
                    float l = (0.72f + Hash(bi, 1, 5) * 0.3f) * (0.82f + grain * 0.18f) * (1f - (seam + joint) * 0.6f);
                    c = new Color(l, l * 0.92f, l * 0.84f);
                    break;
                }
                case Surf.Wood:
                case Surf.Bark:
                {
                    float warp = Fbm(u, v, 4, 3, 21) * 3f;
                    float grain = Mathf.Sin((u * 24f + warp) * 6.28f) * 0.5f + 0.5f;
                    float n = Fbm(u, v, 16, 3, 22);
                    if (s == Surf.Bark)
                    {
                        float ridge = Mathf.Abs(Fbm(u * 1f, v, 6, 4, 23) * 2f - 1f);
                        h = 1f - ridge;
                        float l = 0.5f + h * 0.5f;
                        c = new Color(l, l * 0.92f, l * 0.85f);
                        break;
                    }
                    h = grain * 0.15f + n * 0.2f;
                    float lw = 0.78f + grain * 0.2f + n * 0.1f;
                    c = new Color(lw, lw * 0.93f, lw * 0.86f);
                    break;
                }
                case Surf.Metal:
                {
                    float brush = Fbm(u * 0.25f, v, 64, 2, 31) * 0.5f + Fbm(u, v, 8, 3, 32) * 0.5f;
                    float scratch = 0f;
                    for (int i = 0; i < 6; i++)
                    {
                        float a = Hash(i, 0, 33) * 6.28f, o = Hash(i, 1, 33);
                        float d = Mathf.Abs(((u * Mathf.Cos(a) + v * Mathf.Sin(a) + o) * 7f) % 1f - 0.5f);
                        scratch = Mathf.Max(scratch, Mathf.Clamp01(1f - d * 300f) * Hash(i, 2, 33));
                    }
                    float dirt = Mathf.Clamp01((Fbm(u, v, 4, 4, 34) - 0.45f) * 2.5f);
                    h = brush * 0.3f - scratch * 0.2f;
                    float l = 0.8f + brush * 0.2f + scratch * 0.15f - dirt * 0.35f;
                    c = new Color(l, l, l * 1.02f);
                    break;
                }
                case Surf.Bronze:
                {
                    float n = Fbm(u, v, 4, 5, 41);
                    float patina = Mathf.Clamp01((Fbm(u, v, 6, 4, 42) - 0.5f) * 3f);
                    h = n * 0.4f + patina * 0.2f;
                    var bronze = new Color(0.9f + n * 0.2f, 0.85f + n * 0.15f, 0.8f);
                    c = Color.Lerp(bronze, new Color(0.55f, 0.95f, 0.85f), patina * 0.7f);
                    break;
                }
                case Surf.Cloth:
                {
                    float wu = Mathf.Sin(u * 6.28f * 96f), wv = Mathf.Sin(v * 6.28f * 96f);
                    float weave = (wu * 0.5f + 0.5f) * (wv > 0 ? 1f : 0.6f);
                    float n = Fbm(u, v, 8, 4, 51);
                    h = weave * 0.15f + n * 0.25f;
                    float l = 0.8f + n * 0.25f + weave * 0.08f;
                    c = new Color(l, l, l);
                    break;
                }
                case Surf.Lacquer:
                {
                    float wear = Mathf.Clamp01((Fbm(u, v, 8, 4, 61) - 0.62f) * 5f);
                    h = Fbm(u, v, 32, 2, 62) * 0.05f - wear * 0.1f;
                    float l = 1f - wear * 0.45f;
                    c = new Color(l, l * (1f - wear * 0.2f), l * (1f - wear * 0.3f));
                    break;
                }
                case Surf.Ground:
                {
                    float n = Fbm(u, v, 4, 5, 71);
                    float pebbles = 0f;
                    Voronoi(u, v, 24, 72, out float f1, out _, out float id);
                    if (id > 0.6f) pebbles = Mathf.Clamp01(1f - f1 * 3f);
                    h = n * 0.5f + pebbles * 0.4f;
                    var dirt = new Color(0.62f + n * 0.2f, 0.55f + n * 0.15f, 0.45f);
                    var grass = new Color(0.4f, 0.52f, 0.28f);
                    float g = Mathf.Clamp01((Fbm(u, v, 3, 4, 73) - 0.45f) * 3f);
                    c = Color.Lerp(dirt, grass, g * 0.7f) * (0.9f + pebbles * 0.2f);
                    break;
                }
                case Surf.Water:
                {
                    h = 0f;
                    for (int i = 0; i < 6; i++)
                    {
                        int kx = 1 + (int)(Hash(i, 0, 81) * 5), ky = (int)(Hash(i, 1, 81) * 7) - 3;
                        h += Mathf.Sin((u * kx + v * ky) * 6.28f + Hash(i, 2, 81) * 6.28f) / (i + 2);
                    }
                    h += Fbm(u, v, 16, 3, 82) * 0.6f;
                    c = Color.white;
                    break;
                }
                case Surf.Leather:
                {
                    Voronoi(u, v, 32, 91, out float f1, out float f2, out _);
                    float wr = Mathf.Clamp01(1f - (f2 - f1) * 4f);
                    float n = Fbm(u, v, 8, 3, 92);
                    h = n * 0.3f - wr * 0.3f;
                    float l = 0.75f + n * 0.3f - wr * 0.15f;
                    c = new Color(l, l * 0.92f, l * 0.85f);
                    break;
                }
                case Surf.Rope:
                {
                    float t = (u * 8f + v * 8f) % 1f;
                    float strand = Mathf.Sin(t * 6.28f) * 0.5f + 0.5f;
                    float n = Fbm(u, v, 32, 2, 101);
                    h = strand * 0.6f + n * 0.2f;
                    float l = 0.7f + strand * 0.3f;
                    c = new Color(l, l * 0.95f, l * 0.82f);
                    break;
                }
                case Surf.Paper:
                {
                    float fib = Fbm(u * 0.3f, v, 64, 3, 111) * 0.5f + Fbm(u, v, 16, 3, 112) * 0.5f;
                    h = fib * 0.2f;
                    float l = 0.9f + fib * 0.1f;
                    c = new Color(l, l * 0.97f, l * 0.9f);
                    break;
                }
                case Surf.Hardwood:
                {
                    // maple strip flooring: narrow boards, staggered butt joints, a soft satin grain
                    const int strips = 16;
                    float bu = u * strips;
                    int bi = Mathf.FloorToInt(bu);
                    float fu = bu - bi;
                    float vv = (v * 2f + Hash(bi, 0, 121)) % 1f;
                    float seam = Mathf.Clamp01(1f - Mathf.Min(fu, 1f - fu) * 30f);
                    float joint = Mathf.Clamp01(1f - Mathf.Abs(vv - 0.5f) * 200f);
                    float grain = Mathf.Sin((vv * 3f + Fbm(fu * 0.3f, vv, 4, 3, bi + 3) * 4f + fu * 1.5f) * 6.28f * 3f) * 0.5f + 0.5f;
                    h = 0.8f + grain * 0.03f - (seam + joint) * 0.3f;
                    float l = (0.86f + Hash(bi, 7, 122) * 0.14f) * (0.9f + grain * 0.1f) * (1f - (seam + joint) * 0.35f);
                    c = new Color(l, l * 0.9f, l * 0.76f);
                    break;
                }
                case Surf.Grass:
                case Surf.Turf:
                {
                    float n = Fbm(u, v, 8, 4, 131);
                    float blades = Fbm(u, v * 0.25f, 128, 2, 132);
                    // mowing stripes only on the field grass, in wide bands
                    float stripe = s == Surf.Grass ? (Mathf.Sin(u * 6.28f * 2f) > 0 ? 1f : 0.86f) : 1f;
                    h = blades * 0.5f + n * 0.2f;
                    float l = (0.72f + n * 0.25f + blades * 0.12f) * stripe;
                    c = new Color(l * 0.95f, l, l * 0.9f);
                    break;
                }
                case Surf.Clay:
                {
                    float n = Fbm(u, v, 6, 5, 141);
                    Voronoi(u, v, 40, 142, out float f1, out _, out float id);
                    float grit = id > 0.7f ? Mathf.Clamp01(1f - f1 * 3f) : 0f;
                    float rake = Mathf.Sin((v + n * 0.05f) * 6.28f * 24f) * 0.5f + 0.5f;
                    h = n * 0.4f + grit * 0.3f + rake * 0.08f;
                    float l = 0.82f + n * 0.25f + grit * 0.1f - rake * 0.04f;
                    c = new Color(l, l * 0.93f, l * 0.88f);
                    break;
                }
                case Surf.Pebble:
                {
                    // basketball leather: dense pebbles
                    Voronoi(u, v, 48, 151, out float f1, out float f2, out _);
                    float bump = Mathf.Clamp01(1f - f1 * 1.6f);
                    h = bump * 0.6f;
                    float l = 0.8f + bump * 0.2f;
                    c = new Color(l, l, l);
                    break;
                }
                case Surf.Mesh:
                {
                    // chain-link / netting: diamond grid of cords, the gaps dark (tinted by the material)
                    float a = (u + v) * 12f, b = (u - v) * 12f;
                    float da = Mathf.Abs(a - Mathf.Round(a)), db = Mathf.Abs(b - Mathf.Round(b));
                    float cord = Mathf.Clamp01(1f - Mathf.Min(da, db) * 12f);
                    h = cord;
                    float l = 0.25f + cord * 0.75f;
                    c = new Color(l, l, l);
                    break;
                }
                default:
                    h = 0;
                    c = Color.white;
                    break;
            }
        }

        // ------------------------------------------------------------------ particle sprites

        public static Texture2D SoftDot => softDot != null ? softDot : softDot = Sprite(64, (x, y) =>
        {
            float d = Mathf.Sqrt(x * x + y * y);
            float a = Mathf.Clamp01(1f - d);
            return a * a;
        });

        public static Texture2D Streak => streak != null ? streak : streak = Sprite(64, (x, y) =>
        {
            float a = Mathf.Clamp01(1f - Mathf.Abs(x) * 1.0f) * Mathf.Clamp01(1f - Mathf.Abs(y) * 4f);
            return a * a;
        });

        public static Texture2D Ring => ring != null ? ring : ring = Sprite(128, (x, y) =>
        {
            float d = Mathf.Sqrt(x * x + y * y);
            float a = Mathf.Clamp01(1f - Mathf.Abs(d - 0.8f) * 6f);
            return a * a;
        });

        /// <summary>A wide soft-edged band for banners behind big text.</summary>
        public static Texture2D Band => band != null ? band : band = Sprite(128, (x, y) =>
        {
            float ex = Mathf.Clamp01((1f - Mathf.Abs(x)) * 3f);
            float ey = 1f - y * y;
            return ex * ex * ey * ey;
        });

        public static Texture2D Petal => petal != null ? petal : petal = Sprite(32, (x, y) =>
        {
            float d = (x * x) / 0.35f + (y * y) / 0.9f;
            return Mathf.Clamp01((1f - d) * 3f);
        });

        /// <summary>Tileable netting: a diamond grid of cords on a transparent background (cages, hoop nets, rebounders).</summary>
        public static Texture2D Netting
        {
            get
            {
                if (netting != null) return netting;
                const int S = 64;
                netting = new Texture2D(S, S, TextureFormat.RGBA32, true) { wrapMode = TextureWrapMode.Repeat, name = "netting", anisoLevel = 4 };
                var px = new Color[S * S];
                for (int y = 0; y < S; y++)
                for (int x = 0; x < S; x++)
                {
                    float u = (x + 0.5f) / S, v = (y + 0.5f) / S;
                    float a = (u + v) * 2f, b = (u - v) * 2f;
                    float da = Mathf.Abs(a - Mathf.Round(a)), db = Mathf.Abs(b - Mathf.Round(b));
                    float cord = Mathf.Clamp01(1f - Mathf.Min(da, db) * 22f);
                    px[y * S + x] = new Color(1, 1, 1, cord);
                }
                netting.SetPixels(px);
                netting.Apply(true);
                return netting;
            }
        }
        static Texture2D netting;

        static Texture2D Sprite(int size, System.Func<float, float, float> alpha)
        {
            var t = new Texture2D(size, size, TextureFormat.RGBA32, false) { wrapMode = TextureWrapMode.Clamp };
            var px = new Color[size * size];
            for (int y = 0; y < size; y++)
            for (int x = 0; x < size; x++)
            {
                float fx = (x + 0.5f) / size * 2f - 1f, fy = (y + 0.5f) / size * 2f - 1f;
                px[y * size + x] = new Color(1, 1, 1, alpha(fx, fy));
            }
            t.SetPixels(px);
            t.Apply();
            return t;
        }
    }
}
