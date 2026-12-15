using System.Collections.Generic;
using UnityEngine;

namespace Fieldhouse
{
    /// <summary>
    /// Shooting practice on a regulation hoop with a rebounder that passes every ball back. The skill: a repeatable
    /// shot with the right arc, depth and line.
    ///
    /// In VR you hold the ball with grip or trigger and shoot it: it leaves your hand with your hand's velocity and the
    /// backspin of your wrist snap. On desktop you aim with the mouse (look higher for more arc) and hold the button to
    /// set power. Each shot is measured the way shooting-tracking systems do it, at the rim: entry angle (45 deg is ideal),
    /// depth (a couple of inches past the center is ideal), left-right, plus release angle, speed and backspin. The coach
    /// names the one fix that matters most. An optional VR assist evens out controller tracking noise without taking
    /// the arc decision away from you.
    ///
    /// Match mode is Around the World with the other players: one shot a turn, make it to move to the next spot.
    /// Remote shots arrive as a release state (position, velocity, spin) and the host owns the ball from there.
    /// </summary>
    public class Shooting : Venue
    {
        const float MToIn = 39.37f;
        static readonly Vector3 Rim = World.RimCenter;
        static readonly Vector3 HoopFlat = new Vector3(0, 0, World.RimCenter.z);
        const float IdealDepth = 0.05f; // ~2 in past the center of the rim (11 in past the front edge)

        static readonly string[] LevelNames = { "Form shooting", "Free throws", "Around the world", "Three-pointers" };
        static readonly string[] LevelWhat =
        {
            "Close and straight on. One smooth motion: elbow under the ball, snap the wrist.",
            "From the line, 15 feet. Same arc, same depth, every time.",
            "Five spots around the key. Square up to the rim from every angle.",
            "Five spots beyond the arc. Legs for power, same release.",
        };

        int level = 2;
        float assist;
        Panel board, coach;
        Transform rebounder, netT;
        BallView ballV;
        BallState bs;
        enum Mode { Held, Live, Pass, Collected }
        Mode mode = Mode.Collected;
        int owner = -1, receiver;
        float modeT;
        readonly List<Contact> contacts = new List<Contact>();
        readonly List<Transform> spotMarks = new List<Transform>();
        int spot, shotsAtSpot;

        // desktop shot state
        bool charging;
        float chargeT;
        float shotPose;

        // VR holding
        bool holdL, holdR;
        float lastHeld;

        // the shot in the air
        class Shot
        {
            public int shooter, spot;
            public Vector3 fwd, rgt;
            public float releaseAngle, releaseSpeed, spinRps, releaseH;
            public bool crossed, made, decided, board, assisted;
            public int rimHits;
            public float depth, lr, entry, closest = 99f, start;
            public Vector3 closestOff;
        }
        Shot shot;
        float netWobble;

        // stats
        int attempts, makes, swishes, streak, bestStreak;
        readonly int[] spotMakes = new int[5], spotTries = new int[5];

        // match: Around the World
        readonly int[] progress = new int[4];
        int turn = -1;
        bool matchOver;
        float turnAt, matchEndAt;

        // ---------------------------------------------------------------- setup

        public override void Begin(Game g, Area a)
        {
            base.Begin(g, a);
            rebounder = a.anchors["rebounder"];
            netT = a.anchors["net"];
            board = new Panel(a.root, a.anchors["board"].position + new Vector3(0, 2.2f, -0.1f), Vector3.zero, 9.5f, 8, 0.42f, new Color(0.01f, 0.015f, 0.03f, 1f), new Color(1f, 0.6f, 0.2f));
            coach = player.Vr ? new Panel(a.root, Vector3.zero, Vector3.zero, 1.25f, 8, 0.055f, new Color(0.02f, 0.03f, 0.06f, 0.85f), new Color(1f, 0.7f, 0.3f)) : hud.card;
            ballV = BallView.Basketball(a.dyn);
            assist = player.Vr ? 0.35f : 0f;
            net.SpawnAvatars(a.dyn, Avatar.Kit.Basketball, id => (SidelineSpot(id), SidelineYaw(id)));
            level = PlayerPrefs.GetInt("fieldhouse.shootLevel", 2);
            SetLevel(level, false);
            Sfx.SetMusic(Sfx.Music.None);
            hud.Big("SHOOTING PRACTICE", LevelNames[level] + "  -  " + LevelWhat[level], 4f, new Color(1f, 0.75f, 0.4f));
            hud.Hint(player.Vr
                ? "Grip or trigger to hold. Shoot it like a real ball.  A: level   X: Around the World   B: network   stick click: assist"
                : "Mouse: aim (look higher = more arc)   Hold click: power, release to shoot   1-4: level   M: match   G: assist", 7f);
            Collect(0.8f);
            ShowCoachIdle();
        }

        static Vector3 SidelineSpot(int id) => id == 0 ? new Vector3(0, 0, 6f) : new Vector3(id == 2 ? 7.4f : -7.4f, 0, id == 3 ? 4.5f : 7.5f);
        static float SidelineYaw(int id) => id == 2 ? -60f : 60f;

        // ---------------------------------------------------------------- spots

        int SpotCount => level <= 1 ? 1 : 5;

        Vector3 SpotPos(int lv, int k)
        {
            if (lv == 0) return HoopFlat + Vector3.back * 1.9f;
            if (lv == 1) return HoopFlat + Vector3.back * 4.19f;
            float r = lv == 2 ? 4.6f : 6.95f;
            float[] bear = lv == 2 ? new[] { -68f, -34f, 0f, 34f, 68f } : new[] { -72f, -36f, 0f, 36f, 72f };
            return HoopFlat + World.Bearing(180f + bear[k]) * r;
        }

