using System.Collections.Generic;
using UnityEngine;

namespace Fieldhouse
{
    /// <summary>Procedural meshes: everything the bosses, weapons and arenas are made of.</summary>
    public static class Meshes
    {
        static readonly Dictionary<string, Mesh> cache = new Dictionary<string, Mesh>();

        static Mesh Cached(string key, System.Func<Mesh> make)
        {
            if (cache.TryGetValue(key, out var m) && m != null) return m;
            m = make();
            m.name = key;
            cache[key] = m;
            return m;
        }

        /// <summary>
        /// Surface of revolution around +Y. profile = (radius, y) from bottom to top.
        /// alongZ rotates the result so the axis runs down +Z (for limbs and weapons).
        /// </summary>
        public static Mesh Lathe(Vector2[] profile, int seg = 24, bool alongZ = false, string key = null)
        {
            key ??= "lathe" + seg + alongZ + string.Join(",", profile);
            return Cached(key, () =>
            {
                int rows = profile.Length;
                var verts = new List<Vector3>();
                var norms = new List<Vector3>();
                var uvs = new List<Vector2>();
                var tris = new List<int>();

                float total = 0;
                var acc = new float[rows];
                for (int i = 1; i < rows; i++) { total += (profile[i] - profile[i - 1]).magnitude; acc[i] = total; }

                for (int i = 0; i < rows; i++)
                {
                    var prev = profile[Mathf.Max(0, i - 1)];
                    var next = profile[Mathf.Min(rows - 1, i + 1)];
                    var t = (next - prev).normalized;
                    var n2 = new Vector2(t.y, -t.x);
                    for (int s = 0; s <= seg; s++)
                    {
                        float a = s / (float)seg * Mathf.PI * 2f;
                        float cs = Mathf.Cos(a), sn = Mathf.Sin(a);
                        verts.Add(new Vector3(profile[i].x * cs, profile[i].y, profile[i].x * sn));
                        norms.Add(new Vector3(n2.x * cs, n2.y, n2.x * sn).normalized);
                        uvs.Add(new Vector2(s / (float)seg, total > 0 ? acc[i] / total : 0));
                    }
                }
                for (int i = 0; i < rows - 1; i++)
                for (int s = 0; s < seg; s++)
                {
                    int a = i * (seg + 1) + s, b = a + seg + 1;
                    tris.Add(a); tris.Add(b); tris.Add(a + 1);
                    tris.Add(a + 1); tris.Add(b); tris.Add(b + 1);
                }
                CapIfOpen(profile[0], verts, norms, uvs, tris, seg, true);
                CapIfOpen(profile[rows - 1], verts, norms, uvs, tris, seg, false);

                if (alongZ)
                {
                    var rot = Quaternion.Euler(90, 0, 0);
                    for (int i = 0; i < verts.Count; i++) { verts[i] = rot * verts[i]; norms[i] = rot * norms[i]; }
                }
                return Finish(verts, norms, uvs, tris);
            });
        }

        static void CapIfOpen(Vector2 p, List<Vector3> v, List<Vector3> n, List<Vector2> uv, List<int> t, int seg, bool bottom)
        {
            if (p.x < 0.0005f) return;
            int center = v.Count;
            var normal = bottom ? Vector3.down : Vector3.up;
            v.Add(new Vector3(0, p.y, 0)); n.Add(normal); uv.Add(new Vector2(0.5f, 0.5f));
            for (int s = 0; s <= seg; s++)
            {
                float a = s / (float)seg * Mathf.PI * 2f;
                v.Add(new Vector3(p.x * Mathf.Cos(a), p.y, p.x * Mathf.Sin(a)));
                n.Add(normal);
                uv.Add(new Vector2(0.5f + Mathf.Cos(a) * 0.5f, 0.5f + Mathf.Sin(a) * 0.5f));
            }
            for (int s = 0; s < seg; s++)
            {
                if (bottom) { t.Add(center); t.Add(center + 1 + s); t.Add(center + 2 + s); }
                else { t.Add(center); t.Add(center + 2 + s); t.Add(center + 1 + s); }
            }
        }

