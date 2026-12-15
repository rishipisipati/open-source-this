using System.Collections.Generic;
using UnityEngine;

namespace Breakpoint
{
    /// <summary>One-shot and ambient visual effects, all built from code.</summary>
    public static class Fx
    {
        static Transform root;
        static readonly List<Light> flashes = new List<Light>();
        static readonly Dictionary<Light, float> flashLife = new Dictionary<Light, float>();
        static Runner runner;

        /// <summary>Camera trauma for flat mode (VR never shakes the camera).</summary>
        public static float Trauma;

        static Transform Root
        {
            get
            {
                if (root == null)
                {
                    root = new GameObject("FX").transform;
                    runner = root.gameObject.AddComponent<Runner>();
                }
                return root;
            }
        }

        public static void Shake(float amount)
        {
            _ = Root; // make sure the runner that decays trauma exists
            Trauma = Mathf.Clamp01(Trauma + amount);
        }

        // ------------------------------------------------------------------ particle systems

        public struct Burst
        {
            public int count;
            public float life, lifeJitter, speed, speedJitter, size, sizeJitter, gravity, drag, spread, stretch;
            public Color color, colorEnd;
            public bool additive, unscaled, sizeGrow;
            public Texture texture;
            public ParticleSystemShapeType? shape;
            public float radius;
        }

        static ParticleSystem Make(string name, Material mat, Transform parent)
        {
            var go = new GameObject(name);
            go.transform.SetParent(parent != null ? parent : Root, false);
            var ps = go.AddComponent<ParticleSystem>();
            ps.Stop(true, ParticleSystemStopBehavior.StopEmittingAndClear);
            var r = go.GetComponent<ParticleSystemRenderer>();
            r.sharedMaterial = mat;
            r.shadowCastingMode = UnityEngine.Rendering.ShadowCastingMode.Off;
            r.receiveShadows = false;
            return ps;
        }

        public static void Emit(Vector3 pos, Vector3 dir, Burst b)
        {
            var mat = b.additive ? Mat.Additive(Color.white, b.texture) : Mat.AlphaBlend(Color.white, b.texture);
            var ps = Make("Burst", mat, null);
            ps.transform.SetPositionAndRotation(pos, dir.sqrMagnitude > 1e-6f ? Quaternion.LookRotation(dir) : Quaternion.identity);

            var main = ps.main;
            main.loop = false;
            main.playOnAwake = false;
            main.duration = 0.1f;
            main.startLifetime = new ParticleSystem.MinMaxCurve(b.life * (1f - b.lifeJitter), b.life);
            main.startSpeed = new ParticleSystem.MinMaxCurve(b.speed * (1f - b.speedJitter), b.speed);
            main.startSize = new ParticleSystem.MinMaxCurve(b.size * (1f - b.sizeJitter), b.size);
            main.startColor = b.color;
            main.gravityModifier = b.gravity;
            main.simulationSpace = ParticleSystemSimulationSpace.World;
            main.useUnscaledTime = b.unscaled;
            main.maxParticles = Mathf.Max(8, b.count);
            main.stopAction = ParticleSystemStopAction.Destroy;
            main.startRotation = new ParticleSystem.MinMaxCurve(0f, Mathf.PI * 2f);

            var em = ps.emission;
            em.rateOverTime = 0;
            em.SetBursts(new[] { new ParticleSystem.Burst(0f, (short)b.count) });

            var shape = ps.shape;
            shape.shapeType = b.shape ?? ParticleSystemShapeType.Cone;
            shape.angle = b.spread;
            shape.radius = Mathf.Max(0.001f, b.radius);

            var col = ps.colorOverLifetime;
            col.enabled = true;
            var g = new Gradient();
            g.SetKeys(new[] { new GradientColorKey(b.color, 0f), new GradientColorKey(b.colorEnd.a > 0 ? b.colorEnd : b.color, 1f) },
                new[] { new GradientAlphaKey(b.color.a, 0f), new GradientAlphaKey(b.color.a * 0.8f, 0.5f), new GradientAlphaKey(0f, 1f) });
            col.color = g;

            var size = ps.sizeOverLifetime;
            size.enabled = true;
            size.size = new ParticleSystem.MinMaxCurve(1f, b.sizeGrow ? AnimationCurve.Linear(0, 0.6f, 1, 2.2f) : AnimationCurve.Linear(0, 1f, 1, 0.1f));

            if (b.drag > 0)
            {
                var lim = ps.limitVelocityOverLifetime;
                lim.enabled = true;
                lim.drag = b.drag;
                lim.multiplyDragByParticleSize = false;
            }

            var rend = ps.GetComponent<ParticleSystemRenderer>();
            if (b.stretch > 0)
            {
                rend.renderMode = ParticleSystemRenderMode.Stretch;
                rend.velocityScale = b.stretch;
                rend.lengthScale = 1f;
            }
            ps.Play();
        }

