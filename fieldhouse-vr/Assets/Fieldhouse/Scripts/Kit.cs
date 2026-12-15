using System.Collections.Generic;
using UnityEngine;
using UnityEngine.Rendering;
using UnityEngine.XR;

namespace Fieldhouse
{
    /// <summary>
    /// URP material factory. Every material is cloned from a template in Resources so the
    /// shader variants it needs (normal maps, emission, two-sided) survive device builds.
    /// </summary>
    public static class Mat
    {
        static readonly Dictionary<string, Material> templates = new Dictionary<string, Material>();
        static readonly Dictionary<string, Material> cache = new Dictionary<string, Material>();

        static Material Template(string name)
        {
            if (templates.TryGetValue(name, out var m) && m != null) return m;
            m = Resources.Load<Material>(name);
            if (m == null)
            {
                Debug.LogError("[Fieldhouse] Missing material template " + name + ". Run Fieldhouse > Repair Project Setup.");
                m = new Material(Shader.Find("Universal Render Pipeline/Lit"));
            }
            templates[name] = m;
            return m;
        }

        /// <summary>Lit PBR surface with a procedural albedo + normal map.</summary>
        public static Material Lit(Color c, float smooth = 0.3f, float metal = 0f, Surf surf = Surf.None,
            float tiling = 1f, float bump = 1f)
        {
            string key = $"L{c}{smooth}{metal}{surf}{tiling}{bump}";
            if (cache.TryGetValue(key, out var m) && m != null) return m;
            m = new Material(Template("FH_Lit"));
            Setup(m, c, smooth, metal, surf, tiling, bump);
            cache[key] = m;
            return m;
        }

        public static Material Cloth(Color c, Surf surf = Surf.Cloth, float tiling = 2f)
        {
            string key = $"C{c}{surf}{tiling}";
            if (cache.TryGetValue(key, out var m) && m != null) return m;
            m = new Material(Template("FH_Cloth"));
            Setup(m, c, 0.15f, 0f, surf, tiling, 1f);
            cache[key] = m;
            return m;
        }

        static void Setup(Material m, Color c, float smooth, float metal, Surf surf, float tiling, float bump)
        {
            m.SetColor("_BaseColor", c);
            m.SetFloat("_Smoothness", smooth);
            m.SetFloat("_Metallic", metal);
            if (surf != Surf.None)
            {
                m.SetTexture("_BaseMap", Tex.Albedo(surf));
                m.SetTexture("_BumpMap", Tex.Normal(surf));
                m.SetFloat("_BumpScale", bump);
                m.SetTextureScale("_BaseMap", Vector2.one * tiling);
            }
        }

        /// <summary>Emissive surface. Pass shared=false when you will animate its glow.</summary>
        public static Material Glow(Color c, float intensity = 2f, bool shared = true, float smooth = 0.5f, float metal = 0f)
        {
            string key = $"G{c}{intensity}{smooth}{metal}";
            if (shared && cache.TryGetValue(key, out var cached) && cached != null) return cached;
            var m = new Material(Template("FH_LitEmissive"));
            m.SetColor("_BaseColor", c * 0.3f);
            m.SetFloat("_Smoothness", smooth);
            m.SetFloat("_Metallic", metal);
            m.SetColor("_EmissionColor", c * intensity);
            if (shared) cache[key] = m;
            return m;
        }

        public static void SetGlow(Material m, Color c) => m.SetColor("_EmissionColor", c);

        /// <summary>Unlit, alpha-blended, double-sided, vertex-colored. HUD, fades, soft particles.</summary>
        public static Material Unlit(Color c)
        {
            var m = new Material(Shader.Find("Sprites/Default")) { color = c };
            return m;
        }

        public static Material Additive(Color c, Texture tex = null)
        {
            var m = new Material(Template("FH_Additive"));
            m.SetColor("_TintColor", c * 0.5f);
            m.mainTexture = tex != null ? tex : Tex.SoftDot;
            return m;
        }

