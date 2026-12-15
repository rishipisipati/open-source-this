using UnityEngine;

namespace Fieldhouse
{
    /// <summary>Where the bat is: the knob position and the bat's rotation (its axis is rot * forward).</summary>
    public struct BatPose
    {
        public Vector3 knob;
        public Quaternion rot;
        public Vector3 Axis => rot * Vector3.forward;
        public Vector3 Point(float s) => knob + rot * Vector3.forward * s;
        public static BatPose Lerp(BatPose a, BatPose b, float t) =>
            new BatPose { knob = Vector3.Lerp(a.knob, b.knob, t), rot = Quaternion.Slerp(a.rot, b.rot, t) };
    }

    /// <summary>What happened when the bat met the ball.</summary>
    public struct BatHit
    {
        public Vector3 point;
        public float along;      // distance from the knob, m
        public float sweet;      // 1 = dead on the sweet spot, falls off toward the end and the handle
        public float offCenter;  // signed: + = ball was above the bat's axis (topped it), - = below (got under it)
        public float batSpeed;   // speed of the bat at the contact point, m/s
        public float attackAngle;// bat path at contact, degrees above horizontal
        public Vector3 batVel;
    }

    /// <summary>
    /// A 33-inch wood bat. The collision uses the standard "collision efficiency" model from bat physics:
    /// exit speed = q * pitch speed + (1 + q) * bat speed, with q about 0.2 on the sweet spot and falling off toward
    /// the end and the handle. Contact height relative to the bat's axis sets launch angle and spin, so getting under
    /// the ball gives backspin fly balls and topping it gives topspin grounders, exactly as on a field.
    /// </summary>
    public class Bat : MonoBehaviour
    {
        public const float Length = 0.84f, SweetSpot = 0.68f, Grip = 0.06f;
        /// <summary>The fist holds the bat this far up from the knob, along the controller's forward axis.</summary>
        public static readonly Vector3 GripOffset = new Vector3(0, 0, -Grip);

        public BatPose pose, prevPose;
        public float SweetSpeed { get; private set; }
        Trail trail;
        Material woodMat;

        public static float RadiusAt(float s)
        {
            if (s < 0.018f) return 0.027f;                               // knob
            if (s < 0.36f) return 0.0125f;                                // handle
            if (s < 0.6f) return Mathf.Lerp(0.0125f, 0.033f, Geo.Smooth((s - 0.36f) / 0.24f)); // taper
            return 0.033f;                                                // barrel
        }

        public static Bat Create(Transform parent, Color wood, Color grip)
        {
            var root = Build.Empty("Bat", parent, Vector3.zero);
            var b = root.gameObject.AddComponent<Bat>();
            b.woodMat = Mat.Lit(wood, 0.55f, 0f, Surf.Wood, 1f, 0.5f);
            var tape = Mat.Lit(grip, 0.2f, 0f, Surf.Rope, 4f);
            var prof = new System.Collections.Generic.List<Vector2>
            {
                new Vector2(0.001f, -0.002f), new Vector2(0.024f, 0f), new Vector2(0.028f, 0.008f), new Vector2(0.022f, 0.018f), new Vector2(0.013f, 0.026f),
            };
            for (float s = 0.05f; s <= 0.8f; s += 0.05f) prof.Add(new Vector2(RadiusAt(s), s));
            prof.Add(new Vector2(0.033f, 0.82f));
            prof.Add(new Vector2(0.03f, 0.835f));
            prof.Add(new Vector2(0.018f, 0.84f));
            prof.Add(new Vector2(0.001f, 0.841f));
            Build.Mesh(Meshes.Lathe(prof.ToArray(), 20, true), root, Vector3.zero, b.woodMat, default, null, true);
            Build.Mesh(Meshes.Lathe(new[] { new Vector2(0.0145f, 0.025f), new Vector2(0.0145f, 0.26f) }, 14, true), root, Vector3.zero, tape, default, null, false);
            // a thin brand band marks the sweet spot so players learn where it is
            Build.Mesh(Meshes.Torus(0.0335f, 0.0015f, 24, 4), root, new Vector3(0, 0, SweetSpot), Mat.Lit(new Color(0.9f, 0.75f, 0.3f), 0.6f, 0.8f), new Vector3(90, 0, 0), null, false);
            b.trail = Trail.Create(root, new Vector3(0, 0, 0.45f), new Vector3(0, 0, Length), new Color(0.85f, 0.9f, 1f, 0.35f));
            b.trail.life = 0.1f;
            return b;
        }