        /// <summary>Hot metal sparks plus a light flash: deflects and blocks.</summary>
        public static void Sparks(Vector3 pos, Vector3 dir, Color c, float power = 1f)
        {
            Emit(pos, dir, new Burst
            {
                count = (int)(26 * power), life = 0.45f, lifeJitter = 0.6f, speed = 7f * power, speedJitter = 0.7f,
                size = 0.025f, sizeJitter = 0.5f, gravity = 1.2f, drag = 0.8f, spread = 70f, stretch = 0.06f,
                color = c * 2f, colorEnd = new Color(1f, 0.3f, 0.05f, 1f), additive = true, unscaled = true, texture = Tex.Streak,
            });
            Emit(pos, dir, new Burst
            {
                count = 1, life = 0.12f, speed = 0f, size = 0.6f * power, color = c, additive = true, unscaled = true,
            });
            Flash(pos, c, 6f * power, 4f, 0.14f);
        }

        /// <summary>Blood-free hit: a burst of dark ink and embers (school-appropriate, still visceral).</summary>
        public static void Hit(Vector3 pos, Vector3 dir, Color ember)
        {
            Emit(pos, dir, new Burst
            {
                count = 14, life = 0.5f, lifeJitter = 0.5f, speed = 3.5f, speedJitter = 0.6f, size = 0.12f, sizeJitter = 0.5f,
                gravity = 0.6f, drag = 2f, spread = 55f, color = new Color(0.05f, 0.04f, 0.06f, 0.85f), sizeGrow = true,
            });
            Emit(pos, dir, new Burst
            {
                count = 12, life = 0.6f, lifeJitter = 0.5f, speed = 4f, speedJitter = 0.6f, size = 0.03f, gravity = -0.3f,
                drag = 1f, spread = 60f, color = ember * 2f, additive = true, unscaled = true,
            });
        }

        /// <summary>Ground impact: a dust ring that spreads outward plus debris.</summary>
        public static void Dust(Vector3 pos, float radius, Color c)
        {
            pos.y = 0.05f;
            Emit(pos, Vector3.up, new Burst
            {
                count = (int)(18 * radius), life = 1.2f, lifeJitter = 0.4f, speed = 3f * radius, speedJitter = 0.5f,
                size = 0.5f * radius, sizeJitter = 0.4f, gravity = -0.02f, drag = 3f, spread = 88f, color = c, sizeGrow = true,
                shape = ParticleSystemShapeType.Cone, radius = 0.3f,
            });
            Emit(pos, Vector3.up, new Burst
            {
                count = 16, life = 0.8f, lifeJitter = 0.4f, speed = 4f, speedJitter = 0.7f, size = 0.05f, sizeJitter = 0.5f,
                gravity = 1.5f, spread = 35f, color = c * 0.6f,
            });
        }