        public static Material AlphaBlend(Color c, Texture tex = null)
        {
            var m = new Material(Template("FH_AlphaBlend"));
            m.SetColor("_TintColor", c * 0.5f);
            m.mainTexture = tex != null ? tex : Tex.SoftDot;
            return m;
        }

        public static Material Sky() => new Material(Template("FH_Sky"));
        public static Material SkyCube(Cubemap c) { var m = new Material(Template("FH_SkyCube")); m.SetTexture("_Tex", c); return m; }

        /// <summary>
        /// Lit with a coarse base map and a fine detail map (x2 multiply) on top. baseTiling and detailTiling are in
        /// UV units of the mesh.
        /// </summary>
        public static Material Detailed(Color c, Texture2D baseMap, Texture2D baseNormal, Texture2D detail, Texture2D detailNormal,
            Vector2 baseTiling, Vector2 detailTiling, float smooth = 0.3f, float bump = 1f, float detailBump = 1f, float metal = 0f)
        {
            var m = new Material(Template("FH_LitDetail"));
            m.SetColor("_BaseColor", c);
            m.SetFloat("_Smoothness", smooth);
            m.SetFloat("_Metallic", metal);
            if (baseMap != null) { m.SetTexture("_BaseMap", baseMap); m.SetTextureScale("_BaseMap", baseTiling); }
            if (baseNormal != null) { m.SetTexture("_BumpMap", baseNormal); m.SetFloat("_BumpScale", bump); }
            m.SetTexture("_DetailAlbedoMap", detail);
            m.SetTexture("_DetailNormalMap", detailNormal);
            m.SetFloat("_DetailNormalMapScale", detailBump);
            m.SetFloat("_DetailAlbedoMapScale", 1f);
            m.SetTextureScale("_DetailAlbedoMap", detailTiling);
            return m;
        }

        /// <summary>Lit, alpha-tested at 0.5, double-sided (crowd cards, foliage, perforated signs).</summary>
        public static Material Cutout(Texture2D tex, Color c, float smooth = 0.1f)
        {
            var m = new Material(Template("FH_Cutout"));
            m.SetColor("_BaseColor", c);
            m.SetTexture("_BaseMap", tex);
            m.SetFloat("_Smoothness", smooth);
            return m;
        }

        /// <summary>Lit with a given albedo texture (and optional normal map), for one-off generated textures.</summary>
        public static Material Textured(Texture2D tex, Texture2D normal, Color c, float smooth = 0.3f, float metal = 0f, Vector2? tiling = null, float bump = 1f)
        {
            var m = new Material(Template("FH_Lit"));
            m.SetColor("_BaseColor", c);
            m.SetFloat("_Smoothness", smooth);
            m.SetFloat("_Metallic", metal);
            m.SetTexture("_BaseMap", tex);
            if (normal != null) { m.SetTexture("_BumpMap", normal); m.SetFloat("_BumpScale", bump); }
            if (tiling.HasValue) m.SetTextureScale("_BaseMap", tiling.Value);
            return m;
        }
    }

    /// <summary>Construction helpers for procedural and primitive geometry.</summary>
    public static class Build
    {
        static Font font;

        public static GameObject Mesh(Mesh mesh, Transform parent, Vector3 pos, Material mat,
            Vector3 euler = default, Vector3? scale = null, bool shadows = true)
        {
            var g = new GameObject(mesh != null ? mesh.name : "Mesh");
            g.transform.SetParent(parent, false);
            g.transform.localPosition = pos;
            g.transform.localRotation = Quaternion.Euler(euler);
            g.transform.localScale = scale ?? Vector3.one;
            g.AddComponent<MeshFilter>().sharedMesh = mesh;
            var r = g.AddComponent<MeshRenderer>();
            r.sharedMaterial = mat;
            r.shadowCastingMode = shadows ? ShadowCastingMode.On : ShadowCastingMode.Off;
            return g;
        }