        public void SetPose(BatPose p)
        {
            prevPose = pose;
            pose = p;
            transform.SetPositionAndRotation(p.knob, p.rot);
        }

        /// <summary>The pose a hand holding the bat gives it.</summary>
        public static BatPose FromHand(Transform hand) =>
            new BatPose { knob = hand.TransformPoint(GripOffset), rot = hand.rotation };

        void LateUpdate()
        {
            float dt = Mathf.Max(Time.deltaTime, 1e-4f);
            float v = (pose.Point(SweetSpot) - prevPose.Point(SweetSpot)).magnitude / dt;
            SweetSpeed = Mathf.Lerp(SweetSpeed, v, 0.6f);
            trail.emitting = SweetSpeed > 12f;
        }

        /// <summary>Collision efficiency q along the bat: about 0.2 on the sweet spot, near zero on the handle and the very end.</summary>
        public static float Efficiency(float s) => 0.02f + 0.19f * Mathf.Exp(-Mathf.Pow((s - SweetSpot) / 0.11f, 2f));

        /// <summary>
        /// Swept test of the ball against the bat while both move from (ballFrom, b0) to (ball.pos, b1) over dt.
        /// On contact it changes the ball's velocity and spin and returns true.
        /// </summary>
        public static bool Collide(ref BallState ball, Vector3 ballFrom, BallSpec spec, BatPose b0, BatPose b1, float dt, out BatHit hit)
        {
            hit = default;
            const int Samples = 8;
            for (int k = 1; k <= Samples; k++)
            {
                float f = k / (float)Samples;
                var p = Vector3.Lerp(ballFrom, ball.pos, f);
                var bp = BatPose.Lerp(b0, b1, f);
                var a = bp.knob;
                var axis = bp.Axis;
                float s = Mathf.Clamp(Vector3.Dot(p - a, axis), 0f, Length);
                var q = a + axis * s;
                var d = p - q;
                float dist = d.magnitude;
                float reach = spec.radius + RadiusAt(s);
                if (dist >= reach) continue;

                var n = dist > 1e-5f ? d / dist : Vector3.up;
                var bpPrev = BatPose.Lerp(b0, b1, Mathf.Max(0f, f - 1f / Samples));
                var batVel = (bp.Point(s) - bpPrev.Point(s)) / (dt / Samples);
                var rel = ball.vel - batVel;
                float vn = Vector3.Dot(rel, n);
                if (vn >= 0f) continue; // already separating

                float e = Efficiency(s);
                var vt = rel - vn * n;
                // friction at the contact: the ball's surface grips the bat and rolls, which is where backspin comes from
                var dvt = -vt * (2f / 7f) * 0.85f;
                ball.vel = batVel + (-e * vn) * n + vt + dvt;
                ball.spin += Vector3.Cross(-n * spec.radius, dvt) / (0.4f * spec.radius * spec.radius);
                ball.spin = Vector3.ClampMagnitude(ball.spin, 450f); // ~4300 rpm
                ball.pos = q + n * (reach + 0.002f);

                var up = Vector3.ProjectOnPlane(Vector3.up, axis).normalized;
                var bvH = Geo.Flat(batVel);
                hit = new BatHit
                {
                    point = q + n * RadiusAt(s),
                    along = s,
                    sweet = Mathf.Exp(-Mathf.Pow((s - SweetSpot) / 0.07f, 2f)),
                    offCenter = Vector3.Dot(n, up) * dist,
                    batSpeed = batVel.magnitude,
                    attackAngle = Mathf.Atan2(batVel.y, Mathf.Max(0.01f, bvH.magnitude)) * Mathf.Rad2Deg,
                    batVel = batVel,
                };
                return true;
            }
            return false;
        }
    }
}
