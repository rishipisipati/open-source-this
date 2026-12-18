using System.Collections.Generic;
using UnityEngine;

namespace Fieldhouse
{
    /// <summary>
    /// Batting practice on a lit diamond. The skill: a swing that meets the ball on the barrel, on time, on plane.
    ///
    /// Every pitch is real physics (drag, Magnus) thrown by an arm machine you can time like a pitcher. Contact uses the
    /// bat-ball collision model in Bat.cs, so exit velocity, launch angle and distance come out of how and where you hit
    /// it. After every pitch the coach card explains the one thing to fix: timing in milliseconds, how far over or under
    /// the ball you were, where on the bat you hit it, the bat's path, bat speed, and whether you should have swung at all.
    ///
    /// Match mode is a Home Run Derby with the other players in the session. A remote player's at-bat is replayed on the
    /// host from their inputs (the pitch is shared, their swing arrives as a message) a fraction of a second behind,
    /// which is exactly how you'd keep a networked swing and a host-owned ball in sync.
    /// </summary>
    public class Batting : Venue
    {
        const float MsToMph = 2.237f, MToFt = 3.281f;
        const int PitchesPerTurn = 5, Rounds = 2;

        int level = 2;
        readonly System.Random rng = new System.Random(4242);
        Transform arm, lamp, zoneFrame, zoneDot;
        Material lampMat, dotMat;
        Bat bat;
        Panel board, coach;
        GameObject tee;
        Vector3 flatAim = new Vector3(0f, 0.8f, 0f);
        int seq;
        float nextPitchAt;
        int localSide;

        // match
        int turnIdx, round, pitchesLeft, batter;
        float turnEndAt = -1f;
        bool matchOver;

        /// <summary>One pitch, from the windup to the moment it's hit, caught or ends on the tee.</summary>
        class AtBat
        {
            public int seq, batter, side;
            public Pitch pitch;
            public float releaseAt, delay;
            public BallState ball;
            public BallView view;
            public bool released, hit, passed, done, hasSweep;
            public Sweep sweep;
            public BatHit hitInfo;
            public Outcome outcome;
            public float doneAt = -1f, zoneLo, zoneHi;
            public readonly List<(float t, BatPose p)> track = new List<(float, BatPose)>();
        }
        AtBat ab;

        /// <summary>The projected result of a batted ball (computed at contact, like a stadium tracking system).</summary>
        struct Outcome
        {
            public float ev, la, dist, bearing, hang, apex;
            public bool homeRun, wall, foul, back;
            public string kind;
            public int points;
        }

        /// <summary>A batted ball still in the air or rolling, after the next pitch has started.</summary>
        class Flight
        {
            public BallView view;
            public BallState s;
            public float born;
            public bool landed, overFence, announced;
            public Outcome o;
            public int batter;
        }
        readonly List<Flight> flights = new List<Flight>();
        readonly List<Contact> contacts = new List<Contact>();

        // session stats for the local player
        int swings, barrels, hrs, takesGood, chases;
        float bestEv, bestDist, sumEv;
        int evCount;

        // ---------------------------------------------------------------- setup

        public override void Begin(Game g, Area a)
        {
            base.Begin(g, a);
            var machine = a.anchors["machine"];
            arm = machine.Find("ArmHub/Arm");
            lamp = machine.Find("Lamp");
            lampMat = lamp.GetComponent<Renderer>().sharedMaterial;
            bat = Bat.Create(a.dyn, new Color(0.8f, 0.62f, 0.4f), new Color(0.08f, 0.08f, 0.1f));
            tee = BuildTee(a.dyn);
            tee.SetActive(false);

            // the video board in right-centre, facing home plate
            var boardAt = a.anchors["board"];
            board = new Panel(a.root, boardAt.TransformPoint(new Vector3(0, 4.8f, -0.1f)), boardAt.eulerAngles, 26f, 8, 1.05f, new Color(0.01f, 0.015f, 0.03f, 1f), new Color(1f, 0.8f, 0.25f));
            BuildZone(a.dyn);

            if (player.Vr)
                coach = new Panel(a.root, Vector3.zero, Vector3.zero, 1.25f, 8, 0.055f, new Color(0.02f, 0.03f, 0.06f, 0.85f), new Color(1f, 0.8f, 0.3f));
            else coach = hud.card;

            net.SpawnAvatars(a.dyn, Avatar.Kit.Baseball, id => (SpectatorSpot(id), SpectatorYaw(id)));
            localSide = Side(0);
            PlaceLocalBatter();
            level = PlayerPrefs.GetInt("fieldhouse.batLevel", 2);
            SetLevel(level, false);
            nextPitchAt = Time.time + 2.5f;
            Sfx.SetMusic(Sfx.Music.None);
            hud.Big("BATTING PRACTICE", Pitching.LevelNames[level] + "  -  " + Pitching.LevelWhat[level], 4f, new Color(0.6f, 1f, 0.7f));
            hud.Hint(player.Vr
                ? "The bat is in your " + (player.BatsLeft ? "left" : "right") + " hand. A: level   X: Derby   Menu button: bat left/right"
                : "Mouse: aim the swing at where the ball will cross   Click: swing   1-4: level   M: Derby   Esc: menu (bat left/right)", 7f);
            ShowCoachIdle();
        }

        public override void End()
        {
            base.End();
            foreach (var f in flights) if (f.view != null) Object.Destroy(f.view.gameObject);
            flights.Clear();
        }

        GameObject BuildTee(Transform parent)
        {
            var t = Build.Empty("Tee", parent, new Vector3(Pitching.TeeSpot.x, 0, Pitching.TeeSpot.z));
            var rubber = Mat.Lit(new Color(0.08f, 0.08f, 0.08f), 0.3f);
            Build.Mesh(Meshes.RoundedBox(new Vector3(0.35f, 0.04f, 0.35f), 0.015f), t, new Vector3(0, 0.02f, 0), rubber, default, null, true);
            Build.Prim(PrimitiveType.Cylinder, t, new Vector3(0, 0.38f, 0), new Vector3(0.025f, 0.36f, 0.025f), rubber);
            return t.gameObject;
        }

        void BuildZone(Transform parent)
        {
            // a broadcast-style strike-zone frame at the front of the plate, and a dot where each pitch crossed
            zoneFrame = Build.Empty("Zone", parent, Vector3.zero);
            var m = Mat.Additive(new Color(0.7f, 0.85f, 1f, 1f), Tex.Streak);
            m.mainTexture = Texture2D.whiteTexture;
            m.SetColor("_TintColor", new Color(0.35f, 0.45f, 0.6f, 0.25f));
            for (int i = 0; i < 4; i++)
                Build.Prim(PrimitiveType.Quad, zoneFrame, Vector3.zero, Vector3.one, m, default, false).name = "Edge" + i;
            dotMat = Mat.Additive(Color.white, Tex.SoftDot);
            zoneDot = Build.Prim(PrimitiveType.Quad, parent, Vector3.zero, Vector3.one * 0.09f, dotMat, new Vector3(0, 180, 0), false).transform;
            zoneDot.gameObject.SetActive(false);
        }