        static float FaceHoop(Vector3 from) { var d = HoopFlat - Geo.Flat(from); return Mathf.Atan2(d.x, d.z) * Mathf.Rad2Deg; }

        void BuildSpots(int lv)
        {
            foreach (var t in spotMarks) if (t != null) Object.Destroy(t.gameObject);
            spotMarks.Clear();
            int n = lv <= 1 ? 1 : 5;
            for (int k = 0; k < n; k++)
            {
                var p = SpotPos(lv, k);
                var m = Build.Empty("Spot", area.dyn, p + Vector3.up * 0.008f);
                Build.Mesh(World.Disc(0.32f, 24), m, Vector3.zero, Mat.Lit(new Color(1f, 0.45f, 0.1f), 0.5f), default, null, false);
                var t = Build.Text(m, (k + 1).ToString(), new Vector3(0, 0.004f, 0), 0.32f, Color.white, TextAnchor.MiddleCenter, true);
                t.transform.rotation = Quaternion.Euler(90, FaceHoop(p), 0);
                spotMarks.Add(m);
            }
        }

        void Highlight(int k)
        {
            for (int i = 0; i < spotMarks.Count; i++)
                spotMarks[i].localScale = Vector3.one * (i == k ? 1.25f : 0.85f);
        }

        void PlaceLocalAt(int k)
        {
            var p = SpotPos(match ? 2 : level, k);
            player.MoveLocked = true;
            player.Teleport(p, FaceHoop(p), player.Vr ? 0f : -14f);
            Highlight(k);
            if (player.Vr)
            {
                // the coach's card stands off your guide-hand side, angled toward you
                var f = (HoopFlat - p).normalized;
                var side = Vector3.Cross(Vector3.up, f) * (player.LeftHanded ? 1f : -1f);
                var at = p + f * 1.6f + side * 1.5f + Vector3.up * 1.7f;
                coach.root.position = at;
                coach.root.rotation = Quaternion.LookRotation(Geo.Flat(at - (p + Vector3.up * 1.6f)));
            }
            else player.FlatPose = FlatHands;
        }

        void SetLevel(int l, bool announce)
        {
            level = Mathf.Clamp(l, 0, 3);
            PlayerPrefs.SetInt("fieldhouse.shootLevel", level);
            spot = level <= 1 ? 0 : 0;
            shotsAtSpot = 0;
            System.Array.Clear(spotMakes, 0, 5);
            System.Array.Clear(spotTries, 0, 5);
            BuildSpots(level);
            if (!match) PlaceLocalAt(spot);
            if (announce)
            {
                Sfx.Ding(1f + level * 0.08f);
                hud.Big(LevelNames[level], LevelWhat[level], 3.2f, new Color(1f, 0.75f, 0.4f));
                ShowCoachIdle();
            }
        }

        // ---------------------------------------------------------------- tick

        public override void Tick(float dt)
        {
            float now = Time.time;
            modeT += dt;
            if (!match)
            {
                int n = player.NumberPressed;
                if (n >= 0) SetLevel(n, true);
                if (player.LevelPressed) SetLevel((level + 1) % 4, true);
            }
            if (player.ModePressed) { if (match) StopMatch("Back to practice."); else StartMatch(); }
            if (player.AssistPressed)
            {
                assist = assist < 0.1f ? 0.35f : assist < 0.5f ? 0.7f : 0f;
                hud.Hint(assist <= 0f ? "Assist off: every shot is exactly what your hand did." : $"Assist {assist * 100:0}%: smooths tracking noise in speed and line. Your arc is always yours.", 3f);
            }

            switch (mode)
            {
                case Mode.Held: UpdateHeld(dt); break;
                case Mode.Live: case Mode.Pass: Simulate(dt); break;
                case Mode.Collected:
                    ballV.Hold(rebounder.position, Quaternion.identity);
                    if (modeT >= 0f) PassTo(receiver);
                    break;
            }
            if (pendingShot != null)
            {
                // a remote release: launch it when their (interpolated, slightly delayed) avatar reaches the release
                var from = net.peers[pendingShot.from];
                if (now >= pendingShot.launch.t + from.InterpDelay)
                {
                    var l = pendingShot.launch;
                    pendingShot = null;
                    Launch(from.id, l.pos, l.vel, l.spin);
                }
            }
            if (match) MatchFlow(now);

            netWobble = Mathf.Max(0f, netWobble - dt * 2.5f);
            if (netT != null) netT.localScale = new Vector3(1f - netWobble * 0.15f, 1f + netWobble * 0.25f, 1f - netWobble * 0.15f);
            net.focus = mode == Mode.Held && owner == 0 ? player.HeadPos : ballV.transform.position;
            UpdateBoard();
            if (!player.Vr) hud.Meter(charging, Ping(chargeT), new Color(1f, 0.6f, 0.15f, 0.95f));
            if (!player.Vr) hud.Reticle(owner == 0 && mode == Mode.Held, player.HeadPos + player.Head.forward * 3f, 0.008f);
        }

        static float Ping(float t) { float u = Mathf.Repeat(t / 1.1f, 2f); return u < 1f ? u : 2f - u; }

        // ---------------------------------------------------------------- holding and releasing

