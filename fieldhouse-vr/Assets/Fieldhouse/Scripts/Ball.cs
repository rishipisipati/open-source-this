using System.Collections.Generic;
using UnityEngine;

namespace Fieldhouse
{
    /// <summary>Physical constants for one kind of ball.</summary>
    public class BallSpec
    {
        public float radius, mass, cd, liftScale = 1f;
        /// <summary>A regulation baseball: 145 g, 73 mm, drag coefficient ~0.35.</summary>
        public static readonly BallSpec Baseball = new BallSpec { radius = 0.0366f, mass = 0.145f, cd = 0.35f };
        /// <summary>A size-7 basketball: 620 g, 24 cm.</summary>
        public static readonly BallSpec Basketball = new BallSpec { radius = 0.12f, mass = 0.62f, cd = 0.5f, liftScale = 0.8f };
    }

    /// <summary>
    /// Ball state and a deterministic integrator: gravity, quadratic drag and Magnus lift from spin. It is a plain value
    /// type, so the same flight can be replayed exactly (the host re-simulates a remote player's at-bat from its inputs).
    /// </summary>
    public struct BallState
    {
        public Vector3 pos, vel, spin; // spin: angular velocity, rad/s, world axis
        public float t;

        const float Rho = 1.2f, G = 9.81f;

        public Vector3 Accel(BallSpec s)
        {
            float area = Mathf.PI * s.radius * s.radius;
            float speed = vel.magnitude;
            var a = Vector3.down * G;
            if (speed < 1e-3f) return a;
            float k = 0.5f * Rho * area / s.mass;
            a -= k * s.cd * speed * vel;
            float w = spin.magnitude;
            if (w > 1e-2f)
            {
                // lift coefficient grows with the spin parameter r*w/v, saturating around 0.35
                float sp = s.radius * w / speed;
                float cl = Mathf.Min(0.35f, sp * 1.1f) * s.liftScale;
                var dir = Vector3.Cross(spin, vel).normalized;
                a += k * cl * speed * speed * dir;
            }
            return a;
        }

        /// <summary>Semi-implicit Euler step: stable and cheap, and accurate enough at 240 Hz.</summary>
        public void Step(BallSpec s, float dt)
        {
            vel += Accel(s) * dt;
            pos += vel * dt;
            spin *= 1f - 0.02f * dt; // slow spin decay
            t += dt;
        }
    }

    public enum Surface { Floor, Grass, Dirt, Rim, Board, Wall, Net, Fence }

    public struct Contact
    {
        public Surface surface;
        public Vector3 point, normal;
        public float speed; // closing speed, m/s
    }

    /// <summary>Analytic collision shapes. Every shape answers "is this sphere inside me, and which way is out".</summary>
    public abstract class Shape
    {
        public Surface surface;
        public float restitution = 0.6f, friction = 0.3f;
        /// <summary>Returns true and the outward normal and depth if a sphere at p with radius r overlaps.</summary>
        public abstract bool Hit(Vector3 p, float r, out Vector3 normal, out float depth);
    }

    /// <summary>Infinite plane (floors, walls), optionally bounded to a rectangle on the plane.</summary>
    public class PlaneShape : Shape
    {
        public Vector3 point, normal;
        public override bool Hit(Vector3 p, float r, out Vector3 n, out float depth)
        {
            n = normal;
            float d = Vector3.Dot(p - point, normal);
            depth = r - d;
            return d < r && d > -r * 4f;
        }
    }

    /// <summary>Oriented box (backboard, pitching screen).</summary>
    public class BoxShape : Shape
    {
        public Vector3 center, half;
        public Quaternion rot = Quaternion.identity;
        public override bool Hit(Vector3 p, float r, out Vector3 n, out float depth)
        {
            var local = Quaternion.Inverse(rot) * (p - center);
            var q = new Vector3(Mathf.Clamp(local.x, -half.x, half.x), Mathf.Clamp(local.y, -half.y, half.y), Mathf.Clamp(local.z, -half.z, half.z));
            var d = local - q;
            float dist = d.magnitude;
            if (dist >= r) { n = Vector3.up; depth = 0; return false; }
            if (dist > 1e-5f) n = rot * (d / dist);
            else
            {
                // centre inside the box: push out along the shallowest axis
                var o = half - new Vector3(Mathf.Abs(local.x), Mathf.Abs(local.y), Mathf.Abs(local.z));
                if (o.x < o.y && o.x < o.z) n = rot * new Vector3(Mathf.Sign(local.x), 0, 0);
                else if (o.y < o.z) n = rot * new Vector3(0, Mathf.Sign(local.y), 0);
                else n = rot * new Vector3(0, 0, Mathf.Sign(local.z));
            }
            depth = r - dist;
            return true;
        }
    }

    /// <summary>A torus lying flat: the hoop's rim. Closest point on the ring circle, then a sphere test.</summary>
    public class RingShape : Shape
    {
        public Vector3 center;
        public float ringRadius, tube;
        public override bool Hit(Vector3 p, float r, out Vector3 n, out float depth)
        {
            var flat = Geo.Flat(p - center);
            var q = center + (flat.sqrMagnitude > 1e-8f ? flat.normalized : Vector3.forward) * ringRadius;
            var d = p - q;
            float dist = d.magnitude;
            depth = r + tube - dist;
            n = dist > 1e-5f ? d / dist : Vector3.up;
            return depth > 0f;
        }
    }