        public static void Embers(Vector3 pos, int count, Color c, float radius, float rise = 1.5f)
        {
            Emit(pos, Vector3.up, new Burst
            {
                count = count, life = 2.2f, lifeJitter = 0.5f, speed = rise, speedJitter = 0.7f, size = 0.04f, sizeJitter = 0.5f,
                gravity = -0.15f, drag = 0.6f, spread = 25f, color = c * 2.5f, colorEnd = new Color(0.4f, 0.05f, 0f, 1f),
                additive = true, shape = ParticleSystemShapeType.Sphere, radius = radius,
            });
        }

        public static void Flash(Vector3 pos, Color c, float intensity, float range, float duration)
        {
            Light l = null;
            foreach (var f in flashes)
                if (f != null && !f.enabled) { l = f; break; }
            if (l == null)
            {
                if (flashes.Count >= 4) l = flashes[0];
                else
                {
                    l = new GameObject("Flash").AddComponent<Light>();
                    l.transform.SetParent(Root, false);
                    l.type = LightType.Point;
                    l.shadows = LightShadows.None;
                    flashes.Add(l);
                }
            }
            l.transform.position = pos;
            l.color = c;
            l.range = range;
            l.intensity = intensity;
            l.enabled = true;
            flashLife[l] = duration;
            runner.Track(l, intensity, duration);
        }

        // ------------------------------------------------------------------ ambient fields

        /// <summary>A looping particle field around the arena: embers, petals, fireflies, mist, dust motes.</summary>
        public static ParticleSystem Field(Transform parent, Vector3 center, Vector3 box, int rate, Burst b, bool billboardFlat = false)
        {
            var mat = b.additive ? Mat.Additive(Color.white, b.texture) : Mat.AlphaBlend(Color.white, b.texture);
            var ps = Make("Field", mat, parent);
            ps.transform.localPosition = center;
            var main = ps.main;
            main.loop = true;
            main.duration = 5f;
            main.startLifetime = new ParticleSystem.MinMaxCurve(b.life * (1f - b.lifeJitter), b.life);
            main.startSpeed = new ParticleSystem.MinMaxCurve(b.speed * (1f - b.speedJitter), b.speed);
            main.startSize = new ParticleSystem.MinMaxCurve(b.size * (1f - b.sizeJitter), b.size);
            main.startColor = b.color;
            main.gravityModifier = b.gravity;
            main.simulationSpace = ParticleSystemSimulationSpace.World;
            main.maxParticles = rate * (int)Mathf.Ceil(b.life) + 20;
            main.startRotation = new ParticleSystem.MinMaxCurve(0f, Mathf.PI * 2f);
            main.prewarm = true;
            var em = ps.emission;
            em.rateOverTime = rate;
            var shape = ps.shape;
            shape.shapeType = ParticleSystemShapeType.Box;
            shape.scale = box;
            var col = ps.colorOverLifetime;
            col.enabled = true;
            var g = new Gradient();
            g.SetKeys(new[] { new GradientColorKey(Color.white, 0f), new GradientColorKey(Color.white, 1f) },
                new[] { new GradientAlphaKey(0f, 0f), new GradientAlphaKey(1f, 0.2f), new GradientAlphaKey(1f, 0.75f), new GradientAlphaKey(0f, 1f) });
            col.color = g;
            var noise = ps.noise;
            noise.enabled = true;
            noise.strength = b.spread > 0 ? b.spread : 0.4f;
            noise.frequency = 0.3f;
            noise.scrollSpeed = 0.2f;
            var rot = ps.rotationOverLifetime;
            rot.enabled = true;
            rot.z = new ParticleSystem.MinMaxCurve(-1.5f, 1.5f);
            if (billboardFlat)
            {
                var rend = ps.GetComponent<ParticleSystemRenderer>();
                rend.renderMode = ParticleSystemRenderMode.HorizontalBillboard;
            }
            else if (b.stretch > 0f)
            {
                // streaks along the velocity: rain
                var rend = ps.GetComponent<ParticleSystemRenderer>();
                rend.renderMode = ParticleSystemRenderMode.Stretch;
                rend.velocityScale = b.stretch;
                rend.lengthScale = 1f;
                rot.enabled = false;
            }
            ps.Play();
            return ps;
        }