        /// <summary>A limb segment along +Z: rounded at both ends, tapering from r0 to r1.</summary>
        public static Mesh Limb(float length, float r0, float r1, int seg = 16)
        {
            string key = $"limb{length:F3}_{r0:F3}_{r1:F3}_{seg}";
            var prof = new List<Vector2>();
            const int capSteps = 5;
            for (int i = 0; i <= capSteps; i++)
            {
                float a = -Mathf.PI / 2 + i / (float)capSteps * Mathf.PI / 2;
                prof.Add(new Vector2(Mathf.Cos(a) * r0, Mathf.Sin(a) * r0));
            }
            for (int i = 0; i <= capSteps; i++)
            {
                float a = i / (float)capSteps * Mathf.PI / 2;
                prof.Add(new Vector2(Mathf.Cos(a) * r1, length + Mathf.Sin(a) * r1));
            }
            prof[0] = new Vector2(0, -r0);
            prof[prof.Count - 1] = new Vector2(0, length + r1);
            return Lathe(prof.ToArray(), seg, true, key);
        }

        /// <summary>Box with rounded edges. size = full extents.</summary>
        public static Mesh RoundedBox(Vector3 size, float radius, int div = 4)
        {
            string key = $"rbox{size}{radius:F3}{div}";
            return Cached(key, () =>
            {
                var verts = new List<Vector3>();
                var norms = new List<Vector3>();
                var uvs = new List<Vector2>();
                var tris = new List<int>();
                var half = size * 0.5f;
                radius = Mathf.Min(radius, Mathf.Min(half.x, Mathf.Min(half.y, half.z)) * 0.99f);
                var inner = half - Vector3.one * radius;
                Vector3[] faceN = { Vector3.right, Vector3.left, Vector3.up, Vector3.down, Vector3.forward, Vector3.back };
                foreach (var fn in faceN)
                {
                    var tu = Mathf.Abs(fn.y) > 0.5f ? Vector3.right : Vector3.up;
                    var u = Vector3.Cross(fn, tu).normalized;
                    var w = Vector3.Cross(fn, u).normalized;
                    int start = verts.Count;
                    int n = div * 2 + 2;
                    for (int j = 0; j <= n; j++)
                    for (int i = 0; i <= n; i++)
                    {
                        float a = i / (float)n * 2f - 1f, b = j / (float)n * 2f - 1f;
                        var p = Vector3.Scale(fn + u * a + w * b, half);
                        var c = new Vector3(Mathf.Clamp(p.x, -inner.x, inner.x), Mathf.Clamp(p.y, -inner.y, inner.y), Mathf.Clamp(p.z, -inner.z, inner.z));
                        var d = p - c;
                        var nn = d.sqrMagnitude > 1e-8f ? d.normalized : fn;
                        verts.Add(c + nn * radius);
                        norms.Add(nn);
                        uvs.Add(new Vector2(Vector3.Dot(p, u), Vector3.Dot(p, w)) + Vector2.one * 0.5f);
                    }
                    for (int j = 0; j < n; j++)
                    for (int i = 0; i < n; i++)
                    {
                        int a = start + j * (n + 1) + i, b = a + n + 1;
                        tris.Add(a); tris.Add(a + 1); tris.Add(b);
                        tris.Add(a + 1); tris.Add(b + 1); tris.Add(b);
                    }
                }
                var mesh = Finish(verts, norms, uvs, tris);
                // Winding check: flip if the first triangle faces inward.
                var t0 = mesh.triangles;
                var v0 = mesh.vertices;
                var nrm = Vector3.Cross(v0[t0[1]] - v0[t0[0]], v0[t0[2]] - v0[t0[0]]);
                if (Vector3.Dot(nrm, mesh.normals[t0[0]]) < 0)
                {
                    for (int i = 0; i < t0.Length; i += 3) { int tmp = t0[i + 1]; t0[i + 1] = t0[i + 2]; t0[i + 2] = tmp; }
                    mesh.triangles = t0;
                }
                return mesh;
            });
        }

