using System.Collections.Generic;
using UnityEngine;

namespace Breakpoint
{
    /// <summary>
    /// A full-body key pose. The weapon grip is placed on a cylinder around the body
    /// (azimuth / radius / height) and the weapon points by elevation from "outward", so
    /// interpolating two poses sweeps the weapon through a natural arc instead of cutting
    /// through the torso. Arms are solved onto the weapon with IK, so only the weapon is authored.
    /// </summary>
    [System.Serializable]
    public struct Pose
    {
        public float az, r, h;          // grip: azimuth (deg, 0 = forward, + = right), radius (m), height (m)
        public float pitch, yaw, roll;  // weapon: elevation from outward-horizontal (deg; 90 = up, 180 = back), sideways, roll
        public float twist, lean, side; // torso (deg)
        public float crouch, stride;    // hips down (m), front foot forward (m)
        public float release;           // off hand leaves the weapon (0..1)

        public const int Count = 12;

        public static Pose Lerp(Pose a, Pose b, float t)
        {
            var o = new Pose();
            for (int i = 0; i < Count; i++) o[i] = Mathf.LerpUnclamped(a[i], b[i], t);
            return o;
        }

        public float this[int i]
        {
            get
            {
                switch (i)
                {
                    case 0: return az; case 1: return r; case 2: return h; case 3: return pitch; case 4: return yaw; case 5: return roll;
                    case 6: return twist; case 7: return lean; case 8: return side; case 9: return crouch; case 10: return stride; default: return release;
                }
            }
            set
            {
                switch (i)
                {
                    case 0: az = value; break; case 1: r = value; break; case 2: h = value; break; case 3: pitch = value; break;
                    case 4: yaw = value; break; case 5: roll = value; break; case 6: twist = value; break; case 7: lean = value; break;
                    case 8: side = value; break; case 9: crouch = value; break; case 10: stride = value; break; default: release = value; break;
                }
            }
        }

        public static Pose Make(float az, float r, float h, float pitch, float yaw = 0, float roll = 0,
            float twist = 0, float lean = 0, float side = 0, float crouch = 0, float stride = 0, float release = 0)
            => new Pose { az = az, r = r, h = h, pitch = pitch, yaw = yaw, roll = roll, twist = twist, lean = lean, side = side, crouch = crouch, stride = stride, release = release };

        /// <summary>Weapon grip position and rotation in the space whose origin is the body's root.</summary>
        public void Weapon(out Vector3 pos, out Quaternion rot)
        {
            float a = az * Mathf.Deg2Rad;
            var R = new Vector3(Mathf.Sin(a), 0, Mathf.Cos(a));
            var T = new Vector3(Mathf.Cos(a), 0, -Mathf.Sin(a));
            pos = R * r + Vector3.up * (h - crouch * 0.8f);
            float p = pitch * Mathf.Deg2Rad;
            var dir = R * Mathf.Cos(p) + Vector3.up * Mathf.Sin(p);
            var yawQ = Quaternion.AngleAxis(yaw, Vector3.up);
            dir = yawQ * dir;
            T = yawQ * T;
            var up = Vector3.Cross(dir, T);
            rot = Quaternion.LookRotation(dir, up) * Quaternion.Euler(0, 0, roll);
        }
    }

    public class Body : MonoBehaviour
    {
        // proportions (meters)
        public float hipH = 1f, thigh = 0.48f, shin = 0.48f, torso = 0.7f, neckLen = 0.18f;
        public float shoulderW = 0.25f, shoulderY = 0.05f, hipW = 0.13f, upper = 0.32f, fore = 0.3f, offHand = 0.22f;
        public float stanceW = 0.22f, stepThreshold = 0.38f, stepTime = 0.3f, stepLift = 0.14f;
        public bool heavyFeet;

        public Transform pelvis, spine, chest, neck, head, weapon;
        public readonly Transform[] upperArm = new Transform[2], foreArm = new Transform[2], hand = new Transform[2];
        public readonly Transform[] thighT = new Transform[2], shinT = new Transform[2], foot = new Transform[2];

        public Transform lookAt;
        public float omega = 8f, zeta = 1f;
        public Pose target;
        public System.Action<Vector3> onStep;
        public bool frozen;