        void LayoutZone(float lo, float hi)
        {
            float w = World.PlateHalf + BallSpec.Baseball.radius, t = 0.008f, z = 0.0f;
            var e = zoneFrame;
            e.GetChild(0).localPosition = new Vector3(0, lo, z); e.GetChild(0).localScale = new Vector3(w * 2, t, 1);
            e.GetChild(1).localPosition = new Vector3(0, hi, z); e.GetChild(1).localScale = new Vector3(w * 2, t, 1);
            e.GetChild(2).localPosition = new Vector3(-w, (lo + hi) / 2, z); e.GetChild(2).localScale = new Vector3(t, hi - lo, 1);
            e.GetChild(3).localPosition = new Vector3(w, (lo + hi) / 2, z); e.GetChild(3).localScale = new Vector3(t, hi - lo, 1);
            for (int i = 0; i < 4; i++) e.GetChild(i).localRotation = Quaternion.Euler(0, 180, 0);
        }

        // ---------------------------------------------------------------- who stands where

        /// <summary>+1 bats right (stands on the third-base side of the plate), -1 bats left. Jalen bats left.</summary>
        int Side(int peer) => peer == 0 ? (player.BatsLeft ? -1 : 1) : peer == 2 ? -1 : 1;
        static Vector3 BoxFeet(int side) => new Vector3(-0.97f * side, 0, -0.215f);
        static Vector3 SpectatorSpot(int id) => id == 0 ? new Vector3(-2.9f, 0, -3.9f) : new Vector3(-3.6f - id * 1.25f, 0, -2.6f + id * 0.7f);
        static float SpectatorYaw(int id) => id == 0 ? 25f : 60f;

        /// <summary>
        /// VR: where your head goes in the box (a stance just off the plate, facing it). Reach grows with height, so a taller
        /// batter stands a little farther off the plate (3 cm per 10 cm of height from 1.80 m, at most 6 cm either way).
        /// </summary>
        Vector3 StanceHead()
        {
            float reach = player.Vr ? Mathf.Clamp((player.BodyHeight - 1.80f) * 0.3f, -0.06f, 0.06f) : 0f;
            return BoxFeet(Side(0)) + new Vector3(-(0.1f + reach) * Side(0), 0, 0);
        }
        int placedEpoch = -1;

        void PlaceLocalBatter()
        {
            int side = Side(0);
            var feet = BoxFeet(side);
            player.MoveLocked = true;
            if (player.Vr)
            {
                placedEpoch = player.PlaceEpoch;
                player.Teleport(StanceHead(), 90f * side);
                // the coach's card hangs on the cage side, in view when you look out toward the machine
                // at your eye line (a touch above), whatever your height
                var at = new Vector3(-2.0f * side, Mathf.Clamp(player.StandingHeight + 0.1f, 1.4f, 2.0f), 1.7f);
                coach.root.position = at;
                coach.root.rotation = Quaternion.LookRotation(Geo.Flat(at - (feet + Vector3.up * 1.6f)));
            }
            else
            {
                var eye = feet + new Vector3(0.12f * side, 0, -0.05f);
                float yaw = Mathf.Atan2(-eye.x, World.MoundDist - eye.z) * Mathf.Rad2Deg;
                player.Teleport(eye, yaw, 6f);
                player.FlatCursorMode = true;
                player.FlatPose = FlatHands;
            }
        }

        /// <summary>
        /// VR, room for your arms but not your feet: you never have to walk to the plate. Once the headset tracks (or you
        /// recenter), you're put back in the box facing the plate; if you drift half a metre between pitches, you slide back.
        /// </summary>
        void KeepInBox()
        {
            bool pitchLive = ab != null && !ab.done;
            if (player.PlaceEpoch != placedEpoch)
            {
                if (pitchLive && ab.batter == 0) FinishAtBat(true);
                placedEpoch = player.PlaceEpoch;
                game.Blink(PlaceLocalBatter);
                nextPitchAt = Mathf.Max(nextPitchAt, Time.time + 1.5f);
            }
            else if (!pitchLive && !player.Calibrating && Geo.Flat(player.HeadPos - StanceHead()).magnitude > 0.5f)
            {
                var to = StanceHead();
                game.Blink(() => player.HoldOver(to));
                nextPitchAt = Mathf.Max(nextPitchAt, Time.time + 1.2f);
            }
        }

        void PlaceLocalSpectator()
        {
            player.MoveLocked = false;
            player.FlatCursorMode = false;
            player.FlatPose = null;
            player.Teleport(SpectatorSpot(0), SpectatorYaw(0));
        }

        // ---------------------------------------------------------------- tick

        public override void Tick(float dt)
        {
            float now = Time.time;
            HandleInput();

            if (Side(0) != localSide && LocalBatting)
            {
                // switched sides from the menu: step into the other box; a pitch already on its way is called off
                localSide = Side(0);
                if (ab != null && !ab.done && ab.batter == 0) FinishAtBat(true);
                game.Blink(PlaceLocalBatter);
            }
            else if (player.Vr && LocalBatting) KeepInBox();

            if (match) MatchFlow(now);
            if (player.MenuOpen && !match) nextPitchAt = Mathf.Max(nextPitchAt, now + 0.8f); // solo: the machine waits for you
            if ((ab == null || ab.done) && now >= nextPitchAt && !matchOver && (!match || pitchesLeft > 0) && turnEndAt < 0f)
                StartPitch(match ? batter : 0);

            UpdateBat(now); // first: the swept bat test needs this frame's bat pose
            if (ab != null && !ab.done) UpdateAtBat(now);
            UpdateFlights(dt);
            AnimateMachine(now);
            UpdateBoards();

            // spectators watch the ball when it's live, the batter otherwise
            Vector3 focus = BoxFeet(ab != null ? ab.side : 1) + Vector3.up * 1.2f;
            if (flights.Count > 0) focus = flights[flights.Count - 1].s.pos;
            else if (ab != null && ab.released && !ab.done) focus = ab.ball.pos;
            net.focus = focus;
        }

        bool LocalBatting => !match || batter == 0;

        void HandleInput()
        {
            if (!match)
            {
                int n = player.NumberPressed;
                if (n >= 0) SetLevel(n, true);
                if (player.LevelPressed) SetLevel((level + 1) % 4, true);
            }
            if (player.ModePressed)
            {
                if (match) StopMatch("Back to practice.");
                else StartMatch();
            }
            if (Game.Auto) AutoBat();

            // desktop: the mouse moves the contact point; a click swings
            if (!player.Vr && LocalBatting)
            {
                var d = player.MouseDelta;
                flatAim.x = Mathf.Clamp(flatAim.x + d.x * 0.0016f, -0.6f, 0.6f);
                flatAim.y = Mathf.Clamp(flatAim.y + d.y * 0.0016f, 0.2f, 1.55f);
                if (player.FirePressed && ab != null && !ab.done && !ab.hasSweep && ab.batter == 0) LocalFlatSwing(flatAim);
                var cross = new Vector3(flatAim.x, flatAim.y, 0f);
                float dist = Vector3.Distance(player.HeadPos, cross);
                hud.Reticle(true, cross, 0.14f / Mathf.Max(0.5f, dist) * 1.0f, ab != null && ab.hasSweep ? new Color(1f, 0.8f, 0.3f) : new Color(0.85f, 0.95f, 1f));
            }
            else hud.Reticle(false);
        }

