using System.Collections.Generic;
using UnityEngine;

namespace Breakpoint
{
    public enum AttackKind
    {
        Normal,         // block or deflect
        PerilousSweep,  // can't block: duck under it
        PerilousThrust  // can't block: step or dash out of its line
    }

    /// <summary>How the player's blade arrived. Cuts are the diagonal X strokes; stabs are thrusts with the tip; anything else glances.</summary>
    public enum StrikeKind { Cut, Stab, Glance }

    /// <summary>Something the player's sword can hit: a guardian, or the practice dummy in the hall.</summary>
    public interface ITarget
    {
        bool Hittable { get; }
        /// <summary>Posture broken: the next stab finishes it.</summary>
        bool Open { get; }
        Vector3 Root { get; }
        float Radius { get; }
        Vector3 Chest { get; }
        void HurtVolume(out Vector3 a, out Vector3 b, out float r);
        void ReceiveStrike(Player p, float power, Vector3 point, StrikeKind kind);
    }

    /// <summary>One boss attack: timing, damage, hit shape, and the three key poses that animate it.</summary>
    public class AttackDef
    {
        public string name;
        public AttackKind kind = AttackKind.Normal;
        public float windup = 0.8f, hold, active = 0.25f, recovery = 0.8f;
        public float damage = 15f, posture = 20f, deflectPosture = 15f;
        public float minRange, maxRange = 3.5f;   // when the AI may pick it
        public float reach = 3.5f, arc = 60f;     // what it hits
        public float lunge, hop, impactAt = 0.55f, weight = 1f;
        public bool phase2Only, heavy;
        public int sound;                          // 0 blade, 1 heavy, 2 spear
        public Pose anticip, contact, follow;
        public AttackDef next;
        public float nextChance;
    }

    /// <summary>
    /// Posture-duel boss. The state machine only chooses pose targets and timing;
    /// Body turns those into motion (springs, arcs, two-bone IK, footwork, secondary motion).
    /// </summary>
    public class Boss : MonoBehaviour, ITarget
    {
        /// <summary>Seconds a broken guardian stays down. Stab it in that time or it gets up with full health.</summary>
        public const float StaggerTime = 7f;
        /// <summary>A stab does this fraction of a cut's damage.</summary>
        public const float StabDamage = 0.4f;

        // tuning, set by Bosses.cs
        public string title, subtitle;
        public int lives = 1;
        public float maxHp = 100f, maxPosture = 100f, postureRegen = 10f;
        public float moveSpeed = 2f, runSpeed = 4f, turnSpeed = 200f, preferredRange = 3f, radius = 0.8f, height = 2.5f;
        public float blockPosture = 5f, hitDamage = 9f;
        public float voicePitch = 1f;
        public bool woodFloor;
        public readonly List<AttackDef> attacks = new List<AttackDef>();
        public AttackDef counter;
        public Pose ready, guard, kneel, challenge, rise;

        // rig, set by Bosses.cs
        public Body body;
        public Transform weaponTip, weaponBase;
        public Material weaponMat, eyeMat;
        public Color weaponIdle, eyeColor, eyeColorPhase2 = new Color(1f, 0.18f, 0.1f), trailColor = new Color(1f, 0.9f, 0.75f, 0.7f);
        public Trail trail;

        public System.Func<Vector3, Vector3> ClampArea = p => p;
        public System.Action OnDefeated, OnPhase2;

        public float Hp { get; private set; }
        public float Posture { get; private set; }
        public int LivesLeft { get; private set; }
        public bool Phase2 { get; private set; }
        public bool Alive => state != S.Dying && state != S.Dead;
        public bool IsStaggered => state == S.Staggered;
        public bool Engaged => state != S.Waiting && state != S.Rising;
        /// <summary>The attack currently being wound up or swung (null otherwise). The player reads it to pick a parry pose.</summary>
        public AttackDef Incoming => state == S.Windup || state == S.Hold || state == S.Active ? cur : null;
        public Vector3 Chest => body.chest.position;
        public bool Hittable => Alive;
        public bool Open => IsStaggered;
        public Vector3 Root => transform.position;
        public float Radius => radius;
        public float StaggerLeft => state == S.Staggered ? Mathf.Max(0f, StaggerTime - stateT) : 0f;