    /// <summary>A capsule (posts, the rim's neck, foul poles).</summary>
    public class CapsuleShape : Shape
    {
        public Vector3 a, b;
        public float radius;
        public override bool Hit(Vector3 p, float r, out Vector3 n, out float depth)
        {
            var ab = b - a;
            float t = Mathf.Clamp01(Vector3.Dot(p - a, ab) / Mathf.Max(1e-6f, ab.sqrMagnitude));
            var q = a + ab * t;
            var d = p - q;
            float dist = d.magnitude;
            depth = r + radius - dist;
            n = dist > 1e-5f ? d / dist : Vector3.up;
            return depth > 0f;
        }
    }

    /// <summary>Resolves a ball against a set of shapes, with bounce, friction and spin transfer.</summary>
    public static class Physics2
    {
        /// <summary>Pushes the ball out of every shape it overlaps and bounces it. Fills hits with what it touched.</summary>
        public static void Resolve(ref BallState b, BallSpec s, List<Shape> shapes, List<Contact> hits)
        {
            if (shapes == null) return;
            foreach (var sh in shapes)
            {
                if (!sh.Hit(b.pos, s.radius, out var n, out float depth)) continue;
                b.pos += n * depth;
                float vn = Vector3.Dot(b.vel, n);
                if (vn >= 0f) continue;
                var vt = b.vel - vn * n;
                // contact point velocity includes spin: v + w x (-n r)
                var slip = vt + Vector3.Cross(b.spin, -n * s.radius);
                float fr = Mathf.Clamp01(sh.friction);
                // friction impulse toward rolling (2/7 of the slip for a solid-ish sphere), scaled by the surface
                var dv = -slip * (fr * 0.4f);
                b.vel = vt + dv - vn * sh.restitution * n;
                b.spin += Vector3.Cross(-n * s.radius, dv) / (0.4f * s.radius * s.radius) * 0.6f;
                hits?.Add(new Contact { surface = sh.surface, point = b.pos - n * s.radius, normal = n, speed = -vn });
            }
        }
    }

    /// <summary>A visible ball: a sphere mesh with seams, driven by a BallState. Spins with the state's spin.</summary>
    public class BallView : MonoBehaviour
    {
        public BallState state;
        public BallSpec spec;
        public bool live;
        Transform spinner;
        Trail trail;

        public static BallView Baseball(Transform parent)
        {
            var v = Make(parent, BallSpec.Baseball);
            var leather = Mat.Lit(new Color(0.95f, 0.94f, 0.9f), 0.35f, 0f, Surf.Leather, 1f, 0.4f);
            var red = Mat.Lit(new Color(0.75f, 0.08f, 0.07f), 0.3f);
            float r = BallSpec.Baseball.radius;
            Build.Prim(PrimitiveType.Sphere, v.spinner, Vector3.zero, Vector3.one * r * 2f, leather, default, true);
            // the red stitching: two tilted tori approximate the seam's figure-eight path
            Build.Mesh(Meshes.Torus(r * 0.98f, r * 0.06f, 24, 4), v.spinner, Vector3.zero, red, new Vector3(0, 0, 35), null, false);
            Build.Mesh(Meshes.Torus(r * 0.98f, r * 0.06f, 24, 4), v.spinner, Vector3.zero, red, new Vector3(90, 0, -35), null, false);
            v.trail = Trail.Create(v.transform, Vector3.down * 0.02f, Vector3.up * 0.02f, new Color(1f, 1f, 1f, 0.0f));
            v.trail.life = 0.12f;
            return v;
        }

        public static BallView Basketball(Transform parent)
        {
            var v = Make(parent, BallSpec.Basketball);
            var orange = Mat.Lit(new Color(0.85f, 0.36f, 0.12f), 0.3f, 0f, Surf.Pebble, 3f, 0.6f);
            var line = Mat.Lit(new Color(0.06f, 0.05f, 0.05f), 0.2f);
            float r = BallSpec.Basketball.radius;
            Build.Prim(PrimitiveType.Sphere, v.spinner, Vector3.zero, Vector3.one * r * 2f, orange, default, true);
            Build.Mesh(Meshes.Torus(r * 1.0f, r * 0.025f, 32, 4), v.spinner, Vector3.zero, line, new Vector3(0, 0, 0), null, false);
            Build.Mesh(Meshes.Torus(r * 1.0f, r * 0.025f, 32, 4), v.spinner, Vector3.zero, line, new Vector3(90, 0, 0), null, false);
            Build.Mesh(Meshes.Torus(r * 0.72f, r * 0.025f, 28, 4), v.spinner, new Vector3(0, 0, r * 0.69f), line, new Vector3(90, 0, 0), null, false);
            Build.Mesh(Meshes.Torus(r * 0.72f, r * 0.025f, 28, 4), v.spinner, new Vector3(0, 0, -r * 0.69f), line, new Vector3(90, 0, 0), null, false);
            return v;
        }

        static BallView Make(Transform parent, BallSpec spec)
        {
            var go = new GameObject("Ball");
            go.transform.SetParent(parent, false);
            var v = go.AddComponent<BallView>();
            v.spec = spec;
            v.spinner = Build.Empty("Spin", go.transform, Vector3.zero);
            return v;
        }

        /// <summary>A faint streak behind a fast ball (pitches, line drives), so the eye can track it.</summary>
        public void SetTrail(bool on, Color c)
        {
            if (trail == null) return;
            trail.emitting = on;
            trail.color = c;
        }

        public void Sync(float dt)
        {
            transform.position = state.pos;
            float w = state.spin.magnitude;
            if (w > 1e-3f) spinner.rotation = Quaternion.AngleAxis(w * Mathf.Rad2Deg * dt, state.spin / w) * spinner.rotation;
        }

        public void Hold(Vector3 pos, Quaternion rot)
        {
            state.pos = pos;
            state.vel = Vector3.zero;
            state.spin = Vector3.zero;
            transform.position = pos;
            spinner.rotation = rot;
        }
    }
}