        Vector3 Palm(Transform hand, bool left) => hand.TransformPoint(new Vector3(left ? 0.075f : -0.075f, -0.01f, 0.06f));

        void UpdateHeld(float dt)
        {
            if (owner != 0)
            {
                // a remote player holds it: it sits between their hands, as streamed
                var av = net.peers[owner].avatar;
                if (av != null)
                {
                    var mid = (av.handLPos + av.handRPos) * 0.5f + av.headRot * Vector3.forward * 0.08f;
                    ballV.Hold(mid, Quaternion.identity);
                }
                return;
            }
            if (player.Vr) VrHold();
            else FlatHold(dt);
        }

        void VrHold()
        {
            bool l = player.Hold(true) > 0.35f, r = player.Hold(false) > 0.35f;
            var pl = Palm(player.LeftHand, true);
            var pr = Palm(player.RightHand, false);
            var c = ballV.transform.position;
            // a hand that closes near the ball joins the hold
            holdL = l && (holdL || (pl - c).magnitude < 0.22f);
            holdR = r && (holdR || (pr - c).magnitude < 0.22f);
            if (holdL || holdR)
            {
                lastHeld = Time.time;
                Vector3 p = holdL && holdR ? (pl + pr) * 0.5f + Geo.Flat(player.Head.forward).normalized * 0.02f : holdL ? pl : pr;
                ballV.Hold(p, (holdR ? player.RightHand : player.LeftHand).rotation);
                return;
            }
            // nothing holding: if it was just released with some speed, that's a shot
            var shooter = player.Dominant;
            var v = player.HandVelocity(shooter, 0.05f);
            var other = player.OffHand;
            var vo = player.HandVelocity(other, 0.05f);
            if (vo.magnitude > v.magnitude * 1.3f) { shooter = other; v = vo; }
            if (Time.time - lastHeld < 0.15f && v.magnitude > 1.5f)
            {
                var w = player.HandAngularVelocity(shooter, 0.06f);
                var axis = Vector3.Cross(v, Vector3.up).normalized;
                float back = Mathf.Clamp(-Vector3.Dot(w, axis) * 0.8f, -15f, 40f);
                Launch(0, c, v, axis * back);
            }
            else
            {
                // dropped: let it fall, and pass it back after a moment
                bs = new BallState { pos = c, vel = v };
                SetMode(Mode.Pass);
                receiver = 0;
            }
        }

        void FlatHold(float dt)
        {
            var h = player.Head;
            if (player.FirePressed && !charging) { charging = true; chargeT = 0f; }
            // -auto (dev): the computer squares up and shoots, with a little human scatter in power
            if (Game.Auto && !charging && modeT > 1.4f) { charging = true; chargeT = Random.Range(-0.05f, 0.05f); }
            if (charging) chargeT += dt;
            shotPose = Mathf.MoveTowards(shotPose, charging ? 1f : 0f, dt / 0.22f);
            var chest = h.TransformPoint(new Vector3(0.04f, -0.34f, 0.36f));
            // set point low and to the shooting side so the rim stays in view while you charge
            var set = h.TransformPoint(new Vector3(player.LeftHanded ? -0.2f : 0.2f, -0.12f, 0.42f));
            ballV.Hold(Vector3.Lerp(chest, set, Geo.Smooth(shotPose)), h.rotation);
            if (charging && (player.FireReleased || Game.Auto && chargeT > AutoCharge()))
            {
                charging = false;
                float power = Ping(chargeT);
                float speed = Mathf.Lerp(5.0f, 10.5f, power);
                // look direction sets the line; looking up adds arc: launch angle = look angle + 30 deg
                float look = -player.Pitch;
                float elev = Mathf.Clamp(look + 30f, 20f, 75f) * Mathf.Deg2Rad;
                var yawDir = Geo.Flat(h.forward).normalized;
                var dir = yawDir * Mathf.Cos(elev) + Vector3.up * Mathf.Sin(elev);
                var axis = Vector3.Cross(dir, Vector3.up).normalized;
                // released on your eye line, so the line you look is the line it flies
                var from = h.TransformPoint(new Vector3(0f, 0.12f, 0.32f));
                if (Game.Auto)
                {
                    // dev: solve the speed that reaches ideal depth, then scatter it like a good shooter. Even 2%
                    // of speed is +-15 cm of depth, which is the whole margin at the rim: that's what the drill teaches.
                    float ideal = IdealSpeed(from, dir, axis * 16f);
                    if (ideal > 0f) speed = ideal * (1f + Random.Range(-0.012f, 0.008f));
                    dir = Quaternion.Euler(0, Random.Range(-0.6f, 0.6f), 0) * dir;
                }
                Launch(0, from, dir * speed, axis * 16f);
            }
        }

        /// <summary>Dev "-auto": hold long enough for a reasonable shot from this spot.</summary>
        float AutoCharge()
        {
            float d = Geo.Flat(player.HeadPos - HoopFlat).magnitude;
            float want = Mathf.InverseLerp(5.0f, 10.5f, 5.95f + d * 0.43f);
            return want * 1.1f;
        }