        /// <summary>Clear lingering one-shots between rooms.</summary>
        public static void Clear()
        {
            if (root == null) return;
            foreach (Transform t in root)
                if (t.GetComponent<ParticleSystem>() != null) Object.Destroy(t.gameObject);
            foreach (var l in flashes) if (l != null) l.enabled = false;
            Trauma = 0;
        }

        class Runner : MonoBehaviour
        {
            readonly Dictionary<Light, (float i, float d, float t)> live = new Dictionary<Light, (float, float, float)>();

            public void Track(Light l, float intensity, float duration) => live[l] = (intensity, duration, 0f);

            void Update()
            {
                // trauma always fades, flash or no flash
                Trauma = Mathf.Max(0f, Trauma - Time.unscaledDeltaTime * 2.2f);
                if (live.Count == 0) return;
                var keys = new List<Light>(live.Keys);
                foreach (var l in keys)
                {
                    var (i, d, t) = live[l];
                    t += Time.unscaledDeltaTime;
                    if (l == null) { live.Remove(l); continue; }
                    if (t >= d) { l.enabled = false; live.Remove(l); continue; }
                    l.intensity = i * (1f - t / d) * (1f - t / d);
                    live[l] = (i, d, t);
                }
            }
        }
    }

    /// <summary>A fading ribbon behind a moving weapon edge.</summary>
    public class Trail : MonoBehaviour
    {
        public Transform source;
        public Vector3 baseLocal, tipLocal;
        public bool emitting;
        public float life = 0.16f;
        public Color color = Color.white;

        struct Sample { public Vector3 a, b; public float t; }
        readonly List<Sample> samples = new List<Sample>();
        Mesh mesh;
        Material mat;

        public static Trail Create(Transform source, Vector3 baseLocal, Vector3 tipLocal, Color c)
        {
            var go = new GameObject("Trail");
            var t = go.AddComponent<Trail>();
            t.source = source;
            t.baseLocal = baseLocal;
            t.tipLocal = tipLocal;
            t.color = c;
            t.mesh = new Mesh { name = "trail" };
            t.mesh.MarkDynamic();
            go.AddComponent<MeshFilter>().sharedMesh = t.mesh;
            var mr = go.AddComponent<MeshRenderer>();
            t.mat = Mat.Additive(Color.white, Tex.Streak);
            t.mat.mainTexture = null;
            mr.sharedMaterial = t.mat;
            mr.shadowCastingMode = UnityEngine.Rendering.ShadowCastingMode.Off;
            return t;
        }

        void LateUpdate()
        {
            if (source == null) { Destroy(gameObject); return; }
            float now = Time.time;
            if (emitting)
                samples.Add(new Sample { a = source.TransformPoint(baseLocal), b = source.TransformPoint(tipLocal), t = now });
            samples.RemoveAll(s => now - s.t > life);

            mesh.Clear();
            if (samples.Count < 2) return;
            int n = samples.Count;
            var v = new Vector3[n * 2];
            var c = new Color[n * 2];
            var tri = new int[(n - 1) * 6];
            for (int i = 0; i < n; i++)
            {
                float a = 1f - (now - samples[i].t) / life;
                a = a * a;
                v[i * 2] = samples[i].a;
                v[i * 2 + 1] = samples[i].b;
                c[i * 2] = new Color(color.r, color.g, color.b, 0f);
                c[i * 2 + 1] = new Color(color.r, color.g, color.b, a * color.a);
            }
            for (int i = 0; i < n - 1; i++)
            {
                int k = i * 6, q = i * 2;
                tri[k] = q; tri[k + 1] = q + 1; tri[k + 2] = q + 2;
                tri[k + 3] = q + 1; tri[k + 4] = q + 3; tri[k + 5] = q + 2;
            }
            mesh.vertices = v;
            mesh.colors = c;
            mesh.triangles = tri;
            mesh.RecalculateBounds();
        }
    }
}