        enum S { Waiting, Rising, Idle, Reposition, Windup, Hold, Active, Recovery, Staggered, PhaseShift, Dying, Dead }

        S state = S.Waiting;
        float stateT, idleDur = 1f, strafeSign = 1f;
        AttackDef cur;
        bool impacted, glinted, roared;
        Vector3 lungeDir;
        float lastPostureGain = -9f, lastBlockedStrike = -9f;
        int blockedStrikes;
        Player player;
        Transform warnMarker, brokenMarker;
        TextMesh warnText, countdown;

        float Mul => Phase2 ? 1.2f : 1f;
        float Dist => Geo.Flat(player.HeadPos - transform.position).magnitude;

        // ---------------------------------------------------------------- lifecycle

        public void FinishRig()
        {
            Hp = maxHp;
            LivesLeft = lives;
            body.Snap(kneel);
            body.onStep = OnStep;

            warnMarker = Build.Empty("Warn", transform, new Vector3(0, height + 0.5f, 0));
            Build.Prim(PrimitiveType.Quad, warnMarker, Vector3.zero, Vector3.one * 0.9f, Mat.Additive(new Color(1f, 0.1f, 0.05f), Tex.Ring), default, false);
            Build.Prim(PrimitiveType.Quad, warnMarker, new Vector3(0, 0, 0.01f), Vector3.one * 0.6f, Mat.Additive(new Color(1f, 0.1f, 0.05f), Tex.SoftDot), default, false);
            warnText = Build.Text(warnMarker, "", new Vector3(0, -0.62f, 0), 0.16f, new Color(1f, 0.35f, 0.25f));
            warnMarker.gameObject.SetActive(false);

            brokenMarker = Build.Empty("Broken", transform, new Vector3(0, height * 0.62f, 0));
            Build.Prim(PrimitiveType.Quad, brokenMarker, Vector3.zero, Vector3.one * 0.5f, Mat.Additive(new Color(1f, 0.2f, 0.12f), Tex.SoftDot), default, false);
            Build.Prim(PrimitiveType.Quad, brokenMarker, Vector3.zero, Vector3.one * 0.8f, Mat.Additive(new Color(1f, 0.35f, 0.15f), Tex.Ring), default, false);
            countdown = Build.Text(brokenMarker, "", new Vector3(0, 0.62f, 0), 0.22f, new Color(1f, 0.45f, 0.3f));
            brokenMarker.gameObject.SetActive(false);

            trail = Trail.Create(body.weapon, weaponBase.localPosition, weaponTip.localPosition, trailColor);
            trail.transform.SetParent(transform.parent, false);
        }

        public void Bind(Player p)
        {
            player = p;
            body.lookAt = p.Head;
        }

        /// <summary>The boss rises from its kneel, roars, and the fight starts.</summary>
        public void Awaken()
        {
            if (state != S.Waiting) return;
            state = S.Rising;
            stateT = 0;
            roared = false;
        }

        void Update()
        {
            if (player == null || state == S.Dead) return;
            float dt = Time.deltaTime;
            stateT += dt;

            if (player.Dead && Engaged && Alive && state != S.Idle && state != S.Staggered) ToIdle(99f);

            switch (state)
            {
                case S.Waiting: body.target = kneel; body.omega = 4f; break;
                case S.Rising: TickRising(); break;
                case S.Idle: TickIdle(dt); break;
                case S.Reposition: TickReposition(dt); break;
                case S.Windup: TickWindup(); break;
                case S.Hold: TickHold(); break;
                case S.Active: TickActive(dt); break;
                case S.Recovery: TickRecovery(); break;
                case S.Staggered: TickStaggered(); break;
                case S.PhaseShift: TickPhaseShift(); break;
                case S.Dying: TickDying(); break;
            }

            RegenPosture(dt);
            Visuals();
        }