        /// <summary>
        /// Curved single-edged blade along +Z. The edge faces -Y; curvature sweeps the tip toward +Y.
        /// Faceted (flat-shaded) so highlights read as polished steel.
        /// </summary>
        public static Mesh Blade(float length, float width, float thick, float curve, float tipLen, string key = null)
        {
            key ??= $"blade{length}{width}{thick}{curve}{tipLen}";
            return Cached(key, () =>
            {
                const int steps = 24;
                // cross-section: edge, two ridge points, two spine points, spine
                var sections = new List<Vector3[]>();
                for (int i = 0; i <= steps; i++)
                {
                    float t = i / (float)steps;
                    float z = t * length;
                    float yOff = curve * t * t;
                    float tipT = Mathf.Clamp01((z - (length - tipLen)) / tipLen);
                    float w = width * Mathf.Lerp(1f, 0.82f, t) * Mathf.Sqrt(Mathf.Max(0f, 1f - tipT * tipT));
                    float th = thick * Mathf.Lerp(1f, 0.7f, t) * (1f - tipT * 0.6f);
                    // the tip's edge curves up to meet the spine (a kissaki-like point)
                    float edgeLift = tipT * tipT * width * 0.5f;
                    sections.Add(new[]
                    {
                        new Vector3(0, yOff - w * 0.5f + edgeLift, z),
                        new Vector3(th * 0.5f, yOff + w * 0.15f, z),
                        new Vector3(th * 0.35f, yOff + w * 0.5f, z),
                        new Vector3(-th * 0.35f, yOff + w * 0.5f, z),
                        new Vector3(-th * 0.5f, yOff + w * 0.15f, z),
                    });
                }
                var verts = new List<Vector3>();
                var tris = new List<int>();
                var uvs = new List<Vector2>();
                for (int i = 0; i < steps; i++)
                for (int k = 0; k < 5; k++)
                {
                    var a = sections[i][k]; var b = sections[i][(k + 1) % 5];
                    var c = sections[i + 1][k]; var d = sections[i + 1][(k + 1) % 5];
                    int s = verts.Count;
                    verts.Add(a); verts.Add(b); verts.Add(c); verts.Add(d);
                    float v0 = i / (float)steps, v1 = (i + 1) / (float)steps;
                    uvs.Add(new Vector2(k / 5f, v0)); uvs.Add(new Vector2((k + 1) / 5f, v0));
                    uvs.Add(new Vector2(k / 5f, v1)); uvs.Add(new Vector2((k + 1) / 5f, v1));
                    tris.Add(s); tris.Add(s + 2); tris.Add(s + 1);
                    tris.Add(s + 1); tris.Add(s + 2); tris.Add(s + 3);
                }
                // close the base
                int bs = verts.Count;
                foreach (var p in sections[0]) { verts.Add(p); uvs.Add(Vector2.zero); }
                for (int k = 1; k < 4; k++) { tris.Add(bs); tris.Add(bs + k); tris.Add(bs + k + 1); }

                var m = new Mesh();
                m.SetVertices(verts);
                m.SetUVs(0, uvs);
                m.SetTriangles(tris, 0);
                m.RecalculateNormals();
                FixWinding(m);
                m.RecalculateTangents();
                m.RecalculateBounds();
                return m;
            });
        }

        /// <summary>Leaf-shaped double-edged spear head along +Z.</summary>
        public static Mesh SpearHead(float length, float width, float thick)
        {
            string key = $"spear{length}{width}{thick}";
            return Cached(key, () =>
            {
                const int steps = 16;
                var verts = new List<Vector3>();
                var tris = new List<int>();
                var rings = new List<Vector3[]>();
                for (int i = 0; i <= steps; i++)
                {
                    float t = i / (float)steps;
                    float w = width * Mathf.Sin(Mathf.Pow(t, 0.6f) * Mathf.PI) * (1f - t * 0.3f) + 0.004f;
                    float th = thick * (1f - t * 0.8f) + 0.002f;
                    float z = t * length;
                    rings.Add(new[] { new Vector3(0, w * 0.5f, z), new Vector3(th * 0.5f, 0, z), new Vector3(0, -w * 0.5f, z), new Vector3(-th * 0.5f, 0, z) });
                }
                for (int i = 0; i < steps; i++)
                for (int k = 0; k < 4; k++)
                {
                    int s = verts.Count;
                    verts.Add(rings[i][k]); verts.Add(rings[i][(k + 1) % 4]);
                    verts.Add(rings[i + 1][k]); verts.Add(rings[i + 1][(k + 1) % 4]);
                    tris.Add(s); tris.Add(s + 2); tris.Add(s + 1);
                    tris.Add(s + 1); tris.Add(s + 2); tris.Add(s + 3);
                }
                var m = new Mesh();
                m.SetVertices(verts);
                m.SetTriangles(tris, 0);
                m.RecalculateNormals();
                FixWinding(m);
                m.RecalculateBounds();
                return m;
            });
        }