        void LocalFlatSwing(Vector3 aim)
        {
            ab.sweep = new Sweep { start = Time.time, speed = 28f, aim = aim, side = ab.side, attack = 8f };
            ab.hasSweep = true;
            Sfx.Swing(player.HeadPos + Vector3.right * 0.5f, 28f);
        }

        /// <summary>Dev "-auto": the computer swings for you (used for unattended screenshots).</summary>
        float autoUnder;
        object autoFor;
        void AutoBat()
        {
            if (ab == null || ab.done || ab.hasSweep || ab.batter != 0 || !ab.released && ab.pitch.kind != PitchKind.Tee) return;
            if (autoFor != ab) { autoFor = ab; autoUnder = Random.Range(-0.01f, 0.035f); }
            if (ab.pitch.kind == PitchKind.Tee)
            {
                flatAim = new Vector3(ab.pitch.target.x, ab.pitch.target.y - autoUnder, 0f);
                if (!player.Vr) LocalFlatSwing(flatAim);
                return;
            }
            var plate = Pitching.CrossAt(ab.pitch.release, 0f, out _);
            var cross = Pitching.CrossAt(ab.pitch.release, Sweep.ContactPoint(plate, ab.side).z, out float tt);
            float swingAt = ab.releaseAt + tt;
            // a hair under the ball's center lifts it; the scatter makes the demo show a spread of outcomes
            var sw = new Sweep { speed = 28f, aim = new Vector3(cross.x, cross.y - autoUnder, 0), side = ab.side, attack = 8f };
            sw.start = swingAt - sw.Duration * 0.5f;
            if (Time.time >= sw.start && ab.pitch.strike)
            {
                flatAim = sw.aim;
                ab.sweep = sw;
                ab.hasSweep = true;
            }
        }

        void SetLevel(int l, bool announce)
        {
            level = Mathf.Clamp(l, 0, 3);
            PlayerPrefs.SetInt("fieldhouse.batLevel", level);
            tee.SetActive(level == 0 && LocalBatting);
            if (announce)
            {
                Sfx.Ding(1f + level * 0.08f);
                hud.Big(Pitching.LevelNames[level], Pitching.LevelWhat[level], 3.2f, new Color(0.6f, 1f, 0.7f));
                if (ab != null && !ab.released) { FinishAtBat(true); nextPitchAt = Time.time + 0.6f; }
            }
        }

        // ---------------------------------------------------------------- pitches

        void StartPitch(int who)
        {
            seq++;
            float lo, hi;
            if (who == 0) Pitching.Zone(player.Vr ? player.StandingHeight : 1.65f, out lo, out hi);
            else Pitching.Zone(1.68f, out lo, out hi);
            int lv = match ? 2 : level;
            var p = Pitching.Make(lv, rng, lo, hi);
            var peer = net.peers[who];
            ab = new AtBat
            {
                seq = seq, batter = who, side = Side(who), pitch = p, zoneLo = lo, zoneHi = hi,
                releaseAt = Time.time + (p.kind == PitchKind.Tee ? 0.2f : 1.7f),
                delay = who == 0 ? 0f : peer.InterpDelay + 0.03f,
            };
            ab.view = BallView.Baseball(area.dyn);
            ab.view.Hold(TeeOrCup(), Quaternion.identity);
            tee.SetActive(p.kind == PitchKind.Tee);
            LayoutZone(lo, hi);
            zoneFrame.gameObject.SetActive(p.kind != PitchKind.Tee);
            zoneDot.gameObject.SetActive(false);
            if (p.kind != PitchKind.Tee) { lampMat.SetColor("_EmissionColor", new Color(1f, 0.55f, 0.1f) * 3f); }
            net.Broadcast(new PitchMsg { seq = seq, batter = who, pitch = p, releaseAt = ab.releaseAt });
            if (who == 0 && p.kind != PitchKind.Tee) coach.Line(7, p.Describe(), new Color(0.7f, 0.8f, 0.9f));
        }

        Vector3 TeeOrCup() => ab.pitch.kind == PitchKind.Tee ? ab.pitch.target : arm.TransformPoint(new Vector3(0, 0.68f, 0));

        void UpdateAtBat(float now)
        {
            float sim = now - ab.delay;
            if (!ab.released)
            {
                ab.view.Hold(TeeOrCup(), Quaternion.identity);
                if (sim < ab.releaseAt) return;
                ab.released = true;
                ab.ball = ab.pitch.release;
                ab.ball.t = ab.releaseAt;
                if (ab.pitch.kind != PitchKind.Tee)
                {
                    Sfx.Machine(Pitching.Release);
                    lampMat.SetColor("_EmissionColor", new Color(0.2f, 1f, 0.3f) * 3f);
                    ab.view.SetTrail(true, new Color(1f, 1f, 1f, 0.25f));
                }
            }
            if (!ab.hit) Advance(sim);
            if (ab == null) return;
            if (ab.hit)
            {
                // the ball now belongs to a flight; just wait out the follow-through
                if (ab.doneAt > 0f && now >= ab.doneAt) FinishAtBat(false);
                return;
            }
            ab.view.state = ab.ball;
            ab.view.Sync(Time.deltaTime);

            if (ab.batter == 0 && player.Vr) RecordTrack(now);

            if (!ab.hit && !ab.passed && ab.pitch.kind != PitchKind.Tee && ab.ball.pos.z < -0.45f)
            {
                ab.passed = true;
                ab.doneAt = now + 0.5f;
                ShowPitchDot();
                AnalyzeNoContact();
            }
            if (ab.pitch.kind == PitchKind.Tee && !ab.hit && ab.hasSweep && sim > ab.sweep.start + ab.sweep.Duration + 0.2f && ab.batter == 0 && !player.Vr)
            {
                // a desktop miss off the tee: report, and let them go again
                AnalyzeNoContact();
                ab.hasSweep = false;
            }
            if (ab.pitch.kind == PitchKind.Tee && !ab.hit && player.Vr && ab.batter == 0) VrTeeMissCheck(now);
            if (ab.doneAt > 0f && now >= ab.doneAt) FinishAtBat(false);
        }

        float vrSwingPeak, vrSwingSeenAt;
        void VrTeeMissCheck(float now)
        {
            float sp = bat.SweetSpeed;
            if (sp > 12f) { vrSwingPeak = Mathf.Max(vrSwingPeak, sp); vrSwingSeenAt = now; }
            if (vrSwingPeak > 12f && sp < 5f && now - vrSwingSeenAt > 0.25f)
            {
                AnalyzeNoContact();
                vrSwingPeak = 0f;
                ab.track.Clear();
            }
        }