        // ---------------------------------------------------------------- states

        void TickRising()
        {
            if (stateT < 1.2f) { body.target = rise; body.omega = 3.2f; body.zeta = 0.9f; }
            else { body.target = challenge; body.omega = 7f; body.zeta = 0.6f; }
            if (!roared && stateT > 1.2f)
            {
                roared = true;
                Sfx.Roar(Chest, voicePitch);
                Fx.Dust(transform.position, 2.2f, new Color(0.5f, 0.45f, 0.4f, 0.5f));
                Fx.Shake(0.35f);
            }
            if (stateT > 2.9f) { body.zeta = 1f; ToIdle(0.4f); }
        }

        void ToIdle(float dur)
        {
            state = S.Idle;
            stateT = 0;
            idleDur = dur;
            strafeSign = Random.value < 0.5f ? -1f : 1f;
            warnMarker.gameObject.SetActive(false);
            trail.emitting = false;
            body.zeta = 1f;
            Ground();
        }

        void TickIdle(float dt)
        {
            if (player.Dead) { body.target = ready; body.omega = 4f; return; }
            Face(turnSpeed);
            float radial = Mathf.Clamp(Dist - preferredRange, -1f, 1f) * moveSpeed * 0.6f;
            var to = Geo.Flat(player.HeadPos - transform.position).normalized;
            Move((to * radial + transform.right * strafeSign * moveSpeed * 0.35f) * dt);
            // a living guard: the weapon breathes and shifts while it circles
            var p = Pose.Lerp(ready, guard, 0.5f + 0.5f * Mathf.Sin(Time.time * 0.9f));
            p.twist += strafeSign * 6f;
            p.side -= strafeSign * 3f;
            body.target = p;
            body.omega = 5f;

            if (stateT >= idleDur)
            {
                var a = Choose();
                if (a != null) StartAttack(a);
                else { state = S.Reposition; stateT = 0; }
            }
        }

        void TickReposition(float dt)
        {
            Face(turnSpeed);
            var to = Geo.Flat(player.HeadPos - transform.position).normalized;
            float d = Dist;
            bool run = d > preferredRange + 3f;
            float speed = run ? runSpeed : moveSpeed;
            float dir = d > preferredRange ? 1f : -0.7f;
            Move(to * dir * speed * dt);
            var p = ready;
            p.lean += run ? 14f : 4f;
            p.crouch += run ? 0.06f : 0f;
            body.target = p;
            body.omega = 5f;

            var a = Choose();
            if (a == null && stateT > 2.5f) a = Longest();
            if (a != null) StartAttack(a);
        }

        void StartAttack(AttackDef a)
        {
            cur = a;
            state = S.Windup;
            stateT = 0;
            impacted = false;
            glinted = false;
            trail.emitting = false;
            body.target = a.anticip;
            body.omega = 4.5f / Mathf.Max(0.15f, a.windup / Mul);
            body.zeta = 0.7f; // a little overshoot sells the coil
            if (a.kind != AttackKind.Normal)
            {
                warnText.text = a.kind == AttackKind.PerilousSweep ? "DUCK" : "SIDESTEP";
                warnMarker.gameObject.SetActive(true);
                Sfx.Warn(Chest);
                Fx.Flash(weaponTip.position, new Color(1f, 0.1f, 0.05f), 6f, 5f, 0.5f);
            }
        }

        void TickWindup()
        {
            float dur = cur.windup / Mul;
            Face(turnSpeed * (stateT / dur > 0.75f ? 0.3f : 1f));
            if (cur.hold <= 0f) CheckGlint(dur - stateT);
            if (stateT >= dur)
            {
                stateT = 0;
                if (cur.hold > 0f)
                {
                    state = S.Hold;
                    var coil = cur.anticip;
                    coil.pitch += 6f;
                    coil.twist *= 1.1f;
                    coil.crouch += 0.04f;
                    body.target = coil;
                    body.omega = 2f;
                    body.zeta = 1f;
                }
                else BeginActive();
            }
        }