        Pose cur;
        readonly float[] vel = new float[Pose.Count];
        float flinchX, flinchXv, flinchY, flinchYv, recoil, recoilV, breathe;
        Vector3 lastRoot, rootVel;

        class Foot
        {
            public Vector3 planted, from, to;
            public float t = 1f, yaw;
            public bool Stepping => t < 1f;
        }
        readonly Foot[] feet = { new Foot(), new Foot() };

        // ------------------------------------------------------------------ construction

        /// <summary>Create the joint hierarchy. Visual meshes are attached by the boss builder.</summary>
        public void Rig()
        {
            pelvis = Build.Empty("Pelvis", transform, new Vector3(0, hipH, 0));
            spine = Build.Empty("Spine", pelvis, new Vector3(0, torso * 0.45f, 0));
            chest = Build.Empty("Chest", spine, new Vector3(0, torso * 0.55f, 0));
            neck = Build.Empty("Neck", chest, new Vector3(0, shoulderY + 0.06f, 0));
            head = Build.Empty("Head", neck, new Vector3(0, neckLen, 0));
            weapon = Build.Empty("Weapon", transform, Vector3.zero);
            string[] s = { "L", "R" };
            for (int i = 0; i < 2; i++)
            {
                upperArm[i] = Build.Empty("UpperArm" + s[i], transform, Vector3.zero);
                foreArm[i] = Build.Empty("ForeArm" + s[i], transform, Vector3.zero);
                hand[i] = Build.Empty("Hand" + s[i], transform, Vector3.zero);
                thighT[i] = Build.Empty("Thigh" + s[i], transform, Vector3.zero);
                shinT[i] = Build.Empty("Shin" + s[i], transform, Vector3.zero);
                foot[i] = Build.Empty("Foot" + s[i], transform, Vector3.zero);
            }
            lastRoot = transform.position;
            for (int i = 0; i < 2; i++)
            {
                feet[i].planted = feet[i].to = transform.TransformPoint(new Vector3((i == 0 ? -1 : 1) * stanceW, 0, 0));
                feet[i].yaw = transform.eulerAngles.y;
            }
        }

        public Vector3 ShoulderPos(int i) => chest.TransformPoint(new Vector3((i == 0 ? -1 : 1) * shoulderW, shoulderY, 0));
        public Vector3 HipPos(int i) => pelvis.TransformPoint(new Vector3((i == 0 ? -1 : 1) * hipW, -0.04f, 0));

        public void Snap(Pose p)
        {
            cur = p;
            target = p;
            for (int i = 0; i < Pose.Count; i++) vel[i] = 0;
        }

        /// <summary>Re-plant both feet under the body (after a teleport).</summary>
        public void ResetFeet()
        {
            for (int i = 0; i < 2; i++)
            {
                feet[i].planted = feet[i].to = DesiredFoot(i);
                feet[i].t = 1f;
                feet[i].yaw = transform.eulerAngles.y;
            }
            lastRoot = transform.position;
            rootVel = Vector3.zero;
        }

        public void Flinch(float pitchDeg, float yawDeg)
        {
            flinchXv += pitchDeg * 25f;
            flinchYv += yawDeg * 25f;
        }

        public void Recoil(float amount) => recoilV += amount * 30f;

        // ------------------------------------------------------------------ update