        public static Mesh Torus(float R, float r, int segU = 32, int segV = 12)
        {
            string key = $"torus{R}{r}{segU}{segV}";
            return Cached(key, () =>
            {
                var verts = new List<Vector3>();
                var norms = new List<Vector3>();
                var uvs = new List<Vector2>();
                var tris = new List<int>();
                for (int i = 0; i <= segU; i++)
                {
                    float a = i / (float)segU * Mathf.PI * 2f;
                    var c = new Vector3(Mathf.Cos(a), 0, Mathf.Sin(a));
                    for (int j = 0; j <= segV; j++)
                    {
                        float b = j / (float)segV * Mathf.PI * 2f;
                        var n = c * Mathf.Cos(b) + Vector3.up * Mathf.Sin(b);
                        verts.Add(c * R + n * r);
                        norms.Add(n);
                        uvs.Add(new Vector2(i / (float)segU, j / (float)segV));
                    }
                }
                for (int i = 0; i < segU; i++)
                for (int j = 0; j < segV; j++)
                {
                    int a = i * (segV + 1) + j, b = a + segV + 1;
                    tris.Add(a); tris.Add(a + 1); tris.Add(b);
                    tris.Add(a + 1); tris.Add(b + 1); tris.Add(b);
                }
                var m = Finish(verts, norms, uvs, tris);
                FixWinding(m);
                return m;
            });
        }

        /// <summary>A curved plate (a slice of a cylinder): pauldrons, skirt plates, helmet brims.</summary>
        public static Mesh Plate(float width, float height, float bend, float thick)
        {
            string key = $"plate{width}{height}{bend}{thick}";
            return Cached(key, () =>
            {
                var size = new Vector3(width, height, thick);
                var src = RoundedBox(size, Mathf.Min(thick * 0.45f, 0.02f), 3);
                var v = src.vertices;
                var n = src.normals;
                for (int i = 0; i < v.Length; i++)
                {
                    // bend around Y: z offset grows with x^2
                    float x = v[i].x / (width * 0.5f);
                    v[i].z -= bend * x * x;
                    var nn = n[i];
                    nn.x += bend * 2f * x / (width * 0.5f) * Mathf.Sign(nn.z) * 0.5f;
                    n[i] = nn.normalized;
                }
                var m = new Mesh { vertices = v, normals = n, uv = src.uv, triangles = src.triangles };
                m.RecalculateTangents();
                m.RecalculateBounds();
                return m;
            });
        }

        /// <summary>A flat, two-sided crescent in the XY plane, horns pointing up: helmet crests.</summary>
        public static Mesh Crescent(float radius, float thickness, int seg = 32)
        {
            string key = $"crescent{radius}{thickness}{seg}";
            return Cached(key, () =>
            {
                var verts = new List<Vector3>();
                var norms = new List<Vector3>();
                var uvs = new List<Vector2>();
                var tris = new List<int>();
                for (int side = 0; side < 2; side++)
                {
                    int start = verts.Count;
                    var n = side == 0 ? Vector3.back : Vector3.forward;
                    for (int i = 0; i <= seg; i++)
                    {
                        float t = i / (float)seg;
                        float a = Mathf.Lerp(-Mathf.PI * 0.85f, Mathf.PI * 0.85f, t) - Mathf.PI / 2f;
                        // outer arc, and an inner arc whose width tapers to a point at both horns
                        var o = new Vector3(Mathf.Cos(a), Mathf.Sin(a), 0) * radius;
                        float w = thickness * Mathf.Sin(t * Mathf.PI);
                        var inner = new Vector3(Mathf.Cos(a), Mathf.Sin(a), 0) * (radius - w);
                        verts.Add(o); verts.Add(inner);
                        norms.Add(n); norms.Add(n);
                        uvs.Add(new Vector2(t, 1)); uvs.Add(new Vector2(t, 0));
                    }
                    for (int i = 0; i < seg; i++)
                    {
                        int a = start + i * 2;
                        if (side == 0) { tris.Add(a); tris.Add(a + 2); tris.Add(a + 1); tris.Add(a + 1); tris.Add(a + 2); tris.Add(a + 3); }
                        else { tris.Add(a); tris.Add(a + 1); tris.Add(a + 2); tris.Add(a + 1); tris.Add(a + 3); tris.Add(a + 2); }
                    }
                }
                return Finish(verts, norms, uvs, tris);
            });
        }

        static Mesh Finish(List<Vector3> v, List<Vector3> n, List<Vector2> uv, List<int> t)
        {
            var m = new Mesh();
            if (v.Count > 65000) m.indexFormat = UnityEngine.Rendering.IndexFormat.UInt32;
            m.SetVertices(v);
            m.SetNormals(n);
            m.SetUVs(0, uv);
            m.SetTriangles(t, 0);
            FixWinding(m);
            m.RecalculateTangents();
            m.RecalculateBounds();
            return m;
        }