        /// <summary>Steps the pitch with a fixed timestep up to sim time, checking the bat on every substep.</summary>
        void Advance(float to)
        {
            var spec = BallSpec.Baseball;
            bool tee = ab.pitch.kind == PitchKind.Tee;
            int guard = 0;
            while (ab.ball.t + Pitching.Dt <= to && guard++ < 2000)
            {
                float t0 = ab.ball.t, t1 = t0 + Pitching.Dt;
                var from = ab.ball.pos;
                if (tee && !ab.hit) ab.ball.t = t1;
                else ab.ball.Step(spec, Pitching.Dt);
                if (!ab.hit && BatLive(t1) && Bat.Collide(ref ab.ball, from, spec, BatAt(t0), BatAt(t1), Pitching.Dt, out var h))
                {
                    ab.hit = true;
                    ab.hitInfo = h;
                    OnContact();
                    return;
                }
                if (!ab.hit)
                {
                    contacts.Clear();
                    Physics2.Resolve(ref ab.ball, spec, area.shapes, contacts);
                    if (contacts.Count > 0 && contacts[0].speed > 1f) Sfx.Bounce(ab.ball.pos, contacts[0].speed);
                    if (ab.ball.pos.z < -2.45f)
                    {
                        // into the back of the cage
                        Sfx.Mitt(ab.ball.pos);
                        ab.ball.vel = Vector3.zero;
                        ab.ball.pos.z = -2.45f;
                        if (!ab.passed) { ab.passed = true; ShowPitchDot(); AnalyzeNoContact(); }
                        ab.doneAt = Time.time + 0.3f;
                        return;
                    }
                }
            }
        }

        /// <summary>Re-run the pitch from its release: a remote swing arrived after the moment it would have mattered.</summary>
        void Rollback(float to)
        {
            ab.ball = ab.pitch.release;
            ab.ball.t = ab.releaseAt;
            ab.passed = false;
            Advance(to);
        }

        bool BatLive(float t)
        {
            if (ab.batter == 0 && player.Vr) return true;
            return ab.hasSweep && ab.sweep.Active(t);
        }

        // bat poses this frame and last (the swept test interpolates between them inside a frame)
        BatPose framePrev, frameCur;
        float framePrevT, frameCurT;

        BatPose BatAt(float t)
        {
            if (ab != null && ab.hasSweep && ab.sweep.Active(t)) return ab.sweep.At(t);
            float u = frameCurT > framePrevT ? Mathf.Clamp01((t - framePrevT) / (frameCurT - framePrevT)) : 1f;
            return BatPose.Lerp(framePrev, frameCur, u);
        }

        void UpdateBat(float now)
        {
            // where the batter's hands hold the bat right now (before any scripted sweep)
            BatPose pose;
            int who = ab != null ? ab.batter : (match ? batter : 0);
            float sim = now - (ab != null ? ab.delay : 0f);
            if (who == 0)
            {
                if (player.Vr) pose = Bat.FromHand(player.BatHand);
                else pose = FlatStance();
            }
            else
            {
                var p = net.peers[who];
                if (p.avatar == null) return;
                bool lefty = Side(who) < 0;
                var hp = lefty ? p.avatar.handLPos : p.avatar.handRPos;
                var hr = lefty ? p.avatar.handLRot : p.avatar.handRRot;
                pose = new BatPose { knob = hp - hr * Vector3.forward * 0.13f, rot = hr };
            }
            framePrev = frameCur;
            framePrevT = frameCurT;
            frameCur = pose;
            frameCurT = who == 0 ? now : sim;
            if (framePrevT <= 0f) { framePrev = frameCur; framePrevT = frameCurT - 0.01f; }

            var show = ab != null && ab.hasSweep && ab.sweep.Active(sim) ? ab.sweep.At(sim) : pose;
            bat.SetPose(show);
            bat.gameObject.SetActive(who != 0 || LocalBatting);

            // a remote batter's hands go where the authoritative bat is (their streamed hands lag it slightly)
            if (who != 0 && ab != null && ab.hasSweep && ab.sweep.Active(sim))
            {
                var av = net.peers[who].avatar;
                if (av != null)
                {
                    bool lefty = Side(who) < 0;
                    var top = show.Point(0.13f);
                    var bottom = show.Point(0.05f);
                    if (lefty) { av.handLPos = top; av.handRPos = bottom; } else { av.handRPos = top; av.handLPos = bottom; }
                    av.handLRot = av.handRRot = show.rot;
                }
            }
        }

        BatPose FlatStance()
        {
            var h = player.Head;
            var knob = h.TransformPoint(new Vector3(0.24f * localSide, -0.36f, 0.22f));
            var dir = h.TransformDirection(new Vector3(-0.12f * localSide, 0.85f, -0.5f)).normalized;
            // a small idle waggle, the way hitters keep the bat alive
            dir = Quaternion.AngleAxis(Mathf.Sin(Time.time * 2.1f) * 4f, h.right) * dir;
            return new BatPose { knob = knob, rot = Quaternion.LookRotation(dir, h.forward) };
        }

        void FlatHands()
        {
            if (!LocalBatting) return;
            var p = bat.pose;
            bool lefty = localSide < 0;
            var top = lefty ? player.LeftHand : player.RightHand;
            var bottom = lefty ? player.RightHand : player.LeftHand;
            top.SetPositionAndRotation(p.Point(0.14f), p.rot * Quaternion.Euler(0, 0, 90));
            bottom.SetPositionAndRotation(p.Point(0.05f), p.rot * Quaternion.Euler(0, 0, 90));
        }

        void RecordTrack(float now)
        {
            ab.track.Add((now, frameCur));
            if (ab.track.Count > 400) ab.track.RemoveAt(0);
        }

        // ---------------------------------------------------------------- contact and flight

        void OnContact()
        {
            var h = ab.hitInfo;
            var b = ab.ball;
            // bat speed in VR is your real speed; cap it at elite (~90 mph) so a flicked controller can't break physics
            if (h.batSpeed > 40f) { b.vel *= 40f / h.batSpeed; h.batSpeed = 40f; }
            ab.ball = b;
            var o = Project(b);
            ab.outcome = o;
            ab.doneAt = Time.time + 0.9f;

            float q = h.sweet;
            Sfx.Contact(h.point, q, Mathf.Clamp01(o.ev / 45f));
            Fx.Sparks(h.point, b.vel.normalized, new Color(1f, 0.95f, 0.8f), 0.25f + q * 0.4f);
            if (ab.batter == 0)
            {
                Haptics.Pulse(true, q > 0.6f ? 0.6f : 1f, q > 0.6f ? 0.05f : 0.25f);
                Haptics.Pulse(false, q > 0.6f ? 0.6f : 1f, q > 0.6f ? 0.05f : 0.25f);
                if (!player.Vr) Fx.Shake(0.12f + q * 0.1f);
            }

            var f = new Flight { view = ab.view, s = b, born = Time.time, o = o, batter = ab.batter };
            f.view.SetTrail(o.ev > 30f, new Color(1f, 0.95f, 0.8f, 0.35f));
            flights.Add(f);
            ab.view = null;
            Report(true);
        }