        /// <summary>The delayed swing: the boss holds its coil, baiting an early parry.</summary>
        void TickHold()
        {
            float dur = cur.hold / Mul;
            Face(turnSpeed * 0.4f);
            CheckGlint(dur - stateT);
            if (stateT >= dur) { stateT = 0; BeginActive(); }
        }

        void CheckGlint(float untilActive)
        {
            float toImpact = untilActive + cur.active / Mul * cur.impactAt;
            if (!glinted && cur.kind == AttackKind.Normal && toImpact <= 0.34f)
            {
                glinted = true;
                Sfx.Glint(weaponTip.position);
                Fx.Emit(weaponTip.position, Vector3.up, new Fx.Burst { count = 1, life = 0.3f, size = 0.8f, color = new Color(1f, 0.95f, 0.8f), additive = true, texture = Tex.SoftDot });
            }
        }

        void BeginActive()
        {
            state = S.Active;
            lungeDir = transform.forward;
            trail.color = cur.kind != AttackKind.Normal ? new Color(1f, 0.15f, 0.08f, 0.9f) : trailColor;
            trail.emitting = true;
            body.zeta = 1f;
            Sfx.Swish(weaponTip.position, cur.sound);
        }

        void TickActive(float dt)
        {
            float dur = cur.active / Mul;
            float t = Mathf.Clamp01(stateT / dur);
            // drive the pose directly (no spring lag): accelerate into contact, decelerate through the follow-through
            Pose p = t < cur.impactAt
                ? Pose.Lerp(cur.anticip, cur.contact, Mathf.Lerp(t / cur.impactAt, Geo.EaseInCubic(t / cur.impactAt), 0.7f))
                : Pose.Lerp(cur.contact, cur.follow, Geo.EaseOutCubic((t - cur.impactAt) / (1f - cur.impactAt)));
            body.target = p;
            body.omega = 40f;
            Move(lungeDir * cur.lunge * dt / dur);
            if (cur.hop > 0f)
            {
                var pos = transform.position;
                pos.y = Mathf.Sin(Mathf.Min(1f, t / cur.impactAt) * Mathf.PI * 0.5f + (t > cur.impactAt ? Mathf.PI * 0.5f : 0f)) * cur.hop * (t < cur.impactAt ? 1f : 0f);
                transform.position = pos;
            }

            if (!impacted && t >= cur.impactAt)
            {
                Ground();
                Resolve();
                if (state != S.Active) return;
            }
            if (t > 0.8f) trail.emitting = false;

            if (t >= 1f)
            {
                Ground();
                warnMarker.gameObject.SetActive(false);
                float chance = cur.nextChance + (Phase2 ? 0.15f : 0f);
                if (cur.next != null && !player.Dead && Random.value < chance)
                {
                    StartAttack(cur.next);
                    return;
                }
                state = S.Recovery;
                stateT = 0;
                body.target = cur.follow;
                body.omega = 6f;
            }
        }

        void TickRecovery()
        {
            float dur = cur.recovery / Mul;
            // hang in the follow-through (the punish window), then settle back to guard
            if (stateT > dur * 0.45f) { body.target = ready; body.omega = 3.2f; }
            if (stateT >= dur) ToIdle(Random.Range(0.35f, 1.1f) / Mul);
        }

        void TickStaggered()
        {
            body.target = kneel;
            body.omega = 8f;
            body.zeta = 0.5f;
            if (stateT > StaggerTime)
            {
                // too slow: it gets back up with full health and an empty posture bar
                brokenMarker.gameObject.SetActive(false);
                Posture = 0f;
                Hp = maxHp;
                Sfx.Roar(Chest, voicePitch * 1.1f);
                Fx.Embers(Chest, 30, eyeColor, 0.8f, 1.5f);
                Game.I.Hud.Hint("Too slow. It's back up with full health.", 2.5f);
                ToIdle(0.3f);
            }
        }