        void FlatHands()
        {
            var b = ballV.transform.position;
            var h = player.Head;
            bool lefty = player.LeftHanded;
            var shoot = lefty ? player.LeftHand : player.RightHand;
            var guide = lefty ? player.RightHand : player.LeftHand;
            if (mode == Mode.Held && owner == 0)
            {
                shoot.SetPositionAndRotation(b - h.forward * 0.12f + h.right * (lefty ? -0.03f : 0.03f) - h.up * 0.04f, h.rotation * Quaternion.Euler(-60, 0, 0));
                guide.SetPositionAndRotation(b + h.right * (lefty ? 0.12f : -0.12f), h.rotation * Quaternion.Euler(0, lefty ? -90 : 90, 0));
            }
            else
            {
                // follow-through: the shooting hand reaches toward the rim, wrist dropped ("hand in the cookie jar")
                float k = Mathf.Clamp01(1f - modeT / 1.2f);
                shoot.SetPositionAndRotation(h.TransformPoint(Vector3.Lerp(new Vector3(0.2f, -0.45f, 0.3f), new Vector3(0.08f, 0.12f, 0.55f), k)), h.rotation * Quaternion.Euler(Mathf.Lerp(-10f, 50f, k), 0, 0));
                guide.SetPositionAndRotation(h.TransformPoint(new Vector3(lefty ? 0.2f : -0.2f, -0.45f, 0.3f)), h.rotation);
            }
        }

        // ---------------------------------------------------------------- the shot

        void Launch(int who, Vector3 pos, Vector3 vel, Vector3 spin)
        {
            var fwd = Geo.Flat(HoopFlat - pos).normalized;
            var s = new Shot
            {
                shooter = who, spot = match ? progress[who] : spot, fwd = fwd, rgt = Vector3.Cross(Vector3.up, fwd), start = Time.time,
                releaseSpeed = vel.magnitude,
                releaseAngle = Mathf.Atan2(vel.y, Geo.Flat(vel).magnitude) * Mathf.Rad2Deg,
                spinRps = Vector3.Dot(spin, Vector3.Cross(vel, Vector3.up).normalized) / (2f * Mathf.PI),
                releaseH = pos.y,
            };
            if (who == 0 && assist > 0f && player.Vr) { vel = Assist(pos, vel, spin); s.assisted = true; }
            shot = s;
            bs = new BallState { pos = pos, vel = vel, spin = spin, t = Time.time };
            if (Game.Auto) Debug.Log($"[Shot] launch by {who} from {pos:F2} vel {vel:F2} spin {spin:F1} toRim {Rim - pos:F2} predictedDepth {DepthAt(pos, vel, spin, Geo.Flat(Rim - pos).normalized):F2}");
            owner = -1;
            holdL = holdR = false;
            SetMode(Mode.Live);
            Sfx.Swing(pos, 8f);
        }

        /// <summary>
        /// VR assist: keep the player's launch angle, nudge speed toward the one that reaches ideal depth, and the line
        /// toward the rim, by the assist fraction. Tracking noise in a release velocity is a few percent; this evens it.
        /// </summary>
        Vector3 Assist(Vector3 pos, Vector3 vel, Vector3 spin)
        {
            var h = Geo.Flat(vel);
            var toRim = Geo.Flat(Rim - pos).normalized;
            float yawErr = Vector3.SignedAngle(h.normalized, toRim, Vector3.up);
            var dirH = Quaternion.Euler(0, Mathf.Clamp(yawErr, -8f, 8f) * assist, 0) * h.normalized;
            float elev = Mathf.Atan2(vel.y, h.magnitude);
            var dir = dirH * Mathf.Cos(elev) + Vector3.up * Mathf.Sin(elev);
            float ideal = IdealSpeed(pos, dir, spin);
            if (ideal <= 0f) return dir * vel.magnitude;
            float sp = Mathf.Lerp(vel.magnitude, ideal, assist);
            return dir * sp;
        }

        /// <summary>Bisection on launch speed for a given direction: lands IdealDepth past the rim center.</summary>
        static float IdealSpeed(Vector3 pos, Vector3 dir, Vector3 spin)
        {
            if (dir.y < 0.2f) return -1f;
            var fwd = Geo.Flat(Rim - pos).normalized;
            float lo = 2f, hi = 16f;
            for (int i = 0; i < 16; i++)
            {
                float mid = (lo + hi) * 0.5f;
                float d = DepthAt(pos, dir * mid, spin, fwd);
                if (d < IdealDepth) lo = mid; else hi = mid;
            }
            return (lo + hi) * 0.5f;
        }

        static float DepthAt(Vector3 pos, Vector3 vel, Vector3 spin, Vector3 fwd)
        {
            var s = new BallState { pos = pos, vel = vel, spin = spin };
            bool up = false;
            for (int i = 0; i < 240 * 4; i++)
            {
                var prev = s.pos;
                s.Step(BallSpec.Basketball, 1f / 240f);
                if (s.pos.y > Rim.y) up = true;
                if (up && prev.y >= Rim.y && s.pos.y < Rim.y) return Vector3.Dot(Geo.Flat(s.pos - Rim), fwd);
                if (s.pos.y < 0f) break;
            }
            return -9f; // never got up there: short
        }

        void SetMode(Mode m) { mode = m; modeT = 0f; }