        /// <summary>Simulate the batted ball to its landing (ignoring the fence for distance, like a tracking system).</summary>
        static Outcome Project(BallState s)
        {
            var o = new Outcome();
            var v = s.vel;
            o.ev = v.magnitude;
            o.la = Mathf.Atan2(v.y, Geo.Flat(v).magnitude) * Mathf.Rad2Deg;
            float t0 = s.t;
            bool crossed = false;
            for (int i = 0; i < 240 * 14; i++)
            {
                s.Step(BallSpec.Baseball, Pitching.Dt);
                o.apex = Mathf.Max(o.apex, s.pos.y);
                var fl = Geo.Flat(s.pos);
                float bear = Mathf.Atan2(fl.x, fl.z) * Mathf.Rad2Deg;
                if (!crossed && Mathf.Abs(bear) <= 45f && fl.magnitude >= World.FenceAt(bear))
                {
                    crossed = true;
                    if (s.pos.y > World.FenceHeight + BallSpec.Baseball.radius) o.homeRun = true;
                    else { o.wall = true; o.dist = fl.magnitude; o.bearing = bear; o.hang = s.t - t0; break; }
                }
                if (s.pos.y <= BallSpec.Baseball.radius && s.vel.y < 0f)
                {
                    o.dist = fl.magnitude;
                    o.bearing = bear;
                    o.hang = s.t - t0;
                    break;
                }
            }
            o.back = v.z < 0f || Mathf.Abs(o.bearing) > 95f;
            o.foul = o.back || Mathf.Abs(o.bearing) > 45f;
            float mph = o.ev * MsToMph;
            if (o.back) o.kind = "Foul tip";
            else if (o.foul) o.kind = "Foul ball";
            else if (o.homeRun) o.kind = "HOME RUN";
            else if (o.wall) o.kind = "Off the wall";
            else if (o.la < 10f) o.kind = mph >= 85f ? "Hard ground ball" : "Ground ball";
            else if (o.la < 25f) o.kind = "Line drive";
            else if (o.la < 50f) o.kind = o.dist > 80f ? "Deep fly ball" : "Fly ball";
            else o.kind = "Pop up";
            o.points = o.foul ? 0 : o.homeRun ? 3 : (o.wall || (o.kind == "Line drive" && mph >= 65f) || o.kind == "Hard ground ball") ? 1 : 0;
            return o;
        }

        void UpdateFlights(float dt)
        {
            var spec = BallSpec.Baseball;
            for (int i = flights.Count - 1; i >= 0; i--)
            {
                var f = flights[i];
                int steps = Mathf.Clamp(Mathf.RoundToInt(dt / Pitching.Dt), 1, 30);
                float h = dt / steps;
                for (int k = 0; k < steps; k++)
                {
                    f.s.Step(spec, h);
                    var fl = Geo.Flat(f.s.pos);
                    float bear = Mathf.Atan2(fl.x, fl.z) * Mathf.Rad2Deg;
                    if (!f.overFence && Mathf.Abs(bear) <= 45f && fl.magnitude >= World.FenceAt(bear))
                    {
                        if (f.s.pos.y > World.FenceHeight + spec.radius) f.overFence = true;
                        else
                        {
                            // off the wall: the padding takes most of the pace off
                            var radial = fl.normalized;
                            float vr = Vector3.Dot(f.s.vel, radial);
                            if (vr > 0f) { f.s.vel -= radial * vr * 1.35f; f.s.pos -= radial * 0.1f; Sfx.Bounce(f.s.pos, 6f); }
                        }
                    }
                    if (!f.overFence)
                    {
                        contacts.Clear();
                        Physics2.Resolve(ref f.s, spec, area.shapes, contacts);
                        if (contacts.Count > 0 && !f.landed)
                        {
                            f.landed = true;
                            Fx.Dust(f.s.pos, 0.3f, new Color(0.45f, 0.4f, 0.32f, 0.35f));
                            if (!f.o.foul && f.batter == 0 && f.o.dist > 20f) LandingMarker(f.s.pos, f.o);
                        }
                    }
                    else if (f.s.pos.y < 0f) f.s.pos.y = 0f;
                    // foul tips and foul balls behind the plate die in the turtle's netting
                    if (f.s.pos.z < -2.4f && Mathf.Abs(f.s.pos.x) < 2f && f.s.pos.y < 3f) { f.s.vel *= 0.05f; }
                }
                if (f.overFence && !f.announced)
                {
                    f.announced = true;
                    Sfx.Cheer(f.batter == 0 ? 1f : 0.6f);
                    Fx.Flash(f.s.pos, new Color(1f, 0.9f, 0.5f), 3f, 20f, 0.4f);
                }
                f.view.state = f.s;
                f.view.Sync(dt);
                float age = Time.time - f.born;
                if (age > 7f || (f.landed && f.s.vel.magnitude < 0.6f && age > 2f) || (f.overFence && age > 5f))
                {
                    Object.Destroy(f.view.gameObject);
                    flights.RemoveAt(i);
                }
            }
        }

        void LandingMarker(Vector3 p, Outcome o)
        {
            var m = Build.Empty("Landing", area.dyn, Geo.Flat(p) + Vector3.up * 0.05f);
            var ring = Mat.Additive(o.points > 0 ? new Color(1f, 0.85f, 0.3f) : new Color(0.6f, 0.8f, 1f), Tex.Ring);
            Build.Prim(PrimitiveType.Quad, m, Vector3.zero, Vector3.one * 2.2f, ring, new Vector3(90, 0, 0), false);
            var t = Build.Text(m, $"{Mathf.RoundToInt(o.dist * MToFt)} ft", new Vector3(0, 1.8f, 0), 1.0f, new Color(1f, 0.95f, 0.8f), TextAnchor.MiddleCenter, true);
            t.transform.rotation = Quaternion.LookRotation(Geo.Flat(p).normalized);
            Object.Destroy(m.gameObject, 9f);
        }

        void ShowPitchDot()
        {
            if (ab.pitch.kind == PitchKind.Tee) return;
            var c = Pitching.CrossAt(ab.pitch.release, 0f, out _);
            zoneDot.position = new Vector3(c.x, c.y, -0.01f);
            zoneDot.gameObject.SetActive(true);
            dotMat.SetColor("_TintColor", (ab.pitch.strike ? new Color(0.3f, 1f, 0.4f) : new Color(1f, 0.35f, 0.3f)) * 0.5f);
        }