        void TickPhaseShift()
        {
            body.zeta = 0.7f;
            if (stateT < 1.5f) { body.target = kneel; body.omega = 5f; }
            else { body.target = challenge; body.omega = 6f; }
            if (!roared && stateT > 1.5f)
            {
                roared = true;
                Sfx.Roar(Chest, 0.8f * voicePitch);
                Fx.Embers(Chest, 70, eyeColorPhase2, 1.2f, 2.5f);
                Fx.Shake(0.6f);
                Look.Shock(0.6f);
                Sfx.SetMusic(Sfx.Music.FightPhase2);
            }
            if (stateT > 3.3f) ToIdle(0.2f);
        }

        void TickDying()
        {
            if (stateT > 3.4f)
            {
                state = S.Dead;
                OnDefeated?.Invoke();
            }
        }

        // ---------------------------------------------------------------- combat

        AttackDef Choose()
        {
            float d = Dist, total = 0f;
            foreach (var a in attacks)
                if (Eligible(a, d)) total += a.weight;
            if (total <= 0f) return null;
            float r = Random.value * total;
            foreach (var a in attacks)
            {
                if (!Eligible(a, d)) continue;
                r -= a.weight;
                if (r <= 0f) return a;
            }
            return null;
        }

        bool Eligible(AttackDef a, float d) => a.weight > 0f && (!a.phase2Only || Phase2) && d >= a.minRange && d <= a.maxRange;

        AttackDef Longest()
        {
            AttackDef best = null;
            foreach (var a in attacks)
                if (a.weight > 0f && (!a.phase2Only || Phase2) && (best == null || a.maxRange > best.maxRange)) best = a;
            return best;
        }

        void Resolve()
        {
            impacted = true;
            if (cur.heavy)
            {
                var at = Geo.Flat(weaponTip.position);
                Sfx.Slam(at);
                Fx.Dust(at, 1.6f, new Color(0.55f, 0.5f, 0.45f, 0.55f));
                Fx.Shake(0.5f);
            }
            if (player.Dead) return;

            var to = Geo.Flat(player.HeadPos - transform.position);
            float dist = to.magnitude;
            float ang = Vector3.Angle(transform.forward, to);
            bool inReach;
            switch (cur.kind)
            {
                case AttackKind.PerilousThrust:
                    float fwd = Vector3.Dot(to, transform.forward);
                    float lat = Mathf.Abs(Vector3.Dot(to, transform.right));
                    inReach = fwd > 0f && fwd <= cur.reach && lat < 0.6f;
                    if (!inReach && fwd > 0f && fwd <= cur.reach + 1f) Game.I.Hud.Hint("Sidestepped", 0.8f);
                    break;
                case AttackKind.PerilousSweep:
                    inReach = dist <= cur.reach && ang <= cur.arc;
                    if (inReach && player.IsDucking)
                    {
                        inReach = false;
                        Game.I.Hud.Hint("Ducked under it", 0.8f);
                    }
                    break;
                default:
                    inReach = dist <= cur.reach + 0.2f && ang <= cur.arc;
                    break;
            }
            if (!inReach) return;

            var outcome = player.ReceiveAttack(cur, weaponTip.position);
            if (outcome == HitOutcome.Deflected)
            {
                body.Recoil(30f);
                body.Flinch(-7f, Random.Range(-6f, 6f));
                AddPosture(cur.deflectPosture);
            }
            else if (outcome == HitOutcome.Blocked)
            {
                body.Recoil(10f);
            }
        }