        void Simulate(float dt)
        {
            var spec = BallSpec.Basketball;
            int steps = Mathf.Clamp(Mathf.CeilToInt(dt * 240f), 1, 20);
            float h = dt / steps;
            for (int k = 0; k < steps; k++)
            {
                var prev = bs.pos;
                bs.Step(spec, h);
                contacts.Clear();
                Physics2.Resolve(ref bs, spec, area.shapes, contacts);
                foreach (var c in contacts)
                {
                    if (c.speed < 0.4f) continue;
                    if (c.surface == Surface.Rim) { Sfx.Rim(c.point, c.speed); if (shot != null && !shot.decided) { shot.rimHits++; } }
                    else if (c.surface == Surface.Board) { Sfx.Board(c.point, c.speed); if (shot != null && !shot.decided) shot.board = true; }
                    else Sfx.Bounce(c.point, c.speed);
                }
                // the net grabs the ball as it drops through
                var off = Geo.Flat(bs.pos - Rim);
                if (bs.pos.y < Rim.y && bs.pos.y > Rim.y - 0.45f && off.magnitude < World.RimRadius)
                {
                    bs.vel.x *= 1f - 6f * h;
                    bs.vel.z *= 1f - 6f * h;
                    if (bs.vel.y < -1.5f) bs.vel.y *= 1f - 3f * h;
                }
                if (mode == Mode.Live && shot != null && !shot.decided) Track(prev);
            }
            ballV.state = bs;
            ballV.Sync(dt);

            if (mode == Mode.Live && shot != null && !shot.decided && (Time.time - shot.start > 4f || bs.pos.y < Rim.y - 0.9f && Time.time - shot.start > 0.4f && bs.vel.y < 0f))
                Decide(false);

            // the rebounder's funnel catches anything that comes down near the hoop
            var fc = new Vector3(0, 0, 12.6f);
            if (mode == Mode.Live && bs.pos.y < 2.4f && bs.vel.y < 0f && Geo.Flat(bs.pos - fc).magnitude < 1.6f + Mathf.Max(0f, bs.pos.y - 0.9f) && (shot == null || shot.decided))
                Collect(0.55f);
            else if (mode == Mode.Live && modeT > 5f) Collect(0.4f);
            else if (mode == Mode.Pass) CatchCheck();
        }

        /// <summary>Measures the shot at the rim: depth, left-right and entry angle at the rim plane; detects makes.</summary>
        void Track(Vector3 prev)
        {
            var s = shot;
            var off = Geo.Flat(bs.pos - Rim);
            float d3 = (bs.pos - Rim).magnitude;
            if (d3 < s.closest) { s.closest = d3; s.closestOff = off; }
            if (!s.crossed && prev.y >= Rim.y && bs.pos.y < Rim.y)
            {
                float u = (prev.y - Rim.y) / Mathf.Max(1e-5f, prev.y - bs.pos.y);
                var p = Geo.Flat(Vector3.Lerp(prev, bs.pos, u) - Rim);
                s.crossed = true;
                s.depth = Vector3.Dot(p, s.fwd);
                s.lr = Vector3.Dot(p, s.rgt);
                s.entry = Mathf.Atan2(-bs.vel.y, Geo.Flat(bs.vel).magnitude) * Mathf.Rad2Deg;
            }
            float plane = Rim.y - 0.14f;
            if (prev.y >= plane && bs.pos.y < plane && off.magnitude < World.RimRadius - 0.01f) Decide(true);
        }

        void Decide(bool made)
        {
            var s = shot;
            s.decided = true;
            s.made = made;
            if (!s.crossed)
            {
                s.depth = Vector3.Dot(s.closestOff, s.fwd);
                s.lr = Vector3.Dot(s.closestOff, s.rgt);
            }
            if (Game.Auto) Debug.Log($"[Shot] {(made ? "MADE" : "miss")} crossed={s.crossed} depth={s.depth:F2} lr={s.lr:F2} entry={s.entry:F0} rimHits={s.rimHits} board={s.board} closest={s.closest:F2}");
            if (made)
            {
                netWobble = 1f;
                if (s.rimHits == 0 && !s.board) Sfx.Swish(Rim);
                else Sfx.Swish(Rim);
                Fx.Embers(Rim + Vector3.down * 0.2f, 10, new Color(1f, 0.7f, 0.3f), 0.15f, 0.6f);
            }
            Report(s);
            if (match) AdvanceMatch(s);
            else if (s.shooter == 0) PracticeProgress(s);
        }

        void Collect(float delay)
        {
            SetMode(Mode.Collected);
            modeT = -delay;
            owner = -1;
            ballV.Hold(rebounder.position, Quaternion.identity);
            if (!match) receiver = 0;
        }

        /// <summary>The rebounder passes to a player: a chest pass on a gentle arc, timed to arrive in about a second.</summary>
        void PassTo(int who)
        {
            receiver = who;
            Vector3 target;
            if (who == 0) target = player.HeadPos + Vector3.down * 0.45f + Geo.Flat(player.Head.forward).normalized * 0.35f;
            else
            {
                var av = net.peers[who].avatar;
                target = av != null ? av.headPos + Vector3.down * 0.5f + av.headRot * Vector3.forward * 0.35f : SpotPos(2, 0) + Vector3.up;
            }
            var from = rebounder.position;
            float dist = Geo.Flat(target - from).magnitude;
            float t = Mathf.Clamp(dist / 7f, 0.7f, 1.4f);
            var v = (target - from) / t - 0.5f * Physics.gravity * t;
            v.x *= 1.04f; v.z *= 1.04f; // a touch extra for drag
            bs = new BallState { pos = from, vel = v, spin = Vector3.Cross(v, Vector3.up).normalized * 6f };
            shot = null;
            SetMode(Mode.Pass);
            Sfx.Bounce(from, 3f);
        }