        public static GameObject Prim(PrimitiveType type, Transform parent, Vector3 pos, Vector3 scale,
            Material mat, Vector3 euler = default, bool shadows = true)
        {
            var g = GameObject.CreatePrimitive(type);
            var col = g.GetComponent<Collider>();
            if (col != null) Object.Destroy(col); // gameplay uses analytic hit tests, not physics
            g.transform.SetParent(parent, false);
            g.transform.localPosition = pos;
            g.transform.localRotation = Quaternion.Euler(euler);
            g.transform.localScale = scale;
            var r = g.GetComponent<Renderer>();
            r.sharedMaterial = mat;
            r.shadowCastingMode = shadows ? ShadowCastingMode.On : ShadowCastingMode.Off;
            return g;
        }

        public static Transform Empty(string name, Transform parent, Vector3 pos, Vector3 euler = default)
        {
            var t = new GameObject(name).transform;
            t.SetParent(parent, false);
            t.localPosition = pos;
            t.localRotation = Quaternion.Euler(euler);
            return t;
        }

        static Material occludedText;

        /// <summary>
        /// World-space text. height = approximate line height in meters. Draws on top of geometry (HUD, warnings),
        /// unless occlude is set: then nearer geometry hides it (signs in the world, like the gate names).
        /// </summary>
        public static TextMesh Text(Transform parent, string s, Vector3 pos, float height, Color c,
            TextAnchor anchor = TextAnchor.MiddleCenter, bool occlude = false)
        {
            if (font == null) font = Resources.GetBuiltinResource<Font>("LegacyRuntime.ttf");
            if (occlude && occludedText == null)
            {
                // the built-in text shader ignores depth; this one (Resources/FH_WorldText.shader) tests it
                var sh = Resources.Load<Shader>("FH_WorldText");
                occludedText = sh != null ? new Material(sh) { name = "OccludedText" } : font.material;
                occludedText.mainTexture = font.material.mainTexture;
                Font.textureRebuilt += f => { if (f == font && occludedText != null) occludedText.mainTexture = f.material.mainTexture; };
            }
            var g = new GameObject("Text");
            g.transform.SetParent(parent, false);
            g.transform.localPosition = pos;
            var tm = g.AddComponent<TextMesh>();
            tm.font = font;
            tm.fontSize = 96;
            tm.characterSize = height * 10f / 96f;
            tm.anchor = anchor;
            tm.alignment = anchor == TextAnchor.MiddleLeft || anchor == TextAnchor.UpperLeft || anchor == TextAnchor.LowerLeft
                ? TextAlignment.Left : TextAlignment.Center;
            tm.color = c;
            tm.text = s;
            g.GetComponent<MeshRenderer>().sharedMaterial = occlude ? occludedText : font.material;
            return tm;
        }

        /// <summary>Spaced capitals, the way souls-likes set their titles.</summary>
        public static string Spaced(string s) => string.Join(" ", s.ToCharArray()).Replace("   ", "     ");

        public static void FaceCamera(Transform t, Camera cam)
        {
            if (cam == null) return;
            var d = t.position - cam.transform.position;
            d.y = 0f;
            if (d.sqrMagnitude > 0.0001f) t.rotation = Quaternion.LookRotation(d);
        }

        /// <summary>Merge static geometry under root into batches to keep draw calls Quest-friendly.</summary>
        public static void Bake(GameObject root) => StaticBatchingUtility.Combine(root);
    }

    public static class Geo
    {
        /// <summary>Squared distance between segments p1-q1 and p2-q2 (Ericson, Real-Time Collision Detection).</summary>
        public static float SegSegDistSq(Vector3 p1, Vector3 q1, Vector3 p2, Vector3 q2)
        {
            Vector3 d1 = q1 - p1, d2 = q2 - p2, r = p1 - p2;
            float a = Vector3.Dot(d1, d1), e = Vector3.Dot(d2, d2), f = Vector3.Dot(d2, r);
            float s, t;
            if (a <= 1e-6f && e <= 1e-6f) return r.sqrMagnitude;
            if (a <= 1e-6f) { s = 0; t = Mathf.Clamp01(f / e); }
            else
            {
                float c = Vector3.Dot(d1, r);
                if (e <= 1e-6f) { t = 0; s = Mathf.Clamp01(-c / a); }
                else
                {
                    float b = Vector3.Dot(d1, d2), denom = a * e - b * b;
                    s = denom != 0 ? Mathf.Clamp01((b * f - c * e) / denom) : 0f;
                    t = (b * s + f) / e;
                    if (t < 0) { t = 0; s = Mathf.Clamp01(-c / a); }
                    else if (t > 1) { t = 1; s = Mathf.Clamp01((b - c) / a); }
                }
            }
            return ((p1 + d1 * s) - (p2 + d2 * t)).sqrMagnitude;
        }