        void FinishAtBat(bool cancelled)
        {
            if (ab == null) return;
            if (ab.view != null) Object.Destroy(ab.view.gameObject);
            ab.view = null;
            ab.done = true;
            lampMat.SetColor("_EmissionColor", Color.black);
            nextPitchAt = Time.time + (ab.pitch.kind == PitchKind.Tee ? 0.8f : 1.6f);
            if (!cancelled && match) { pitchesLeft--; if (pitchesLeft <= 0) turnEndAt = Time.time + 2.2f; }
        }

        // ---------------------------------------------------------------- coaching

        /// <summary>After every pitch: the numbers, then the one thing to work on.</summary>
        void Report(bool contact)
        {
            var who = net.peers[ab.batter];
            string tip;
            Color tc = new Color(1f, 0.85f, 0.4f);
            var lines = new List<string>();
            int points = 0;
            string headline;

            if (contact)
            {
                var o = ab.outcome;
                var h = ab.hitInfo;
                float ev = o.ev * MsToMph, bs = h.batSpeed * MsToMph;
                points = o.points;
                headline = o.kind + (o.homeRun || o.wall || o.dist > 20f && !o.foul ? $"  {Mathf.RoundToInt(o.dist * MToFt)} ft" : "");
                float off = h.along - Bat.SweetSpot;
                float contactZ = h.point.z;
                lines.Add($"Exit velo   {ev:0} mph     Launch  {o.la:0} deg");
                lines.Add($"Bat speed   {bs:0} mph     Attack  {h.attackAngle:+0;-0} deg");
                lines.Add($"Barrel      {(Mathf.Abs(off) < 0.05f ? "sweet spot" : off > 0 ? $"{off * 100:0} cm toward the end" : $"{-off * 100:0} cm toward the hands")}");
                lines.Add($"Contact     {(contactZ >= 0 ? $"{contactZ * 100:0} cm out front" : $"{-contactZ * 100:0} cm deep")}");
                bool barrel = h.sweet > 0.55f && o.la >= 8f && o.la <= 32f && ev >= 70f && !o.foul;

                // the one thing to fix, most important first
                if (o.back) tip = "Fouled it straight back: you were right on its line, just a hair late. Same swing, a touch sooner.";
                else if (contactZ < -0.05f) tip = "Late: you met it behind the plate. Start the swing sooner, so you meet it out in front.";
                else if (contactZ > 0.75f) tip = "Way out front: you were early. Let the ball travel a little longer before you go.";
                else if (o.foul) tip = o.bearing * ab.side > 0 ? "Pulled it foul: you were early. Wait a beat longer." : "Sliced it foul: you were late. Get the barrel there sooner.";
                else if (h.sweet < 0.3f) tip = off > 0 ? "Off the end of the bat. Move a bit closer to the plate, or let it get deeper." : "Jammed, near the handle. Keep your hands inside the ball and start a bit sooner.";
                else if (o.la < 4f) tip = h.attackAngle < 0f ? "Topped it: your bat was chopping down. Swing slightly upward, on the pitch's plane (5-20 deg)." : "Topped it: you hit the top half. Track the ball lower and stay through it.";
                else if (o.la > 45f) tip = "Popped up: you got under it. Aim for the middle of the ball, and keep the swing flatter.";
                else if (h.attackAngle < -5f) tip = "Your bat path is downhill. Match the pitch's plane: a slight uppercut (5-20 deg).";
                else if (h.attackAngle > 28f) tip = "Big uppercut. Flatten the path a bit and you'll square up more pitches.";
                else if (bs < 45f) tip = "Good contact. Now add bat speed: drive with your hips and let the hands follow.";
                else if (barrel) { tip = "BARREL. That's the swing. Do it again."; tc = new Color(0.5f, 1f, 0.55f); }
                else tip = "Solid. Keep your head still and drive through the middle of the ball.";

                if (ab.batter == 0)
                {
                    swings++;
                    sumEv += ev; evCount++;
                    bestEv = Mathf.Max(bestEv, ev);
                    if (!o.foul) bestDist = Mathf.Max(bestDist, o.dist * MToFt);
                    if (barrel) barrels++;
                    if (o.homeRun) hrs++;
                }
            }
            else
            {
                Miss m = AnalyzeSwing();
                bool strike = ab.pitch.strike;
                if (!m.swung)
                {
                    headline = strike ? "Strike, looking" : "Ball, good take";
                    lines.Add(ab.pitch.Describe());
                    tip = strike ? "That one was in the zone. Be ready: decide early, and swing at strikes."
                                 : "Good eye. You laid off a pitch out of the zone.";
                    if (!strike) tc = new Color(0.5f, 1f, 0.55f);
                    if (ab.batter == 0 && !strike) takesGood++;
                }
                else
                {
                    headline = strike ? "Swing and a miss" : "Chased, swing and a miss";
                    float ms = m.timing * 1000f;
                    lines.Add($"Timing      {(Mathf.Abs(ms) < 15f ? "on time" : ms < 0 ? $"{-ms:0} ms early" : $"{ms:0} ms late")}");
                    lines.Add($"Height      {(Mathf.Abs(m.height) < 0.03f ? "on the ball" : m.height > 0 ? $"{m.height * 100:0} cm over it" : $"{-m.height * 100:0} cm under it")}");
                    lines.Add($"Bat speed   {m.speed * MsToMph:0} mph");
                    lines.Add(ab.pitch.Describe());
                    if (!strike) tip = "That pitch was out of the zone. The best hitters don't chase: let it go.";
                    else if (Mathf.Abs(ms) > 30f) tip = ms < 0 ? $"Early by {-ms:0} ms. Let the ball travel: start your swing a beat later." : $"Late by {ms:0} ms. Start sooner: begin your load as the arm comes forward.";
                    else if (Mathf.Abs(m.height) > 0.035f) tip = m.height > 0 ? "Timing was right, but you swung over it. Keep your eyes on the ball all the way in." : "Timing was right, but you swung under it. Stay on top: aim for the ball's middle.";
                    else if (Mathf.Abs(m.reach) > 0.25f) tip = "You didn't reach the ball. Line the barrel up with the plate, not your body.";
                    else tip = "Just missed. Same timing, eyes on the ball.";
                    if (ab.batter == 0) { swings++; if (!strike) chases++; }
                }
            }

            if (ab.batter == 0)
            {
                coach.Set("COACH  -  " + headline);
                for (int i = 0; i < lines.Count && i < 4; i++) coach.Line(i, lines[i]);
                coach.Line(5, Wrap(tip, player.Vr ? 52 : 46, 0), tc);
                coach.Line(6, Wrap(tip, player.Vr ? 52 : 46, 1), tc);
                if (!match) board.Set($"LAST SWING  -  {headline}", Pad(lines.ToArray(), 4, "", $"Session: {swings} swings   {barrels} barrels   {hrs} HR   best {bestEv:0} mph / {bestDist:0} ft",
                    $"Plate discipline: {takesGood} good takes, {chases} chases"));
            }
            if (match)
            {
                who.score += points;
                if (points > 0) net.Broadcast(new ResultMsg { peer = ab.batter, points = points, text = headline, good = true });
                hud.Hint($"{who.name}: {headline}" + (points > 0 ? $"  +{points}" : ""), 2.5f);
                if (ab.batter != 0 && points >= 3) Sfx.Clap(BoxFeet(ab.side));
            }
            else if (ab.batter == 0 && contact && ab.outcome.homeRun) hud.Big("HOME RUN", $"{Mathf.RoundToInt(ab.outcome.dist * MToFt)} ft   {ab.outcome.ev * MsToMph:0} mph off the bat", 2.5f, new Color(1f, 0.85f, 0.35f));
        }