        /// <summary>
        /// A player's blade reached the guardian. Diagonal cuts from above (see Player) do full damage, stabs do a little,
        /// anything else glances off the armor: no damage, no posture, a dull knock. Glances still count toward the
        /// anti-mashing counter. Once its posture breaks, only a stab finishes it.
        /// </summary>
        public void ReceiveStrike(Player p, float power, Vector3 point, StrikeKind kind)
        {
            if (!Alive || !Engaged || state == S.PhaseShift) return;
            var dir = (point - Chest).normalized;
            if (state == S.Staggered)
            {
                if (kind == StrikeKind.Stab) { Deathblow(point); return; }
                Sfx.Glance(point);
                Fx.Sparks(point, dir, new Color(0.6f, 0.62f, 0.66f), 0.35f);
                Game.I.Hud.NeedStab();
                return;
            }
            if (kind == StrikeKind.Glance)
            {
                Sfx.Glance(point);
                Fx.Sparks(point, dir, new Color(0.6f, 0.62f, 0.66f), 0.35f);
                body.Recoil(-4f);
                Game.I.Hud.Glance();
                if (state == S.Idle || state == S.Reposition)
                {
                    if (Time.time - lastBlockedStrike > 2f) blockedStrikes = 0;
                    lastBlockedStrike = Time.time;
                    if (++blockedStrikes >= 3 && counter != null && !player.Dead)
                    {
                        blockedStrikes = 0;
                        StartAttack(counter);
                    }
                }
                return;
            }
            float mul = kind == StrikeKind.Stab ? StabDamage : 1f;
            power *= mul;

            if (state == S.Idle || state == S.Reposition)
            {
                // Guarding: the hit is blocked but still wears down posture.
                Sfx.Block(point);
                Fx.Sparks(point, dir, new Color(1f, 0.65f, 0.3f), 0.6f);
                body.Recoil(-12f);
                body.Flinch(-3f, Random.Range(-4f, 4f));
                body.target = guard;
                AddPosture(blockPosture * power);
                if (state == S.Staggered) return;
                if (Time.time - lastBlockedStrike > 2f) blockedStrikes = 0;
                lastBlockedStrike = Time.time;
                if (++blockedStrikes >= 3 && counter != null && !player.Dead)
                {
                    blockedStrikes = 0;
                    StartAttack(counter); // punish mindless mashing
                }
                return;
            }

            Hp -= hitDamage * power;
            Sfx.Hit(point);
            Fx.Hit(point, dir, eyeColor);
            body.Flinch(-10f * power, Random.Range(-12f, 12f));
            if (Hp <= 0f)
            {
                Hp = 0f;
                Break();
                return;
            }
            AddPosture(blockPosture * 0.6f * power);
        }

        void AddPosture(float amount)
        {
            Posture = Mathf.Min(maxPosture, Posture + amount);
            lastPostureGain = Time.time;
            if (Posture >= maxPosture) Break();
        }

        void Break()
        {
            if (state == S.Staggered || !Alive) return;
            state = S.Staggered;
            stateT = 0;
            Posture = maxPosture;
            Ground();
            trail.emitting = false;
            warnMarker.gameObject.SetActive(false);
            brokenMarker.gameObject.SetActive(true);
            Sfx.Crash(Chest);
            Fx.Sparks(Chest, transform.forward, new Color(1f, 0.4f, 0.2f), 1.5f);
            Fx.Shake(0.4f);
            Look.Shock(0.5f);
            Game.Hitstop(0.14f);
            Game.I.Hud.Broken();
        }

        void Deathblow(Vector3 point)
        {
            brokenMarker.gameObject.SetActive(false);
            LivesLeft--;
            var dir = (point - Chest).normalized;
            Sfx.Gong();
            Sfx.Hit(point);
            Fx.Sparks(point, dir, new Color(1f, 0.8f, 0.4f), 2.5f);
            Fx.Hit(point, dir, eyeColor);
            Fx.Embers(Chest, 50, new Color(1f, 0.5f, 0.2f), 0.6f, 2f);
            Haptics.Pulse(true, 1f, 0.4f);
            Haptics.Pulse(false, 1f, 0.4f);
            Fx.Shake(0.8f);
            Look.Shock(1f);
            Game.Hitstop(0.35f);
            Game.I.Hud.Deathblow();
            stateT = 0;
            roared = false;

            if (LivesLeft <= 0)
            {
                state = S.Dying;
                trail.emitting = false;
                Sfx.DeathRumble(Chest);
                var pieces = body.Collapse(transform.parent);
                Game.I.Dissolve(pieces, eyeColor);
                return;
            }
            state = S.PhaseShift;
            Phase2 = true;
            Hp = maxHp;
            Posture = 0;
            if (eyeMat != null) Mat.SetGlow(eyeMat, eyeColorPhase2 * 6f);
            OnPhase2?.Invoke();
            Game.I.Hud.Big(title, "It's getting back up.", 2.6f, new Color(1f, 0.4f, 0.3f));
        }