        public static Vector3 Flat(Vector3 v) { v.y = 0; return v; }
        public static float EaseOut(float t) => 1f - (1f - t) * (1f - t);
        public static float EaseOutCubic(float t) { t = 1f - t; return 1f - t * t * t; }
        public static float EaseIn(float t) => t * t;
        public static float EaseInCubic(float t) => t * t * t;
        public static float Smooth(float t) => t * t * (3f - 2f * t);
        /// <summary>Ease out with overshoot: anticipation poses that settle.</summary>
        public static float Back(float t, float s = 1.4f) { t -= 1f; return t * t * ((s + 1f) * t + s) + 1f; }

        /// <summary>Damped spring step (implicit, stable at any dt). zeta 1 = critical, &lt;1 overshoots.</summary>
        public static float Spring(ref float x, ref float v, float target, float omega, float dt, float zeta = 1f)
        {
            float f = 1f + 2f * dt * zeta * omega;
            float oo = omega * omega;
            float hoo = dt * oo;
            float hhoo = dt * hoo;
            float detInv = 1f / (f + hhoo);
            float detX = f * x + dt * v + hhoo * target;
            float detV = v + hoo * (target - x);
            x = detX * detInv;
            v = detV * detInv;
            return x;
        }

        public static Vector3 Spring(ref Vector3 x, ref Vector3 v, Vector3 target, float omega, float dt, float zeta = 1f)
        {
            float vx = v.x, vy = v.y, vz = v.z, px = x.x, py = x.y, pz = x.z;
            Spring(ref px, ref vx, target.x, omega, dt, zeta);
            Spring(ref py, ref vy, target.y, omega, dt, zeta);
            Spring(ref pz, ref vz, target.z, omega, dt, zeta);
            x = new Vector3(px, py, pz);
            v = new Vector3(vx, vy, vz);
            return x;
        }

        /// <summary>
        /// Two-bone IK. Places upper/lower so the chain reaches target, bending toward pole.
        /// Bones point down their local +Z. Returns the reached end position.
        /// </summary>
        public static Vector3 TwoBone(Transform upper, Transform lower, Vector3 root, Vector3 target, Vector3 pole,
            float a, float b)
        {
            var toT = target - root;
            float d = Mathf.Clamp(toT.magnitude, 0.01f, a + b - 0.001f);
            var dir = toT.sqrMagnitude > 1e-8f ? toT.normalized : Vector3.forward;
            float cosA = Mathf.Clamp((a * a + d * d - b * b) / (2f * a * d), -1f, 1f);
            float sinA = Mathf.Sqrt(1f - cosA * cosA);
            var bend = pole - dir * Vector3.Dot(pole, dir);
            if (bend.sqrMagnitude < 1e-6f) bend = Vector3.Cross(dir, Vector3.right);
            bend.Normalize();
            var elbow = root + (dir * cosA + bend * sinA) * a;
            var end = root + dir * d;
            upper.SetPositionAndRotation(root, Quaternion.LookRotation(elbow - root, bend));
            lower.SetPositionAndRotation(elbow, Quaternion.LookRotation(end - elbow, bend));
            return end;
        }
    }

    public static class Haptics
    {
        /// <summary>Left-handed play: callers say "right" for the dominant hand, so the hands are swapped here.</summary>
        public static bool Swap;

        public static void Pulse(bool right, float amplitude, float seconds)
        {
            if (Swap) right = !right;
            var dev = InputDevices.GetDeviceAtXRNode(right ? XRNode.RightHand : XRNode.LeftHand);
            if (dev.isValid) dev.SendHapticImpulse(0, Mathf.Clamp01(amplitude), seconds);
        }
    }
}