        void LateUpdate()
        {
            if (frozen) return;
            float dt = Mathf.Max(Time.deltaTime, 1e-5f);

            for (int i = 0; i < Pose.Count; i++)
            {
                float x = cur[i], v = vel[i];
                Geo.Spring(ref x, ref v, target[i], omega, dt, zeta);
                cur[i] = x;
                vel[i] = v;
            }
            Geo.Spring(ref flinchX, ref flinchXv, 0f, 9f, dt, 0.35f);
            Geo.Spring(ref flinchY, ref flinchYv, 0f, 9f, dt, 0.35f);
            Geo.Spring(ref recoil, ref recoilV, 0f, 10f, dt, 0.4f);
            breathe += dt;

            var rv = (transform.position - lastRoot) / dt;
            rootVel = Vector3.Lerp(rootVel, rv, 1f - Mathf.Exp(-dt * 10f));
            lastRoot = transform.position;

            // torso
            float bob = 0f;
            for (int i = 0; i < 2; i++) if (feet[i].Stepping) bob += Mathf.Sin(feet[i].t * Mathf.PI) * 0.035f;
            float sway = 0f;
            if (feet[0].Stepping) sway += 0.04f;
            if (feet[1].Stepping) sway -= 0.04f;
            float br = Mathf.Sin(breathe * 1.8f);
            pelvis.localPosition = new Vector3(sway, hipH - cur.crouch + bob * 0.5f, -cur.stride * 0.12f);
            pelvis.localRotation = Quaternion.Euler(cur.lean * 0.25f, cur.twist * 0.3f, cur.side * 0.3f + sway * 60f);
            spine.localRotation = Quaternion.Euler(cur.lean * 0.35f + br * 0.8f, cur.twist * 0.35f, cur.side * 0.35f);
            chest.localRotation = Quaternion.Euler(cur.lean * 0.4f + flinchX + br * 0.6f, cur.twist * 0.35f + flinchY, cur.side * 0.35f);

            // head tracks the target, within what a neck can do
            if (lookAt != null)
            {
                var want = lookAt.position - head.position;
                var lim = Vector3.RotateTowards(chest.forward, want.normalized, 65f * Mathf.Deg2Rad, 0f);
                var q = Quaternion.LookRotation(lim, chest.up);
                neck.rotation = Quaternion.Slerp(neck.rotation, Quaternion.Slerp(chest.rotation, q, 0.45f), 1f - Mathf.Exp(-dt * 8f));
                head.rotation = Quaternion.Slerp(head.rotation, q, 1f - Mathf.Exp(-dt * 8f));
            }

            // weapon: the main hand (right) reaches for the authored grip; the weapon goes where the hand actually got to,
            // so the grip never detaches from the hand. The off hand then holds further along the handle.
            cur.Weapon(out var gp, out var gr);
            weapon.rotation = transform.rotation * gr * Quaternion.Euler(-recoil, 0, 0);
            var poleR = chest.TransformDirection(new Vector3(1f, -1.1f, -0.5f));
            var reached = Geo.TwoBone(upperArm[1], foreArm[1], ShoulderPos(1), transform.TransformPoint(gp), poleR, upper, fore);
            weapon.position = reached;
            hand[1].SetPositionAndRotation(reached, weapon.rotation);

            var offT = weapon.TransformPoint(new Vector3(0, 0, -offHand));
            var rest = pelvis.TransformPoint(new Vector3(-hipW * 2.4f, 0.15f, 0.1f));
            float rel = Mathf.Clamp01(cur.release);
            offT = Vector3.Lerp(offT, rest, rel);
            var poleL = chest.TransformDirection(new Vector3(-1f, -1.1f, -0.5f));
            var endL = Geo.TwoBone(upperArm[0], foreArm[0], ShoulderPos(0), offT, poleL, upper, fore);
            hand[0].SetPositionAndRotation(endL, rel < 0.5f ? weapon.rotation : foreArm[0].rotation);

            // legs
            StepFeet(dt);
            for (int i = 0; i < 2; i++)
            {
                var f = feet[i];
                var p = f.Stepping
                    ? Vector3.Lerp(f.from, f.to, Geo.Smooth(f.t)) + Vector3.up * Mathf.Sin(f.t * Mathf.PI) * stepLift
                    : f.planted;
                var ankle = p + Vector3.up * 0.08f;
                float sgn = i == 0 ? -1f : 1f;
                var pole = transform.forward + transform.right * sgn * 0.2f;
                var end = Geo.TwoBone(thighT[i], shinT[i], HipPos(i), ankle, pole, thigh, shin);
                float toe = f.Stepping ? Mathf.Sin(f.t * Mathf.PI) * -20f : 0f;
                foot[i].SetPositionAndRotation(end, Quaternion.Euler(toe, f.yaw, 0));
            }
        }

        Vector3 DesiredFoot(int i)
        {
            float sgn = i == 0 ? -1f : 1f;
            float z = (i == 0 ? 1f : -1f) * (cur.stride * 0.5f + 0.06f);
            return transform.TransformPoint(new Vector3(sgn * stanceW, 0, z)) + Geo.Flat(rootVel) * 0.2f;
        }