        void CatchCheck()
        {
            var c = bs.pos;
            if (receiver == 0)
            {
                bool caught;
                if (player.Vr)
                {
                    bool nearHand = (Palm(player.LeftHand, true) - c).magnitude < 0.3f || (Palm(player.RightHand, false) - c).magnitude < 0.3f;
                    bool trying = player.Hold(true) > 0.35f || player.Hold(false) > 0.35f;
                    // forgiving: a pass that reaches your chest is caught even if your hands were slow
                    caught = (nearHand && trying) || (c - (player.HeadPos + Vector3.down * 0.45f)).magnitude < 0.45f || (modeT > 2.5f);
                    if (caught && !trying) holdL = holdR = false;
                }
                else caught = (c - player.HeadPos).magnitude < 0.9f || modeT > 1.6f;
                if (caught)
                {
                    owner = 0;
                    SetMode(Mode.Held);
                    lastHeld = -9f;
                    if (player.Vr)
                    {
                        // put it in whichever hand is closer, so the next shot starts from a real grip
                        bool left = (Palm(player.LeftHand, true) - c).magnitude < (Palm(player.RightHand, false) - c).magnitude;
                        if (player.Hold(true) > 0.35f || player.Hold(false) > 0.35f) { holdL = left && player.Hold(true) > 0.35f; holdR = !holdL && player.Hold(false) > 0.35f; }
                        else ballV.Hold(Palm(player.Dominant, player.LeftHanded), player.Dominant.rotation);
                        Haptics.Pulse(left != player.LeftHanded ? false : true, 0.4f, 0.05f);
                    }
                    Sfx.Dribble(c);
                }
            }
            else
            {
                var av = net.peers[receiver].avatar;
                if (av == null || (c - (av.headPos + Vector3.down * 0.5f)).magnitude < 0.7f || modeT > 2f)
                {
                    owner = receiver;
                    SetMode(Mode.Held);
                    Sfx.Dribble(c);
                }
            }
        }

        // ---------------------------------------------------------------- coaching

        void Report(Shot s)
        {
            var who = net.peers[s.shooter];
            float depthIn = s.depth * MToIn, lrIn = s.lr * MToIn;
            string result = s.made ? (s.rimHits == 0 && !s.board ? "SWISH" : s.board && s.rimHits == 0 ? "Bank shot" : "Good") : (s.rimHits == 0 && !s.board ? "Airball" : "Miss");
            string depthS = Mathf.Abs(s.depth - IdealDepth) < 0.03f ? "perfect" : (s.depth < 0 ? $"{-depthIn:0} in short of center" : $"{depthIn:0} in past center");
            string lrS = Mathf.Abs(s.lr) < 0.025f ? "centered" : $"{Mathf.Abs(lrIn):0} in {(s.lr < 0 ? "left" : "right")}";
            var lines = new[]
            {
                $"Arc (entry)  {(s.crossed ? $"{s.entry:0} deg" : "-")}        ideal 45",
                $"Depth        {depthS}",
                $"Left/right   {lrS}",
                $"Release      {s.releaseAngle:0} deg at {s.releaseSpeed * 2.237f:0.0} mph, {Mathf.Abs(s.spinRps) * 60f:0} rpm {(s.spinRps >= 0 ? "backspin" : "topspin")}",
            };

            string tip;
            Color tc = new Color(1f, 0.85f, 0.4f);
            if (!s.made && s.rimHits == 0 && !s.board && !s.crossed) tip = s.depth < 0 ? "Airball, short. Use your legs: the power comes from the floor, not your arms." : "Airball, long. Ease off: a softer touch with the same arc.";
            else if (Mathf.Abs(s.lr) > 0.07f) tip = $"Missed {(s.lr < 0 ? "left" : "right")} by {Mathf.Abs(lrIn):0} in. Square up, elbow under the ball, follow through straight at the rim.";
            else if (s.crossed && s.entry < 38f) tip = $"Flat shot ({s.entry:0} deg in). Shoot it higher: at 45 deg the hoop is a much bigger target.";
            else if (s.crossed && s.entry > 55f) tip = $"Very high arc ({s.entry:0} deg). A bit flatter keeps your distance control easier.";
            else if (s.depth < IdealDepth - 0.07f) tip = $"Short by {(IdealDepth - s.depth) * MToIn:0} in. A little more legs. Aim for just past the middle of the rim.";
            else if (s.depth > IdealDepth + 0.09f) tip = $"Long by {(s.depth - IdealDepth) * MToIn:0} in. Same arc, a softer push.";
            else if (Mathf.Abs(s.spinRps) * 60f < 70f) tip = "Good line and depth. Add backspin: snap your wrist, fingers into the rim. Spin softens rim bounces.";
            else if (s.made && result == "SWISH") { tip = "Swish. Arc, depth and line all right. Do it again."; tc = new Color(0.5f, 1f, 0.55f); }
            else if (s.made) { tip = "In. A touch more depth and it's a swish."; tc = new Color(0.6f, 1f, 0.6f); }
            else tip = "Close. Same shot, trust it.";

            if (s.shooter == 0)
            {
                attempts++;
                if (s.made) { makes++; streak++; bestStreak = Mathf.Max(bestStreak, streak); if (result == "SWISH") swishes++; }
                else streak = 0;
                if (!match) { spotTries[Mathf.Clamp(s.spot, 0, 4)]++; if (s.made) spotMakes[Mathf.Clamp(s.spot, 0, 4)]++; }
                coach.Set("COACH  -  " + result + (s.assisted ? $"   (assist {assist * 100:0}%)" : ""));
                for (int i = 0; i < 4; i++) coach.Line(i, lines[i]);
                coach.Line(5, Wrap(tip, player.Vr ? 52 : 46, 0), tc);
                coach.Line(6, Wrap(tip, player.Vr ? 52 : 46, 1), tc);
                coach.Line(7, "");
                if (s.made && streak >= 3 && streak % 3 == 0) hud.Hint($"{streak} in a row!", 1.5f);
            }
            if (match) hud.Hint($"{who.name}: {result}" + (s.made ? "  -  moves on" : ""), 2.2f);
            if (s.made && s.shooter != 0) Sfx.Clap(Rim + Vector3.back * 4f);
            if (s.made) net.Broadcast(new ResultMsg { peer = s.shooter, points = 1, text = result, good = true });
        }