        static string[] Pad(string[] lines, int n, params string[] tail)
        {
            var l = new List<string>(lines);
            while (l.Count < n) l.Add("");
            l.AddRange(tail);
            return l.ToArray();
        }

        /// <summary>Splits a tip over two lines at a word boundary.</summary>
        static string Wrap(string s, int width, int part)
        {
            if (s.Length <= width) return part == 0 ? s : "";
            int cut = s.LastIndexOf(' ', width);
            if (cut < 0) cut = width;
            return part == 0 ? s.Substring(0, cut) : s.Substring(cut + 1);
        }

        void AnalyzeNoContact()
        {
            if (ab.hit) return;
            Report(false);
        }

        struct Miss { public bool swung; public float timing, height, reach, speed; }

        /// <summary>
        /// Did they swing, and how did they miss? The bat track (tracked frames in VR, the scripted sweep otherwise) is
        /// searched for the moment the bat was square to the pitch while moving fast; timing is that moment minus when
        /// the ball reached the same depth, and height is the sweet spot's height minus the ball's there.
        /// </summary>
        Miss AnalyzeSwing()
        {
            var m = new Miss();
            var track = new List<(float t, BatPose p)>();
            if (ab.hasSweep)
            {
                float d = ab.sweep.Duration;
                for (float t = ab.sweep.start; t <= ab.sweep.start + d; t += 1f / 240f) track.Add((t, ab.sweep.At(t)));
            }
            else track.AddRange(ab.track);
            if (track.Count < 3) return m;

            float peak = 0f;
            var speeds = new float[track.Count];
            for (int i = 1; i < track.Count; i++)
            {
                float dt = Mathf.Max(1e-4f, track[i].t - track[i - 1].t);
                speeds[i] = (track[i].p.Point(Bat.SweetSpot) - track[i - 1].p.Point(Bat.SweetSpot)).magnitude / dt;
                peak = Mathf.Max(peak, speeds[i]);
            }
            m.speed = peak;
            m.swung = peak > 11f; // ~25 mph at the sweet spot: anything less is a check or a twitch
            if (!m.swung) return m;

            int best = -1;
            float bestSq = 9f;
            for (int i = 1; i < track.Count; i++)
            {
                if (speeds[i] < peak * 0.6f) continue;
                float sq = Mathf.Abs(track[i].p.Axis.z);
                var v = track[i].p.Point(Bat.SweetSpot) - track[i - 1].p.Point(Bat.SweetSpot);
                if (v.z <= 0f) continue;
                if (sq < bestSq) { bestSq = sq; best = i; }
            }
            if (best < 0) best = System.Array.IndexOf(speeds, peak);
            var sweet = track[best].p.Point(Bat.SweetSpot);
            float ts = track[best].t;
            if (ab.pitch.kind == PitchKind.Tee)
            {
                m.timing = 0f;
                m.height = sweet.y - ab.pitch.target.y;
                m.reach = sweet.x - ab.pitch.target.x;
                return m;
            }
            var at = Pitching.CrossAt(ab.pitch.release, Mathf.Max(-0.3f, sweet.z), out float tb);
            m.timing = ts - (ab.releaseAt + tb);
            m.height = sweet.y - at.y;
            m.reach = (sweet.x - at.x) * ab.side;
            return m;
        }

        void ShowCoachIdle()
        {
            coach.Set("COACH  -  " + Pitching.LevelNames[level]);
            coach.Line(0, Pitching.LevelWhat[level]);
            coach.Line(2, "Load as the machine's arm comes up. Stride as it");
            coach.Line(3, "comes forward. Swing when the ball is halfway home.");
            coach.Line(5, player.Vr ? "The gold ring on the bat is the sweet spot." : "Track the ball with the ring; click to swing.", new Color(1f, 0.85f, 0.4f));
            board.Set("BATTING PRACTICE", "Every swing measured: exit velocity, launch angle, distance,", "bat speed, attack angle, timing and where on the bat you hit it.",
                "", "Press M (or X in VR) for a Home Run Derby with the other players.");
        }

        // ---------------------------------------------------------------- the machine

        void AnimateMachine(float now)
        {
            float theta = 180f;
            if (ab != null && ab.pitch.kind != PitchKind.Tee)
            {
                float tau = (now - ab.delay) - (ab.releaseAt - 1.6f);
                if (tau < 0f) theta = 180f;
                else if (tau < 1.0f) theta = Mathf.Lerp(180f, 60f, Geo.Smooth(tau / 1.0f));          // slow lift: load now
                else if (tau < 1.6f) theta = Mathf.Lerp(60f, -20f, Geo.EaseIn((tau - 1.0f) / 0.6f)); // the whip: release at -20
                else if (tau < 2.0f) theta = Mathf.Lerp(-20f, -150f, Geo.EaseOut((tau - 1.6f) / 0.4f));
                else if (tau < 3.4f) theta = Mathf.Lerp(-150f, -180f, (tau - 2.0f) / 1.4f);
                else theta = 180f;
            }
            arm.localRotation = Quaternion.Euler(theta, 0, 0);
        }

        // ---------------------------------------------------------------- boards

        void UpdateBoards()
        {
            if (!match) return;
            var lines = new List<string>();
            var ranked = new List<Peer>(net.peers);
            ranked.Sort((a, b) => b.score.CompareTo(a.score));
            foreach (var p in ranked)
                lines.Add($"{p.name,-7} {p.score,3} pts" + (p.id == batter && !matchOver ? "    <  at bat" : ""));
            lines.Add("");
            lines.Add(matchOver ? "Final." : $"Round {round} of {Rounds}   -   {net.peers[batter].name}: {pitchesLeft} pitches left");
            lines.Add("HR 3 pts, line drive / wall ball 1 pt.  Remote swings replayed from their inputs.");
            board.Set("HOME RUN DERBY", lines.ToArray());
            foreach (var p in net.peers)
                if (p.avatar != null) p.avatar.SetTag((p.id == batter ? "at bat   " : "") + net.Status(p), new Color(0.75f, 0.85f, 1f));
        }

        // ---------------------------------------------------------------- match flow (host)