        void StepFeet(float dt)
        {
            float speed = Geo.Flat(rootVel).magnitude;
            float dur = Mathf.Clamp(stepTime - speed * 0.025f, stepTime * 0.5f, stepTime);
            for (int i = 0; i < 2; i++)
            {
                var f = feet[i];
                if (!f.Stepping) continue;
                f.t = Mathf.Min(1f, f.t + dt / dur);
                f.to = Vector3.Lerp(f.to, Flatten(DesiredFoot(i)), 0.2f);
                if (f.t >= 1f)
                {
                    f.planted = f.to;
                    onStep?.Invoke(f.planted);
                }
            }
            if (feet[0].Stepping || feet[1].Stepping)
            {
                // a fast body may start its second step before the first lands
                if (speed < 2.5f) return;
                if (feet[0].Stepping && feet[0].t < 0.6f) return;
                if (feet[1].Stepping && feet[1].t < 0.6f) return;
            }
            int best = -1;
            float bestErr = 0f;
            for (int i = 0; i < 2; i++)
            {
                if (feet[i].Stepping) continue;
                var want = Flatten(DesiredFoot(i));
                float err = (want - feet[i].planted).magnitude;
                float yawErr = Mathf.Abs(Mathf.DeltaAngle(feet[i].yaw, transform.eulerAngles.y)) / 45f * stepThreshold;
                err = Mathf.Max(err, yawErr);
                if (err > stepThreshold && err > bestErr) { best = i; bestErr = err; }
            }
            if (best >= 0)
            {
                var f = feet[best];
                f.from = f.planted;
                f.to = Flatten(DesiredFoot(best));
                f.yaw = transform.eulerAngles.y;
                f.t = 0f;
            }
        }

        static Vector3 Flatten(Vector3 p) { p.y = 0f; return p; }

        // ------------------------------------------------------------------ death

        /// <summary>The body comes apart: every armor piece becomes a physics object.</summary>
        public List<Rigidbody> Collapse(Transform into)
        {
            frozen = true;
            var bodies = new List<Rigidbody>();
            var rends = GetComponentsInChildren<MeshRenderer>();
            foreach (var r in rends)
            {
                if (r.GetComponent<TextMesh>() != null) continue;
                var t = r.transform;
                var vel0 = rootVel * 0.5f + Random.insideUnitSphere * 0.45f + Vector3.up * Random.Range(0f, 0.7f);
                t.SetParent(into, true);
                var mf = r.GetComponent<MeshFilter>();
                if (mf == null || mf.sharedMesh == null) continue;
                var box = r.gameObject.AddComponent<BoxCollider>();
                var b = mf.sharedMesh.bounds;
                box.center = b.center;
                box.size = Vector3.Max(b.size, Vector3.one * 0.03f);
                var rb = r.gameObject.AddComponent<Rigidbody>();
                rb.mass = Mathf.Clamp(b.size.x * b.size.y * b.size.z * Vector3.Scale(t.lossyScale, Vector3.one).magnitude * 50f, 0.2f, 20f);
                rb.linearVelocity = vel0;
                rb.angularVelocity = Random.insideUnitSphere * 2f;
                rb.interpolation = RigidbodyInterpolation.Interpolate;
                bodies.Add(rb);
            }
            return bodies;
        }
    }

    /// <summary>
    /// A hanging piece (skirt plate, tassel, bell clapper) that swings when its parent accelerates.
    /// </summary>
    public class Dangle : MonoBehaviour
    {
        public float stiffness = 9f, damping = 0.25f, response = 4f, limit = 35f;
        Quaternion rest;
        Vector3 lastPos, lastVel;
        float ax, axv, az, azv;

        void Start()
        {
            rest = transform.localRotation;
            lastPos = transform.position;
        }

        void LateUpdate()
        {
            float dt = Mathf.Max(Time.deltaTime, 1e-5f);
            var v = (transform.position - lastPos) / dt;
            var acc = (v - lastVel) / dt;
            lastPos = transform.position;
            lastVel = v;
            acc = Vector3.ClampMagnitude(acc, 60f);
            var parent = transform.parent;
            var local = parent != null ? parent.InverseTransformDirection(acc) : acc;
            float tx = Mathf.Clamp(-local.z * response, -limit, limit);
            float tz = Mathf.Clamp(local.x * response, -limit, limit);
            Geo.Spring(ref ax, ref axv, tx, stiffness, dt, damping);
            Geo.Spring(ref az, ref azv, tz, stiffness, dt, damping);
            transform.localRotation = rest * Quaternion.Euler(ax, 0, az);
        }
    }
}
