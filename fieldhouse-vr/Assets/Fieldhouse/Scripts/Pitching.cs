using UnityEngine;

namespace Fieldhouse
{
    public enum PitchKind { Tee, Fastball, Changeup, Curveball }

    /// <summary>A pitch, fully described: every client that has this can simulate exactly the same flight.</summary>
    public struct Pitch
    {
        public PitchKind kind;
        public float mph;
        public Vector3 target;   // where it crosses the front of the plate
        public BallState release;
        public bool strike;

        public string Describe()
        {
            if (kind == PitchKind.Tee) return "Ball on the tee";
            string where = Mathf.Abs(target.x) < 0.1f ? "middle" : (target.x > 0f ? "right side" : "left side");
            string height = target.y < 0.6f ? "low" : target.y > 0.95f ? "up" : "belt-high";
            return $"{kind} {Mathf.RoundToInt(mph)} mph, {height} {where}" + (strike ? "" : "  (ball)");
        }
    }

    /// <summary>
    /// The pitching side of the batting drill: pitch selection by level, and an aim solver that finds the release
    /// velocity that puts a pitch of a given speed and spin on a target, using the same integrator as the flight.
    /// </summary>
    public static class Pitching
    {
        public const float Dt = 1f / 240f;
        public const float MphToMs = 0.44704f;
        /// <summary>Where the machine's arm lets go (top of its arc, just in front of the hub).</summary>
        public static readonly Vector3 Release = new Vector3(0f, 2.14f, World.MoundDist - 0.52f);
        public static readonly Vector3 TeeSpot = new Vector3(0f, 0.8f, 0.18f);

        public static readonly string[] LevelNames = { "Tee work", "Front toss", "Batting practice", "Live arm" };
        public static readonly string[] LevelWhat =
        {
            "Ball sits on the tee. Learn the contact point and a level, upward swing.",
            "Slow pitches down the middle. Time it and stay through the ball.",
            "Real BP speed, moving around the zone. Hit it where it's pitched.",
            "Fastballs, changeups and curves, some out of the zone. Swing at strikes only.",
        };

        /// <summary>The strike zone for a batter of this standing eye height: knees to the midpoint of the torso.</summary>
        public static void Zone(float eyeHeight, out float lo, out float hi)
        {
            float h = eyeHeight + 0.1f; // body height
            lo = h * 0.27f;
            hi = h * 0.6f;
        }

        public static Pitch Make(int level, System.Random r, float zoneLo, float zoneHi)
        {
            float R() => (float)r.NextDouble();
            var p = new Pitch();
            if (level <= 0)
            {
                p.kind = PitchKind.Tee;
                p.target = new Vector3(TeeSpot.x, Mathf.Lerp(zoneLo, zoneHi, 0.45f), TeeSpot.z);
                p.release = new BallState { pos = p.target };
                p.strike = true;
                return p;
            }
            float strikeChance = level == 1 ? 1f : level == 2 ? 0.85f : 0.62f;
            p.strike = R() < strikeChance;
            float spread = level == 1 ? 0.25f : 1f;
            float zx, zy;
            if (p.strike)
            {
                zx = (R() * 2f - 1f) * (World.PlateHalf - 0.02f) * spread;
                zy = Mathf.Lerp(zoneLo + 0.05f, zoneHi - 0.05f, 0.5f + (R() - 0.5f) * spread);
            }
            else
            {
                // just off the plate or below the knees: the pitches a disciplined hitter takes
                int miss = r.Next(3);
                zx = miss == 0 ? (World.PlateHalf + 0.08f + R() * 0.15f) * (R() < 0.5f ? -1f : 1f) : (R() * 2f - 1f) * 0.15f;
                zy = miss == 1 ? zoneLo - 0.12f - R() * 0.15f : miss == 2 ? zoneHi + 0.1f + R() * 0.15f : Mathf.Lerp(zoneLo, zoneHi, R());
            }
            p.target = new Vector3(zx, zy, 0f);

            Vector3 spin;
            if (level == 1) { p.kind = PitchKind.Fastball; p.mph = 44f + R() * 4f; spin = new Vector3(120f, 0, 0); }
            else if (level == 2) { p.kind = PitchKind.Fastball; p.mph = 58f + R() * 6f; spin = new Vector3(190f, 0, 0); }
            else
            {
                float k = R();
                if (k < 0.6f) { p.kind = PitchKind.Fastball; p.mph = 74f + R() * 8f; spin = new Vector3(230f, 0, -20f); }
                else if (k < 0.82f) { p.kind = PitchKind.Changeup; p.mph = 64f + R() * 5f; spin = new Vector3(150f, 0, -30f); }
                else { p.kind = PitchKind.Curveball; p.mph = 62f + R() * 5f; spin = new Vector3(-240f, 0, 60f); }
            }
            p.release = Solve(p.target, p.mph * MphToMs, spin);
            return p;
        }