        static string Wrap(string s, int width, int part)
        {
            if (s.Length <= width) return part == 0 ? s : "";
            int cut = s.LastIndexOf(' ', width);
            if (cut < 0) cut = width;
            return part == 0 ? s.Substring(0, cut) : s.Substring(cut + 1);
        }

        void PracticeProgress(Shot s)
        {
            if (SpotCount <= 1) return;
            shotsAtSpot++;
            if (shotsAtSpot >= 3)
            {
                shotsAtSpot = 0;
                spot = (spot + 1) % SpotCount;
                game.Blink(() => PlaceLocalAt(spot));
            }
        }

        void ShowCoachIdle()
        {
            coach.Set("COACH  -  " + LevelNames[level]);
            coach.Line(0, LevelWhat[level]);
            coach.Line(1, "");
            coach.Line(2, "Three keys, measured at the rim on every shot:");
            coach.Line(3, "ARC 45 deg in.  DEPTH 2 in past center.  CENTERED.");
            coach.Line(5, player.Vr ? "Hold with grip or trigger, release as your arm extends," : "Look above the rim for arc. Hold click for power,", new Color(1f, 0.85f, 0.4f));
            coach.Line(6, player.Vr ? "and snap your wrist for backspin." : "release to shoot.", new Color(1f, 0.85f, 0.4f));
            coach.Line(7, "");
        }

        void UpdateBoard()
        {
            if (match)
            {
                var lines = new List<string>();
                foreach (var p in net.peers)
                {
                    int pr = progress[p.id];
                    string bar = new string('#', pr) + new string('.', 5 - Mathf.Min(5, pr));
                    lines.Add($"{p.name,-7} [{bar}]  {(pr >= 5 ? "DONE" : $"spot {pr + 1}")}" + (p.id == turn && !matchOver ? "   < shooting" : ""));
                    if (p.avatar != null) p.avatar.SetTag((p.id == turn ? "shooting   " : "") + net.Status(p), new Color(0.75f, 0.85f, 1f));
                }
                lines.Add("");
                lines.Add("Make it to move to the next spot. One shot a turn.");
                board.Set("AROUND THE WORLD", lines.ToArray());
                return;
            }
            float pct = attempts > 0 ? 100f * makes / attempts : 0f;
            var sp = new System.Text.StringBuilder();
            for (int i = 0; i < SpotCount; i++) sp.Append($"{i + 1}: {spotMakes[i]}/{spotTries[i]}   ");
            board.Set(LevelNames[level].ToUpperInvariant(),
                $"Makes  {makes}/{attempts}   ({pct:0}%)",
                $"Swishes  {swishes}     Streak  {streak}   best {bestStreak}",
                SpotCount > 1 ? sp.ToString() : "",
                "",
                "Press M (or X in VR) for Around the World vs the session.");
        }

        // ---------------------------------------------------------------- match (host)

        void StartMatch()
        {
            match = true;
            matchOver = false;
            System.Array.Clear(progress, 0, 4);
            BuildSpots(2);
            Sfx.Horn();
            Sfx.SetMusic(Sfx.Music.Match);
            hud.Big("AROUND THE WORLD", "Make it, move on. First around all five spots wins.", 3.5f, new Color(1f, 0.7f, 0.3f));
            turn = -1;
            if (mode == Mode.Held && owner == 0) owner = -1;
            Collect(1.5f);
            NextTurn();
        }

        void StopMatch(string why)
        {
            match = false;
            turn = -1;
            Sfx.SetMusic(Sfx.Music.None);
            hud.Hint(why, 2f);
            net.Broadcast(new TurnMsg { peer = -1, match = false });
            SetLevel(level, false);
            ShowCoachIdle();
            Collect(1f);
            receiver = 0;
        }

        void NextTurn()
        {
            for (int k = 0; k < 4; k++)
            {
                turn = (turn + 1) % 4;
                if (progress[turn] < 5) break;
            }
            int sp = Mathf.Min(progress[turn], 4);
            net.Broadcast(new TurnMsg { peer = turn, seq = sp, match = true });
            Highlight(sp);
            if (turn == 0)
            {
                game.Blink(() => PlaceLocalAt(sp));
                hud.Hint($"Your shot: spot {sp + 1}", 2f);
            }
            else if (player.MoveLocked || Geo.Flat(player.HeadPos - SidelineSpot(0)).magnitude > 1f)
            {
                game.Blink(() => { player.MoveLocked = false; player.FlatPose = null; player.Teleport(SidelineSpot(0) + Vector3.back * 1.5f, 0f, -10f); });
            }
            receiver = turn;
            // pass when they're on their spot (a remote player walks there first)
            if (mode == Mode.Collected) modeT = Mathf.Min(modeT, turn == 0 ? -0.9f : -2.4f);
            turnAt = Time.time;
        }