        void StartMatch()
        {
            match = true;
            matchOver = false;
            foreach (var p in net.peers) p.score = 0;
            round = 1;
            turnIdx = 0;
            tee.SetActive(false);
            Sfx.Horn();
            Sfx.SetMusic(Sfx.Music.Match);
            hud.Big("HOME RUN DERBY", $"{Rounds} rounds, {PitchesPerTurn} pitches a turn. Homers are 3, line drives 1.", 3.5f, new Color(1f, 0.8f, 0.3f));
            if (ab != null && !ab.done) FinishAtBat(true);
            BeginTurn();
        }

        void StopMatch(string why)
        {
            match = false;
            matchOver = false;
            Sfx.SetMusic(Sfx.Music.None);
            hud.Hint(why, 2f);
            if (ab != null && !ab.done) FinishAtBat(true);
            net.Broadcast(new TurnMsg { peer = -1, match = false });
            batter = 0;
            turnEndAt = -1f;
            game.Blink(PlaceLocalBatter);
            SetLevel(level, false);
            ShowCoachIdle();
            nextPitchAt = Time.time + 2f;
        }

        void BeginTurn()
        {
            batter = turnIdx;
            pitchesLeft = PitchesPerTurn;
            turnEndAt = -1f;
            net.Broadcast(new TurnMsg { peer = batter, seq = round * 10 + turnIdx, match = true });
            if (batter == 0)
            {
                game.Blink(PlaceLocalBatter);
                hud.Big("YOU'RE UP", $"Round {round}", 2f, new Color(0.6f, 0.85f, 1f));
                nextPitchAt = Time.time + 2.6f;
            }
            else
            {
                game.Blink(PlaceLocalSpectator);
                hud.Hint($"{net.peers[batter].name} is up. Watch their swing (replayed from the network).", 3f);
                nextPitchAt = Time.time + 4.2f; // they walk to the box
            }
        }

        void MatchFlow(float now)
        {
            if (matchOver)
            {
                if (now > turnEndAt + 6f) StopMatch("Derby over. Back to practice.");
                return;
            }
            if (turnEndAt > 0f && now >= turnEndAt && (ab == null || ab.done))
            {
                turnIdx++;
                if (turnIdx >= net.peers.Count) { turnIdx = 0; round++; }
                if (round > Rounds)
                {
                    matchOver = true;
                    turnEndAt = now;
                    Peer win = net.peers[0];
                    foreach (var p in net.peers) if (p.score > win.score) win = p;
                    Sfx.Horn();
                    Sfx.Cheer();
                    hud.Big(win.local ? "YOU WIN" : win.name.ToUpperInvariant() + " WINS", $"{win.score} points", 5f, new Color(1f, 0.85f, 0.35f));
                    net.Broadcast(new TurnMsg { peer = -1, match = false });
                    game.Blink(PlaceLocalBatter);
                    return;
                }
                BeginTurn();
            }
        }

        // ---------------------------------------------------------------- network

        protected override void OnHost(Msg m)
        {
            if (m is SwingMsg s && ab != null && s.seq == ab.seq && s.from == ab.batter && !s.take && !ab.hasSweep && !ab.done)
            {
                ab.sweep = new Sweep { start = s.start, speed = s.speed, aim = s.aim, side = ab.side, attack = s.attack };
                ab.hasSweep = true;
                float sim = Time.time - ab.delay;
                if (ab.released && !ab.hit && !ab.passed && sim > s.start - 0.02f) Rollback(sim);
            }
        }

        /// <summary>Client-side state for a remote batter: its planned swing for the current pitch.</summary>
        class BotBat { public bool batting; public int seq; public Sweep sweep; public bool plan, sent; public float side; }

        protected override void OnClient(Bot b, Msg m)
        {
            var st = b.state as BotBat;
            if (st == null) { st = new BotBat(); b.state = st; }
            int side = Side(b.peer.id);
            switch (m)
            {
                case TurnMsg t:
                    if (t.peer == b.peer.id && t.match)
                    {
                        st.batting = true;
                        st.plan = false;
                        b.WalkTo(BoxFeet(side), 90f * side);
                        b.holding = true;
                        b.Animate = BotBatter;
                    }
                    else if (st.batting || !t.match)
                    {
                        st.batting = false;
                        b.holding = false;
                        b.Animate = null;
                        b.WalkTo(SpectatorSpot(b.peer.id), SpectatorYaw(b.peer.id));
                    }
                    break;
                case PitchMsg p when p.batter == b.peer.id:
                {
                    // the bot "sees" the pitch: it predicts where and when it crosses, with human-sized errors
                    var plate = Pitching.CrossAt(p.pitch.release, 0f, out _);
                    var cross = Pitching.CrossAt(p.pitch.release, Sweep.ContactPoint(plate, side).z, out float tt);
                    bool swing = p.pitch.strike ? b.rng.NextDouble() < 0.92 : b.rng.NextDouble() < (1f - b.skill) * 0.7f;
                    st.seq = p.seq;
                    st.sent = false;
                    st.plan = swing;
                    if (!swing) break;
                    float timingErr = b.Noise() * (0.012f + (1f - b.skill) * 0.04f);
                    float heightErr = b.Noise() * (0.012f + (1f - b.skill) * 0.045f);
                    var sw = new Sweep
                    {
                        speed = 27f + b.skill * 6f + b.Noise() * 1.2f,
                        aim = new Vector3(cross.x, cross.y + 0.012f + heightErr, 0f),
                        side = side,
                        attack = 9f + b.Noise() * 4f,
                    };
                    sw.start = p.releaseAt + tt - sw.Duration * 0.5f + timingErr;
                    st.sweep = sw;
                    break;
                }
            }
        }

        /// <summary>Client side: the remote batter's hands. Stance, then its own planned sweep; tells the host when it swings.</summary>
        void BotBatter(Bot b, float now)
        {
            var st = b.state as BotBat;
            int side = Side(b.peer.id);
            BatPose pose = Sweep.Stance(b.feet, side);
            pose.rot = Quaternion.AngleAxis(Mathf.Sin(now * 2.3f + b.peer.id) * 5f, Vector3.right * side) * pose.rot;
            if (st != null && st.plan && now >= st.sweep.start - 0.02f)
            {
                if (!st.sent)
                {
                    st.sent = true;
                    b.session.SendUp(b.peer, new SwingMsg { seq = st.seq, start = st.sweep.start, speed = st.sweep.speed, aim = st.sweep.aim, attack = st.sweep.attack });
                }
                if (now <= st.sweep.start + st.sweep.Duration + 0.45f) pose = st.sweep.At(now);
                else st.plan = false;
            }
            bool lefty = side < 0;
            var top = pose.Point(0.13f);
            var bottom = pose.Point(0.05f);
            if (lefty) { b.handL = top; b.handR = bottom; } else { b.handR = top; b.handL = bottom; }
            b.handLRot = b.handRRot = pose.rot;
            // batters watch the machine
            var look = Pitching.Release - b.head;
            b.headRot = Quaternion.LookRotation(look);
        }

        public override void DevDemo(int step)
        {
            if (step == 0) { SetLevel(2, true); }
            if (step == 1) { if (!match) StartMatch(); }
        }
    }
}