        /// <summary>Shooting method: adjust the aim point until the simulated pitch crosses the plate on target.</summary>
        public static BallState Solve(Vector3 target, float speed, Vector3 spin)
        {
            var aim = target;
            BallState s = default;
            for (int it = 0; it < 8; it++)
            {
                s = new BallState { pos = Release, vel = (aim - Release).normalized * speed, spin = spin };
                var at = CrossAt(s, target.z, out _);
                var miss = at - target;
                miss.z = 0;
                if (miss.magnitude < 0.003f) break;
                aim -= miss;
            }
            return s;
        }

        /// <summary>Simulates a released pitch to the plane z, returns where it crosses and how long it took.</summary>
        public static Vector3 CrossAt(BallState s, float z, out float time)
        {
            float t0 = s.t;
            for (int i = 0; i < 2000 && s.pos.z > z; i++)
            {
                var prev = s.pos;
                s.Step(BallSpec.Baseball, Dt);
                if (s.pos.z <= z)
                {
                    float u = (prev.z - z) / Mathf.Max(1e-6f, prev.z - s.pos.z);
                    time = s.t - Dt * (1f - u) - t0;
                    return Vector3.Lerp(prev, s.pos, u);
                }
            }
            time = s.t - t0;
            return s.pos;
        }
    }

    /// <summary>
    /// A swing as a function of time: the bat sweeps around a pivot at the batter's body so that its sweet spot passes
    /// through the aim point at the moment of contact, moving toward the pitcher at a given attack angle. Used by the
    /// desktop swing and by the bots, so their bat speed and contact obey the same physics as a tracked VR swing.
    /// Inside pitches are met further out front with the hands close to the body; outside ones deeper, arms extended.
    /// </summary>
    public struct Sweep
    {
        public float start, speed, attack;
        public Vector3 aim;
        public int side; // +1: right-handed batter (stands on the -x side of the plate), -1: left-handed
        public const float Range = 140f; // degrees either side of contact

        public static Vector3 ContactPoint(Vector3 aim, int side)
        {
            // meet inside pitches out front, outside pitches deeper
            float inside = Mathf.Clamp(-aim.x * side, -0.35f, 0.35f);
            return new Vector3(aim.x, aim.y, 0.25f + inside * 0.6f);
        }

        void Frame(out Vector3 pivot, out Vector3 r, out Vector3 axis)
        {
            var p = ContactPoint(aim, side);
            float droop = Mathf.Clamp((0.95f - p.y) * 0.5f, 0f, 0.3f);
            pivot = new Vector3(-0.85f * side, p.y + droop, -0.05f);
            r = p - pivot;
            var rdir = r.normalized;
            var v = new Vector3(0, Mathf.Sin(attack * Mathf.Deg2Rad), Mathf.Cos(attack * Mathf.Deg2Rad));
            v = (v - rdir * Vector3.Dot(v, rdir)).normalized;
            axis = Vector3.Cross(rdir, v).normalized;
        }

        float Omega(float radius) => speed / Mathf.Max(0.3f, radius); // rad/s

        public float Duration
        {
            get { Frame(out _, out var r, out _); return Range * Mathf.Deg2Rad * Mathf.PI / Omega(r.magnitude); }
        }

        public float ContactTime => start + Duration * 0.5f;
        public bool Active(float t) => t >= start - 0.05f && t <= start + Duration + 0.45f;

        public BatPose At(float t)
        {
            Frame(out var pivot, out var r, out var axis);
            float u = Mathf.Clamp01((t - start) / Duration);
            float phi = -Range * Mathf.Cos(Mathf.PI * u);
            var dir = Quaternion.AngleAxis(phi, axis) * r.normalized;
            float knobR = Mathf.Max(0.05f, r.magnitude - Bat.SweetSpot);
            var knob = pivot + dir * knobR;
            var up = Vector3.Cross(dir, axis);
            return new BatPose { knob = knob, rot = Quaternion.LookRotation(dir, up.sqrMagnitude > 1e-4f ? up : Vector3.up) };
        }

        /// <summary>The ready position: hands by the rear shoulder, bat angled up and back.</summary>
        public static BatPose Stance(Vector3 feet, int side)
        {
            var f = new Vector3(side, 0, 0);            // facing the plate
            var right = Vector3.Cross(Vector3.up, f);  // toward the catcher for a righty
            var knob = feet + right * 0.18f + Vector3.up * 1.28f + f * 0.2f;
            var dir = (Vector3.up * 0.8f + right * 0.5f - f * 0.25f).normalized;
            return new BatPose { knob = knob, rot = Quaternion.LookRotation(dir, f) };
        }
    }
}