        void AdvanceMatch(Shot s)
        {
            if (s.shooter != turn) return;
            if (s.made) progress[turn]++;
            if (progress[turn] >= 5)
            {
                matchOver = true;
                matchEndAt = Time.time;
                var w = net.peers[turn];
                Sfx.Horn();
                Sfx.Cheer();
                hud.Big(w.local ? "YOU WIN" : w.name.ToUpperInvariant() + " WINS", "Around the world first.", 5f, new Color(1f, 0.8f, 0.35f));
                net.Broadcast(new TurnMsg { peer = -1, match = false });
                return;
            }
            turnPending = true;
        }
        bool turnPending;

        void MatchFlow(float now)
        {
            if (matchOver) { if (now > matchEndAt + 6f) { matchOver = false; StopMatch("Match over. Back to practice."); } return; }
            if (turnPending && mode == Mode.Collected) { turnPending = false; NextTurn(); }
        }

        // ---------------------------------------------------------------- network

        protected override void OnHost(Msg m)
        {
            if (m is ShotMsg s && match && s.from == turn)
            {
                // the ball leaves their hands on our screen when their (delayed) avatar gets there
                pendingShot = s;
            }
        }
        ShotMsg pendingShot;

        /// <summary>Client-side state for a remote shooter.</summary>
        class BotShot { public bool mine; public int spot; public float readyAt, releaseAt; public bool sent; public BallState launch; }

        protected override void OnClient(Bot b, Msg m)
        {
            var st = b.state as BotShot;
            if (st == null) { st = new BotShot(); b.state = st; }
            if (m is TurnMsg t)
            {
                if (t.peer == b.peer.id && t.match)
                {
                    st.mine = true;
                    st.spot = t.seq;
                    st.sent = false;
                    var p = SpotPos(2, t.seq);
                    b.WalkTo(p, FaceHoop(p));
                    st.readyAt = Time.time + Mathf.Max(2.6f, (p - b.feet).magnitude / 1.5f + 1.6f);
                    st.releaseAt = st.readyAt + 0.75f;
                    b.Animate = BotShooter;
                }
                else if (st.mine || !t.match)
                {
                    st.mine = false;
                    b.Animate = null;
                    b.holding = false;
                    b.WalkTo(SidelineSpot(b.peer.id), SidelineYaw(b.peer.id));
                }
            }
        }

        /// <summary>Client side: dip, rise, release at the top, follow through. Sends the release to the host.</summary>
        void BotShooter(Bot b, float now)
        {
            var st = b.state as BotShot;
            if (st == null || !st.mine) return;
            var body = Quaternion.Euler(0, b.yaw, 0);
            var f = body * Vector3.forward;
            var chest = b.head + Vector3.down * 0.42f + f * 0.32f;
            var set = b.head + Vector3.up * 0.12f + f * 0.25f;
            Vector3 ball;
            if (now < st.readyAt) { ball = chest; b.holding = !b.walking && now > st.readyAt - 1.2f; }
            else if (now < st.releaseAt)
            {
                float u = (now - st.readyAt) / (st.releaseAt - st.readyAt);
                float dip = Mathf.Sin(Mathf.Clamp01(u * 2f) * Mathf.PI) * 0.12f;
                b.head += Vector3.down * dip;
                ball = Vector3.Lerp(chest, set, Geo.Smooth(Mathf.Clamp01((u - 0.35f) / 0.65f)));
                b.holding = true;
            }
            else
            {
                if (!st.sent)
                {
                    st.sent = true;
                    b.holding = false;
                    // aim with this player's consistency
                    var fwd = Geo.Flat(Rim - set).normalized;
                    float elev = (51f + b.Noise() * (1f + (1f - b.skill) * 4f)) * Mathf.Deg2Rad;
                    float yawErr = b.Noise() * (0.6f + (1f - b.skill) * 2.5f);
                    var dir = (Quaternion.Euler(0, yawErr, 0) * fwd) * Mathf.Cos(elev) + Vector3.up * Mathf.Sin(elev);
                    var spin = Vector3.Cross(dir, Vector3.up).normalized * (14f + b.Noise() * 3f);
                    float speed = IdealSpeed(set, dir, spin) + b.Noise() * (0.05f + (1f - b.skill) * 0.18f);
                    st.launch = new BallState { pos = set, vel = dir * speed, spin = spin, t = now };
                    b.session.SendUp(b.peer, new ShotMsg { seq = st.spot, spot = st.spot, launch = st.launch });
                }
                float k = Mathf.Clamp01((now - st.releaseAt) / 0.25f);
                ball = set + f * 0.3f * k;
                if (now > st.releaseAt + 1.4f) { b.Animate = null; }
            }
            // hands on the ball (shooting hand behind, guide hand on the side); after release, the follow-through
            var right = body * Vector3.right;
            if (!st.sent || now < st.releaseAt)
            {
                b.handR = ball - f * 0.12f - Vector3.up * 0.05f;
                b.handL = ball - right * 0.12f;
            }
            else
            {
                b.handR = set + f * 0.38f + Vector3.up * 0.05f;
                b.handL = set - right * 0.15f - Vector3.up * 0.1f;
            }
            b.handRRot = body * Quaternion.Euler(-50, 0, 0);
            b.handLRot = body * Quaternion.Euler(0, 90, 0);
            b.headRot = Quaternion.LookRotation(Rim - b.head);
        }

        public override void DevDemo(int step)
        {
            if (step == 1 && !match) StartMatch();
        }
    }
}