        void RegenPosture(float dt)
        {
            if (state == S.Staggered || state == S.PhaseShift || !Alive || !Engaged) return;
            if (Time.time - lastPostureGain < 1.2f) return;
            // The core lesson of the posture system: damaging health makes posture damage stick.
            float rate = postureRegen * (0.25f + 0.75f * Hp / maxHp);
            Posture = Mathf.Max(0f, Posture - rate * dt);
        }

        // ---------------------------------------------------------------- motion helpers

        void Ground() => transform.position = Geo.Flat(transform.position);

        void OnStep(Vector3 at)
        {
            if (player == null) return;
            if (body.heavyFeet)
            {
                Sfx.HeavyStep(at);
                if (Engaged) Fx.Dust(at, 0.45f, new Color(0.5f, 0.45f, 0.4f, 0.3f));
            }
            else Sfx.Step(at, woodFloor, 0.6f);
        }

        void Face(float degPerSec)
        {
            var d = Geo.Flat(player.HeadPos - transform.position);
            if (d.sqrMagnitude < 0.01f) return;
            transform.rotation = Quaternion.RotateTowards(transform.rotation, Quaternion.LookRotation(d), degPerSec * Mul * Time.deltaTime);
        }

        void Move(Vector3 delta)
        {
            var p = transform.position + delta;
            var toBoss = Geo.Flat(p - player.HeadPos);
            float min = radius + 0.45f;
            if (toBoss.magnitude < min) p = Geo.Flat(player.HeadPos) + toBoss.normalized * min + Vector3.up * p.y;
            transform.position = ClampArea(p);
        }

        void Visuals()
        {
            // Weapon glow: red for unblockable, a white flash at the deflect cue, otherwise its idle sheen.
            Color c = weaponIdle;
            bool attacking = state == S.Windup || state == S.Hold || state == S.Active;
            if (attacking && cur.kind != AttackKind.Normal)
                c = new Color(1f, 0.08f, 0.04f) * (3f + Mathf.Sin(Time.time * 30f) * 2f);
            else if (attacking && glinted && !impacted)
                c = new Color(1f, 0.95f, 0.85f) * 4f;
            Mat.SetGlow(weaponMat, c);

            var cam = player.Cam;
            if (warnMarker.gameObject.activeSelf)
            {
                warnMarker.position = transform.position + Vector3.up * (height + 0.5f);
                Build.FaceCamera(warnMarker, cam);
                float pulse = 0.85f + 0.15f * Mathf.Sin(Time.time * 20f);
                warnMarker.GetChild(0).localScale = Vector3.one * 0.9f * pulse;
            }
            if (brokenMarker.gameObject.activeSelf)
            {
                brokenMarker.position = Chest;
                Build.FaceCamera(brokenMarker, cam);
                brokenMarker.GetChild(1).localRotation = Quaternion.Euler(0, 0, Time.time * 120f);
                // the ring shrinks as the chance to finish it runs out
                float left = StaggerLeft;
                brokenMarker.GetChild(1).localScale = Vector3.one * Mathf.Lerp(0.35f, 0.8f, left / StaggerTime);
                countdown.text = Mathf.CeilToInt(left).ToString();
            }
        }

        /// <summary>Vertical capsule used for blade hits.</summary>
        public void HurtVolume(out Vector3 a, out Vector3 b, out float r)
        {
            var p = Geo.Flat(transform.position);
            a = p + Vector3.up * 0.4f;
            b = p + Vector3.up * (height - 0.2f);
            r = radius;
        }

        public Vector3 Top => transform.position + Vector3.up * (height + 0.35f);
    }
}