        /// <summary>Make triangle winding agree with the vertex normals (Unity culls clockwise-from-outside back faces).</summary>
        static void FixWinding(Mesh m)
        {
            var t = m.triangles;
            var v = m.vertices;
            var n = m.normals;
            if (n == null || n.Length != v.Length) return;
            bool changed = false;
            for (int i = 0; i < t.Length; i += 3)
            {
                var a = v[t[i]]; var b = v[t[i + 1]]; var c = v[t[i + 2]];
                var fn = Vector3.Cross(b - a, c - a);
                var avg = n[t[i]] + n[t[i + 1]] + n[t[i + 2]];
                if (fn.sqrMagnitude > 1e-12f && Vector3.Dot(fn, avg) < 0)
                {
                    int tmp = t[i + 1]; t[i + 1] = t[i + 2]; t[i + 2] = tmp;
                    changed = true;
                }
            }
            if (changed) m.triangles = t;
        }
    }

    /// <summary>
    /// A rope of verlet points hanging from an anchor, drawn as a ribbon: scarves, banners, tassels.
    /// </summary>
    public class Ribbon : MonoBehaviour
    {
        public Transform anchor;
        public int count = 10;
        public float segment = 0.12f, width = 0.18f, taper = 0.4f, gravity = 6f, drag = 0.06f;
        public Vector3 wind;
        public Vector3 anchorOffset;
        public System.Func<Vector3, Vector3> collide;

        Vector3[] pos, prev;
        Mesh mesh;
        Vector3[] verts;

        public static Ribbon Create(Transform anchor, Vector3 offset, Material mat, int count, float segment, float width)
        {
            var go = new GameObject("Ribbon");
            var r = go.AddComponent<Ribbon>();
            r.anchor = anchor;
            r.anchorOffset = offset;
            r.count = count;
            r.segment = segment;
            r.width = width;
            go.AddComponent<MeshFilter>();
            var mr = go.AddComponent<MeshRenderer>();
            mr.sharedMaterial = mat;
            r.Init();
            return r;
        }

        void Init()
        {
            pos = new Vector3[count];
            prev = new Vector3[count];
            var a = anchor.TransformPoint(anchorOffset);
            for (int i = 0; i < count; i++) pos[i] = prev[i] = a + Vector3.down * segment * i;
            mesh = new Mesh { name = "ribbon" };
            mesh.MarkDynamic();
            verts = new Vector3[count * 2];
            var uv = new Vector2[count * 2];
            var tris = new int[(count - 1) * 6];
            for (int i = 0; i < count; i++)
            {
                uv[i * 2] = new Vector2(0, i / (float)(count - 1));
                uv[i * 2 + 1] = new Vector2(1, i / (float)(count - 1));
            }
            for (int i = 0; i < count - 1; i++)
            {
                int k = i * 6, v = i * 2;
                tris[k] = v; tris[k + 1] = v + 2; tris[k + 2] = v + 1;
                tris[k + 3] = v + 1; tris[k + 4] = v + 2; tris[k + 5] = v + 3;
            }
            mesh.vertices = verts;
            mesh.uv = uv;
            mesh.triangles = tris;
            GetComponent<MeshFilter>().sharedMesh = mesh;
        }

        void LateUpdate()
        {
            if (anchor == null) { Destroy(gameObject); return; }
            float dt = Mathf.Min(Time.deltaTime, 0.033f);
            pos[0] = anchor.TransformPoint(anchorOffset);
            float t = Time.time;
            var gust = wind * (0.6f + 0.4f * Mathf.Sin(t * 1.7f) * Mathf.Sin(t * 0.63f));
            for (int i = 1; i < count; i++)
            {
                var v = (pos[i] - prev[i]) * (1f - drag);
                prev[i] = pos[i];
                pos[i] += v + (Vector3.down * gravity + gust) * dt * dt;
                if (collide != null) pos[i] = collide(pos[i]);
            }
            for (int it = 0; it < 3; it++)
            for (int i = 1; i < count; i++)
            {
                var d = pos[i] - pos[i - 1];
                float len = d.magnitude;
                if (len < 1e-5f) continue;
                var corr = d * (1f - segment / len);
                if (i == 1) pos[i] -= corr;
                else { pos[i] -= corr * 0.5f; pos[i - 1] += corr * 0.5f; }
            }
            var side = anchor.right;
            for (int i = 0; i < count; i++)
            {
                float w = width * Mathf.Lerp(1f, taper, i / (float)(count - 1)) * 0.5f;
                verts[i * 2] = transform.InverseTransformPoint(pos[i] - side * w);
                verts[i * 2 + 1] = transform.InverseTransformPoint(pos[i] + side * w);
            }
            mesh.vertices = verts;
            mesh.RecalculateNormals();
            mesh.RecalculateBounds();
        }
    }
}
