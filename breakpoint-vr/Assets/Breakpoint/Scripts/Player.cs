using System.Collections.Generic;
using UnityEngine;
using UnityEngine.InputSystem;
using UnityEngine.InputSystem.XR;
using UnityEngine.XR;

namespace Breakpoint
{
    public enum HitOutcome { Miss, Dodged, Deflected, Blocked, Hurt }

    /// <summary>
    /// First-person player. Runs in two modes, chosen at startup:
    ///  VR   - head and both hands tracked (OpenXR). Guard by holding the blade across your body;
    ///         deflect by swinging the blade into the strike (or raising guard just before it lands);
    ///         attack by physically slashing the boss. Duck under sweeps for real.
    ///  Flat - mouse and keyboard, with full first-person arms, a three-hit combo, directional parries,
    ///         lock-on and camera feel. Same combat rules.
    /// </summary>
    public class Player : MonoBehaviour
    {
        public const float DeflectWindow = 0.22f;
        const float EyeHeight = 1.65f, FlatFov = 68f;

        public bool Vr { get; private set; }
        public Camera Cam { get; private set; }
        public Transform Head => Cam.transform;
        public Transform LeftHand { get; private set; }
        public Transform RightHand { get; private set; }
        public Sword Sword { get; private set; }

        public float maxHp = 100f, maxPosture = 100f;
        public int maxFlasks = 3;
        public float Hp { get; private set; }
        public float Posture { get; private set; }
        public int Flasks { get; private set; }
        public bool Dead { get; private set; }
        public bool LockedOn { get; private set; }

        public bool GuardHeld { get; private set; }
        public bool IsStunned => Time.time < stunUntil;
        public bool IsHealing => healPending;
        public bool IsDucking => Vr ? HeadHeight < standingHeight - 0.35f : crouchFlat;
        public float HeadHeight => Head.position.y - transform.position.y;
        public Vector3 HeadPos => Head.position;

        /// <summary>Clamps a world position to the walkable area of the current room.</summary>
        public System.Func<Vector3, Vector3> ClampArea = p => p;
        public Boss Boss;
        public bool InputLocked;
        public bool WoodFloor;

        float guardStart = -9f, lastGuardPress = -9f, lastHurt = -9f;
        float iframesUntil, stunUntil, healUntil, healStart, dashUntil, dashReadyAt, strikeReadyAt;
        bool healPending;
        Vector3 dashVel;
        bool swatArmed = true, snapArmed = true;
        float standingHeight = 1.65f;

        // flat-mode state
        bool crouchFlat;
        float yaw, pitch, eyeY = EyeHeight, bobPhase, lastStepPhase, deathT;
        Transform viewRoot, gourdFlat, lockMarker;
        Transform[] armUpper = new Transform[2], armFore = new Transform[2];
        Pose vmCur, vmTarget;
        readonly float[] vmVel = new float[Pose.Count];
        float vmOmega = 16f;
        float fovKick, fovKickV, flinch, flinchV;

        // combo
        int comboStep = -1;
        float swingT;
        bool swingHitDone, comboQueued;
        static readonly float SwingDur = 0.36f;

        // feedback
        Material fadeMat;
        float fade, dashVignette;

        InputAction move, turn, look, guardBtn, attackBtn, dodgeBtn, healBtn, crouchBtn, escBtn, lockBtn;
        readonly List<InputAction> owned = new List<InputAction>();

        // ---------------------------------------------------------------- view-model poses (flat mode)
        // Root sits 1.5 m below the eye, so h = 1.5 is eye level. az + = right, pitch 90 = up.

        static readonly Pose VmReady = Pose.Make(26, 0.55f, 1.27f, 22, -30, 12);
        static readonly Pose VmGuardMid = Pose.Make(4, 0.5f, 1.36f, 8, -80, 90);
        static readonly Pose VmGuardHigh = Pose.Make(2, 0.44f, 1.64f, 10, -84, 90);
        static readonly Pose VmGuardLeft = Pose.Make(-22, 0.48f, 1.3f, 80, 0, -90);
        static readonly Pose VmGuardRight = Pose.Make(26, 0.48f, 1.3f, 80, 0, 90);
        static readonly Pose VmHeal = Pose.Make(36, 0.42f, 1.0f, 18, -10, 0);
        static readonly Pose VmStun = Pose.Make(40, 0.42f, 0.98f, -24, -10, 20);

        struct Swing { public Pose a, c, f; public float hitAt; }
        static readonly Swing[] Combo =
        {
            // 1: right shoulder down to left hip
            new Swing { a = Pose.Make(52, 0.46f, 1.66f, 112, 14, -40), c = Pose.Make(2, 0.68f, 1.34f, 0, -22, -60), f = Pose.Make(-55, 0.56f, 1.02f, -32, -52, -60), hitAt = 0.55f },
            // 2: rising, left to right
            new Swing { a = Pose.Make(-50, 0.5f, 1.06f, -22, -42, 120), c = Pose.Make(0, 0.68f, 1.4f, 18, 20, 100), f = Pose.Make(55, 0.5f, 1.7f, 58, 42, 100), hitAt = 0.55f },
            // 3: overhead finisher
            new Swing { a = Pose.Make(8, 0.3f, 1.82f, 150, 0, 0), c = Pose.Make(0, 0.7f, 1.34f, -12, 0, 0), f = Pose.Make(-6, 0.58f, 0.98f, -52, 0, 0), hitAt = 0.58f },
        };

        // ---------------------------------------------------------------- setup

        public static Player Create()
        {
            var go = new GameObject("Player");
            var p = go.AddComponent<Player>();
            p.Setup();
            return p;
        }

        void Setup()
        {
            Vr = XRSettings.isDeviceActive;

            var camGo = new GameObject("Head");
            camGo.tag = "MainCamera";
            camGo.transform.SetParent(transform, false);
            Cam = camGo.AddComponent<Camera>();
            Cam.nearClipPlane = 0.03f;
            Cam.farClipPlane = 250f;
            Cam.fieldOfView = FlatFov;
            camGo.AddComponent<AudioListener>();

            LeftHand = Build.Empty("LeftHand", transform, new Vector3(-0.25f, 1.1f, 0.3f));
            RightHand = Build.Empty("RightHand", transform, new Vector3(0.25f, 1.1f, 0.3f));
            var gauntlet = Mat.Lit(new Color(0.1f, 0.09f, 0.1f), 0.45f, 0.6f, Surf.Leather, 2f);

            if (Vr)
            {
                Track(camGo, "<XRHMD>/centerEyePosition", "<XRHMD>/centerEyeRotation");
                Track(LeftHand.gameObject, "<XRController>{LeftHand}/devicePosition", "<XRController>{LeftHand}/deviceRotation");
                Track(RightHand.gameObject, "<XRController>{RightHand}/devicePosition", "<XRController>{RightHand}/deviceRotation");
                var subs = new List<XRInputSubsystem>();
                SubsystemManager.GetSubsystems(subs);
                foreach (var s in subs) s.TrySetTrackingOriginMode(TrackingOriginModeFlags.Floor);
                Gourd(LeftHand, new Vector3(0, -0.02f, 0.04f));
                Build.Mesh(Meshes.RoundedBox(new Vector3(0.08f, 0.07f, 0.1f), 0.03f), LeftHand, new Vector3(0, -0.01f, -0.02f), gauntlet, default, null, false);
                Build.Mesh(Meshes.RoundedBox(new Vector3(0.08f, 0.07f, 0.1f), 0.03f), RightHand, new Vector3(0, 0, -0.01f), gauntlet, default, null, false);
            }
            else
            {
                camGo.transform.localPosition = new Vector3(0, EyeHeight, 0);
                viewRoot = Build.Empty("ViewRoot", camGo.transform, new Vector3(0, -1.5f, -0.05f));
                RightHand.SetParent(camGo.transform, false);
                LeftHand.SetParent(camGo.transform, false);
                BuildArms(gauntlet);
                gourdFlat = Gourd(LeftHand, new Vector3(0, 0.03f, 0.05f));
                gourdFlat.gameObject.SetActive(false);
                vmCur = vmTarget = VmReady;

                lockMarker = Build.Prim(PrimitiveType.Quad, null, Vector3.zero, Vector3.one * 0.14f, Mat.Additive(new Color(1f, 0.95f, 0.85f), Tex.Ring), default, false).transform;
                lockMarker.name = "LockOn";
                lockMarker.SetParent(transform, true);
                lockMarker.gameObject.SetActive(false);
            }

            Sword = Sword.Create(RightHand);

            // Full-view fade quad for transitions and the dash comfort vignette.
            var fq = Build.Prim(PrimitiveType.Quad, Head, new Vector3(0, 0, Cam.nearClipPlane + 0.02f), Vector3.one * 0.5f, Mat.Unlit(new Color(0, 0, 0, 0)), default, false);
            fadeMat = fq.GetComponent<Renderer>().material;
            fq.GetComponent<Renderer>().sortingOrder = 100;

            BindInputs();
            ResetStats();
        }

        void BuildArms(Material gauntlet)
        {
            var sleeve = Mat.Cloth(new Color(0.07f, 0.065f, 0.08f));
            var guard = Mat.Lit(new Color(0.28f, 0.05f, 0.04f), 0.6f, 0f, Surf.Lacquer);
            var trim = Mat.Lit(new Color(0.7f, 0.55f, 0.28f), 0.6f, 0.9f, Surf.Bronze);
            for (int i = 0; i < 2; i++)
            {
                armUpper[i] = Build.Empty("UpperArm", Head, Vector3.zero);
                armFore[i] = Build.Empty("ForeArm", Head, Vector3.zero);
                Build.Mesh(Meshes.Limb(0.34f, 0.045f, 0.04f), armUpper[i], Vector3.zero, sleeve, default, null, false);
                Build.Mesh(Meshes.Limb(0.32f, 0.038f, 0.032f), armFore[i], Vector3.zero, sleeve, default, null, false);
                Build.Mesh(Meshes.Lathe(new[] { new Vector2(0.042f, 0.1f), new Vector2(0.048f, 0.2f), new Vector2(0.038f, 0.31f) }, 14, true), armFore[i], Vector3.zero, guard, default, null, false);
                Build.Mesh(Meshes.Torus(0.039f, 0.005f, 14, 4), armFore[i], new Vector3(0, 0, 0.305f), trim, new Vector3(90, 0, 0), null, false);
            }
            Build.Mesh(Meshes.RoundedBox(new Vector3(0.075f, 0.065f, 0.09f), 0.028f), RightHand, new Vector3(0, -0.004f, 0f), gauntlet, default, null, false);
            Build.Mesh(Meshes.RoundedBox(new Vector3(0.075f, 0.065f, 0.09f), 0.028f), LeftHand, new Vector3(0, -0.004f, 0f), gauntlet, default, null, false);
        }

        static Transform Gourd(Transform hand, Vector3 at)
        {
            var m = Mat.Lit(new Color(0.55f, 0.34f, 0.14f), 0.55f, 0f, Surf.Lacquer);
            var g = Build.Empty("Gourd", hand, at);
            Build.Mesh(Meshes.Lathe(new[]
            {
                new Vector2(0.001f, -0.06f), new Vector2(0.04f, -0.05f), new Vector2(0.05f, -0.02f), new Vector2(0.04f, 0.02f),
                new Vector2(0.022f, 0.04f), new Vector2(0.032f, 0.07f), new Vector2(0.025f, 0.095f), new Vector2(0.012f, 0.11f), new Vector2(0.012f, 0.125f), new Vector2(0.001f, 0.126f),
            }, 16, true), g, Vector3.zero, m, default, null, false);
            Build.Mesh(Meshes.Torus(0.024f, 0.006f, 12, 4), g, new Vector3(0, 0, 0.035f), Mat.Lit(new Color(0.6f, 0.08f, 0.06f), 0.2f, 0f, Surf.Rope), new Vector3(90, 0, 0), null, false);
            return g;
        }

        void Track(GameObject go, string pos, string rot)
        {
            var tpd = go.AddComponent<TrackedPoseDriver>();
            var p = Own(new InputAction(go.name + "Pos", InputActionType.Value, pos, expectedControlType: "Vector3"));
            var r = Own(new InputAction(go.name + "Rot", InputActionType.Value, rot, expectedControlType: "Quaternion"));
            tpd.positionInput = new InputActionProperty(p);
            tpd.rotationInput = new InputActionProperty(r);
            tpd.trackingType = TrackedPoseDriver.TrackingType.RotationAndPosition;
            tpd.updateType = TrackedPoseDriver.UpdateType.UpdateAndBeforeRender;
        }

        InputAction Own(InputAction a)
        {
            owned.Add(a);
            a.Enable();
            return a;
        }

        InputAction Button(string name, params string[] bindings)
        {
            var a = new InputAction(name, InputActionType.Button);
            foreach (var b in bindings) a.AddBinding(b);
            return Own(a);
        }

        void BindInputs()
        {
            move = new InputAction("move", InputActionType.Value, expectedControlType: "Vector2");
            move.AddCompositeBinding("2DVector")
                .With("Up", "<Keyboard>/w").With("Down", "<Keyboard>/s")
                .With("Left", "<Keyboard>/a").With("Right", "<Keyboard>/d");
            move.AddBinding("<XRController>{LeftHand}/{Primary2DAxis}");
            Own(move);
            turn = Own(new InputAction("turn", InputActionType.Value, "<XRController>{RightHand}/{Primary2DAxis}", expectedControlType: "Vector2"));
            look = Own(new InputAction("look", InputActionType.Value, "<Mouse>/delta", expectedControlType: "Vector2"));

            guardBtn = Button("guard", "<Mouse>/rightButton");
            attackBtn = Button("attack", "<Mouse>/leftButton");
            dodgeBtn = Button("dodge", "<Keyboard>/space", "<XRController>{RightHand}/{PrimaryButton}");
            healBtn = Button("heal", "<Keyboard>/r", "<XRController>{LeftHand}/{PrimaryButton}");
            crouchBtn = Button("crouch", "<Keyboard>/leftCtrl", "<Keyboard>/c");
            escBtn = Button("esc", "<Keyboard>/escape");
            lockBtn = Button("lock", "<Keyboard>/q", "<Mouse>/middleButton");
        }

        void OnDestroy()
        {
            foreach (var a in owned) a.Dispose();
        }

        public void ResetStats()
        {
            Hp = maxHp;
            Posture = 0;
            Flasks = maxFlasks;
            Dead = false;
            healPending = false;
            stunUntil = 0;
            deathT = 0;
            comboStep = -1;
            LockedOn = false;
            Look.Drain(0f);
        }

        /// <summary>Moves the rig so the player's head stands at pos, facing yawDeg.</summary>
        public void Teleport(Vector3 pos, float yawDeg)
        {
            if (Vr)
            {
                float headYaw = Head.eulerAngles.y;
                transform.RotateAround(Geo.Flat(Head.position) + transform.position.y * Vector3.up, Vector3.up, yawDeg - headYaw);
                transform.position += Geo.Flat(pos - Head.position);
            }
            else
            {
                yaw = yawDeg;
                pitch = 0;
                transform.SetPositionAndRotation(Geo.Flat(pos), Quaternion.Euler(0, yaw, 0));
                Head.localRotation = Quaternion.identity;
            }
        }

        public void SetFade(float a) => fade = a;

        public void SetLock(bool on) => LockedOn = on && Boss != null && Boss.Alive;

        // ---------------------------------------------------------------- update

        void Update()
        {
            float dt = Time.deltaTime;
            float now = Time.time;

            if (!Vr) FlatLook(dt);
            else
            {
                // Learn standing height so ducking works for any player height.
                float h = HeadHeight;
                if (h > standingHeight) standingHeight = h;
                else standingHeight = Mathf.Max(1.1f, standingHeight - dt * 0.01f);
            }

            if (!Dead && !InputLocked)
            {
                Locomotion(dt, now);
                UpdateGuard(now);
                UpdateAttack(now, dt);
                UpdateHeal(now);
            }
            else
            {
                GuardHeld = false;
                Sword.Trail.emitting = false;
            }

            // Posture recovers when you haven't been hit for a moment; faster while guarding, slower when hurt.
            if (now - lastHurt > 1.0f && !IsStunned)
            {
                float rate = (GuardHeld ? 22f : 12f) * (0.4f + 0.6f * Hp / maxHp);
                Posture = Mathf.Max(0, Posture - rate * dt);
            }

            KeepClear();
            UpdateFeedback();
            Look.Tick(Dead ? 1f : Hp / maxHp);
        }

        void FlatLook(float dt)
        {
            if (lockBtn.WasPressedThisFrame())
            {
                LockedOn = !LockedOn && Boss != null && Boss.Alive;
            }
            if (Boss == null || !Boss.Alive) LockedOn = false;

            if (escBtn.WasPressedThisFrame()) { Cursor.lockState = CursorLockMode.None; Cursor.visible = true; }
            bool captured = Cursor.lockState == CursorLockMode.Locked;
            if (!captured && attackBtn.WasPressedThisFrame())
            {
                Cursor.lockState = CursorLockMode.Locked;
                Cursor.visible = false;
                strikeReadyAt = Time.time + 0.2f; // don't swing on the click that captures the mouse
            }

            if (Dead) return;
            if (LockedOn)
            {
                var to = LockPoint() - Head.position;
                float wantYaw = Quaternion.LookRotation(Geo.Flat(to)).eulerAngles.y;
                float wantPitch = -Mathf.Atan2(to.y, Geo.Flat(to).magnitude) * Mathf.Rad2Deg;
                float k = 1f - Mathf.Exp(-dt * 9f);
                yaw = Mathf.LerpAngle(yaw, wantYaw, k);
                pitch = Mathf.Lerp(pitch, Mathf.Clamp(wantPitch, -40f, 40f), k);
            }
            else if (captured)
            {
                var d = look.ReadValue<Vector2>() * 0.12f;
                yaw += d.x;
                pitch = Mathf.Clamp(pitch - d.y, -80f, 80f);
            }
            transform.rotation = Quaternion.Euler(0, yaw, 0);
        }

        void Locomotion(float dt, float now)
        {
            var f = Geo.Flat(Head.forward).normalized;
            var r = Geo.Flat(Head.right).normalized;
            var mv = move.ReadValue<Vector2>();
            var wish = Vector3.ClampMagnitude(f * mv.y + r * mv.x, 1f);

            if (!Vr) crouchFlat = crouchBtn.IsPressed();

            float speed = (Vr ? 2.2f : 3.4f) * (IsDucking ? 0.5f : 1f) * (healPending ? 0.5f : 1f) * (IsStunned ? 0.3f : 1f)
                          * (comboStep >= 0 ? 0.45f : 1f) * (GuardHeld ? 0.7f : 1f);
            transform.position += wish * speed * dt;

            if (!Vr && wish.sqrMagnitude > 0.01f)
            {
                bobPhase += dt * speed * 2.6f;
                if (Mathf.Floor(bobPhase / Mathf.PI) != Mathf.Floor(lastStepPhase / Mathf.PI))
                    Sfx.Step(transform.position, WoodFloor, 0.22f);
                lastStepPhase = bobPhase;
            }

            if (dodgeBtn.WasPressedThisFrame() && now >= dashReadyAt && !IsStunned)
            {
                var dir = wish.sqrMagnitude > 0.04f ? wish.normalized : -f;
                dashVel = dir * 11f;
                dashUntil = now + 0.22f;
                iframesUntil = now + 0.32f;
                dashReadyAt = now + 0.65f;
                dashVignette = Vr ? 1f : 0f; // comfort: dim the periphery during fast artificial motion
                fovKickV += Vr ? 0f : 60f;
                Sfx.Dash();
                Fx.Emit(transform.position + Vector3.up * 0.05f, -dir + Vector3.up * 0.3f, new Fx.Burst
                {
                    count = 10, life = 0.7f, lifeJitter = 0.4f, speed = 1.5f, speedJitter = 0.5f, size = 0.35f, sizeJitter = 0.4f,
                    drag = 3f, spread = 40f, color = new Color(0.55f, 0.5f, 0.45f, 0.25f), sizeGrow = true,
                });
            }
            if (now < dashUntil) transform.position += dashVel * dt;

            if (Vr)
            {
                float rx = turn.ReadValue<Vector2>().x;
                if (snapArmed && Mathf.Abs(rx) > 0.7f)
                {
                    transform.RotateAround(Head.position, Vector3.up, 30f * Mathf.Sign(rx));
                    snapArmed = false;
                }
                else if (Mathf.Abs(rx) < 0.3f) snapArmed = true;
            }
        }

        void KeepClear()
        {
            var hp = Head.position;
            var c = ClampArea(hp);
            transform.position += Geo.Flat(c - hp);

            if (Boss != null && Boss.Alive)
            {
                var d = Geo.Flat(Head.position - Boss.transform.position);
                float min = Boss.radius + 0.35f;
                if (d.magnitude < min)
                    transform.position += (d.sqrMagnitude < 1e-4f ? -Boss.transform.forward : d.normalized) * (min - d.magnitude);
            }
        }

        void UpdateGuard(float now)
        {
            bool canGuard = !IsStunned && !healPending && comboStep < 0;
            if (!Vr)
            {
                // Press guard just before a hit to deflect. Mashing doesn't refresh the window.
                if (guardBtn.WasPressedThisFrame() && canGuard)
                {
                    if (now - lastGuardPress > 0.3f) guardStart = now;
                    lastGuardPress = now;
                }
                GuardHeld = canGuard && guardBtn.IsPressed();
                return;
            }

            // VR: the blade must be across the front of your body, not pointed at the enemy or dangling.
            var f = Geo.Flat(Head.forward).normalized;
            var right = Vector3.Cross(Vector3.up, f);
            var rel = Sword.Mid - Head.position;
            float z = Vector3.Dot(rel, f), x = Vector3.Dot(rel, right), y = rel.y;
            float pointing = Vector3.Angle((Sword.Tip - Sword.Base).normalized, f);
            bool inZone = canGuard && z > 0.1f && z < 0.95f && Mathf.Abs(x) < 0.65f && y > -0.85f && y < 0.45f && pointing > 35f;

            if (inZone && !GuardHeld) guardStart = now; // just raised guard
            // Swat-parry: a fast flick inside the guard zone re-opens the deflect window (rising edge only).
            if (inZone && Sword.TipSpeed > 2.5f && swatArmed) { guardStart = now; swatArmed = false; }
            if (Sword.TipSpeed < 1.2f) swatArmed = true;
            GuardHeld = inZone;
        }

        void UpdateAttack(float now, float dt)
        {
            if (Vr)
            {
                Sword.Trail.emitting = Sword.TipSpeed > 3f;
                if (Boss == null || !Boss.Alive || now < strikeReadyAt || IsStunned || Sword.TipSpeed < 2.0f) return;
                Boss.HurtVolume(out var a, out var b, out var rad);
                if (Geo.SegSegDistSq(Sword.Base, Sword.Tip, a, b) < rad * rad)
                {
                    float power = Mathf.Clamp(Sword.TipSpeed / 4f, 0.6f, 1.3f);
                    Boss.ReceiveStrike(this, power, Sword.Mid);
                    strikeReadyAt = now + 0.35f;
                    Haptics.Pulse(true, 0.6f, 0.08f);
                }
                return;
            }

            bool captured = Cursor.lockState == CursorLockMode.Locked;
            bool pressed = attackBtn.WasPressedThisFrame() && captured && now >= strikeReadyAt;
            if (comboStep < 0)
            {
                if (pressed && !IsStunned && !healPending) StartSwing(0);
                return;
            }

            swingT += dt / SwingDur;
            var s = Combo[comboStep];
            if (pressed && swingT > 0.3f && comboStep < Combo.Length - 1) comboQueued = true;

            if (!swingHitDone && swingT >= s.hitAt)
            {
                swingHitDone = true;
                TryHit(comboStep == Combo.Length - 1 ? 1.25f : 1f);
            }
            Sword.Trail.emitting = swingT > 0.3f && swingT < 0.9f;

            if (comboQueued && swingT >= 0.78f) { StartSwing(comboStep + 1); return; }
            if (swingT >= 1f)
            {
                strikeReadyAt = now + (comboStep == Combo.Length - 1 ? 0.35f : 0.08f);
                comboStep = -1;
                Sword.Trail.emitting = false;
                vmOmega = 14f;
            }
        }

        void StartSwing(int step)
        {
            comboStep = step;
            swingT = 0f;
            swingHitDone = false;
            comboQueued = false;
        }

        void TryHit(float power)
        {
            Sfx.Swish(Sword.Mid, 0);
            if (Boss == null || !Boss.Alive) return;
            var d = Geo.Flat(Boss.transform.position - Head.position);
            float reach = d.magnitude - Boss.radius;
            if (reach < 1.9f && Vector3.Angle(Geo.Flat(Head.forward), d) < 55f)
            {
                var point = Boss.Chest + (Head.position - Boss.Chest).normalized * Boss.radius * 0.8f + Vector3.down * 0.2f;
                Boss.ReceiveStrike(this, power, point);
                Game.Hitstop(0.045f);
                flinchV -= 60f;
            }
        }

        void UpdateHeal(float now)
        {
            if (healBtn.WasPressedThisFrame() && Flasks > 0 && !healPending && !IsStunned && comboStep < 0)
            {
                if (Vr && Vector3.Distance(LeftHand.position, Head.position) > 0.35f)
                {
                    Game.I.Hud.Hint("Raise the gourd to your mouth, then press X");
                }
                else
                {
                    Flasks--;
                    healPending = true;
                    healStart = now;
                    healUntil = now + 0.95f;
                    Sfx.Drink();
                }
            }
            if (healPending && now >= healUntil)
            {
                healPending = false;
                Hp = Mathf.Min(maxHp, Hp + 45f);
                Fx.Embers(Head.position + Head.forward * 0.5f - Vector3.up * 0.4f, 24, new Color(0.4f, 1f, 0.6f), 0.3f, 1.2f);
            }
        }

        // ---------------------------------------------------------------- combat

        /// <summary>Called by a boss when one of its attacks connects with the player's space.</summary>
        public HitOutcome ReceiveAttack(AttackDef atk, Vector3 from)
        {
            if (Dead) return HitOutcome.Miss;
            float now = Time.time;
            if (now < iframesUntil)
            {
                Game.I.Hud.Hint("Dodged", 0.6f);
                return HitOutcome.Dodged;
            }

            var contact = Vector3.Lerp(Sword.Mid, from, 0.3f);
            var away = (from - Head.position).normalized;
            if (atk.kind == AttackKind.Normal && GuardHeld)
            {
                if (now - guardStart <= DeflectWindow)
                {
                    Posture = Mathf.Min(maxPosture - 1f, Posture + atk.posture * 0.2f);
                    Sfx.Clang(contact);
                    Fx.Sparks(contact, away, new Color(1f, 0.85f, 0.45f), 1.3f);
                    Sword.Flash(new Color(1f, 0.85f, 0.4f));
                    Haptics.Pulse(true, 1f, 0.12f);
                    Game.Hitstop(0.08f);
                    Look.Shock(0.3f);
                    Fx.Shake(0.15f);
                    fovKickV -= 70f;
                    vmVel[3] += 350f; // blade snaps up off the impact
                    vmVel[0] += Random.Range(-150f, 150f);
                    Game.I.Hud.Deflected();
                    return HitOutcome.Deflected;
                }

                Posture += atk.posture;
                lastHurt = now;
                Sfx.Block(contact);
                Fx.Sparks(contact, away, new Color(1f, 0.6f, 0.3f), 0.5f);
                Haptics.Pulse(true, 0.5f, 0.1f);
                Fx.Shake(0.2f);
                vmVel[2] -= 2.5f; // the hit drives the guard down
                flinchV += 40f;
                if (Posture >= maxPosture)
                {
                    Posture = maxPosture * 0.6f;
                    stunUntil = now + 1.2f;
                    Sfx.Crash(Head.position);
                    Look.Shock(0.4f);
                    Game.I.Hud.Hint("Guard broken!", 1.2f);
                }
                return HitOutcome.Blocked;
            }

            Hp -= atk.damage;
            Posture = Mathf.Min(maxPosture - 1f, Posture + atk.posture * 0.4f);
            lastHurt = now;
            healPending = false; // getting hit spills the flask
            comboStep = -1;
            Sfx.Hit(Head.position + away * 0.3f);
            Fx.Hit(Head.position + away * 0.5f + Vector3.down * 0.3f, -away, new Color(1f, 0.3f, 0.2f));
            Look.Hurt(0.9f);
            Fx.Shake(0.45f);
            flinchV += 120f;
            Haptics.Pulse(true, 0.9f, 0.2f);
            Haptics.Pulse(false, 0.9f, 0.2f);
            if (Hp <= 0)
            {
                Hp = 0;
                Dead = true;
                LockedOn = false;
                Game.I.OnPlayerDied();
            }
            return HitOutcome.Hurt;
        }

        // ---------------------------------------------------------------- presentation

        void LateUpdate()
        {
            if (Vr) return;
            float dt = Mathf.Max(Time.unscaledDeltaTime, 1e-4f);
            float sdt = Mathf.Max(Time.deltaTime, 1e-5f);

            // camera: crouch, bob, shake, flinch, death fall
            Geo.Spring(ref fovKick, ref fovKickV, 0f, 12f, dt, 0.5f);
            Geo.Spring(ref flinch, ref flinchV, 0f, 14f, dt, 0.45f);
            float targetEye = Dead ? 0.45f : crouchFlat ? 1.05f : EyeHeight;
            eyeY = Mathf.Lerp(eyeY, targetEye, 1f - Mathf.Exp(-dt * (Dead ? 3f : 12f)));
            float moving = Mathf.Clamp01(move.ReadValue<Vector2>().magnitude) * (InputLocked || Dead ? 0f : 1f);
            float bobY = Mathf.Sin(bobPhase * 2f) * 0.018f * moving, bobX = Mathf.Cos(bobPhase) * 0.012f * moving;
            if (Dead) deathT = Mathf.Min(1f, deathT + dt * 0.8f);

            float t = Time.unscaledTime;
            float shake = Fx.Trauma * Fx.Trauma;
            float sx = (Mathf.PerlinNoise(t * 12f, 0.1f) - 0.5f) * 2f * shake * 2f;
            float sy = (Mathf.PerlinNoise(0.3f, t * 12f) - 0.5f) * 2f * shake * 2f;
            float sz = (Mathf.PerlinNoise(t * 9f, 5f) - 0.5f) * 2f * shake * 2.5f;
            Head.localPosition = new Vector3(bobX, eyeY + bobY, 0);
            Head.localRotation = Quaternion.Euler(pitch + sx + flinch * 0.05f + deathT * 25f, sy, sz + deathT * 28f);
            Cam.fieldOfView = FlatFov + fovKick * 0.05f;

            // view model
            vmTarget = ChooseViewPose();
            bool swinging = comboStep >= 0;
            if (swinging)
            {
                var s = Combo[comboStep];
                float u = Mathf.Clamp01(swingT);
                const float wind = 0.3f;
                Pose p;
                if (u < wind) p = Pose.Lerp(vmCur, s.a, Geo.EaseOutCubic(u / wind));
                else if (u < s.hitAt) p = Pose.Lerp(s.a, s.c, Geo.EaseInCubic((u - wind) / (s.hitAt - wind)) * 0.8f + (u - wind) / (s.hitAt - wind) * 0.2f);
                else p = Pose.Lerp(s.c, s.f, Geo.EaseOutCubic((u - s.hitAt) / (1f - s.hitAt)));
                vmCur = p;
                for (int i = 0; i < Pose.Count; i++) vmVel[i] = 0f;
            }
            else
            {
                float omega = GuardHeld ? 26f : vmOmega;
                for (int i = 0; i < Pose.Count; i++)
                {
                    float x = vmCur[i], v = vmVel[i];
                    Geo.Spring(ref x, ref v, vmTarget[i], omega, sdt, 0.85f);
                    vmCur[i] = x;
                    vmVel[i] = v;
                }
            }
            var idle = vmCur;
            idle.h += Mathf.Sin(Time.time * 1.6f) * 0.006f + bobY * 0.6f;
            idle.az += bobX * 30f;
            idle.Weapon(out var wp, out var wr);
            RightHand.SetPositionAndRotation(viewRoot.TransformPoint(wp), viewRoot.rotation * wr);

            // left hand: on the pommel, or raising the gourd
            bool drinking = healPending;
            gourdFlat.gameObject.SetActive(drinking);
            Vector3 leftTarget;
            Quaternion leftRot;
            if (drinking)
            {
                float k = Mathf.Clamp01((Time.time - healStart) / 0.3f);
                var mouth = Head.TransformPoint(new Vector3(0.02f, -0.12f, 0.16f));
                var low = Head.TransformPoint(new Vector3(-0.2f, -0.45f, 0.3f));
                leftTarget = Vector3.Lerp(low, mouth, Geo.EaseOutCubic(k));
                leftRot = Head.rotation * Quaternion.Euler(-60f * k - 10f, 20f, 0);
            }
            else
            {
                leftTarget = Sword.transform.TransformPoint(Sword.PommelLocal);
                leftRot = RightHand.rotation;
            }
            LeftHand.SetPositionAndRotation(leftTarget, leftRot);

            // arms: two-bone IK from shoulders below the camera
            for (int i = 0; i < 2; i++)
            {
                float sg = i == 0 ? -1f : 1f;
                var shoulder = Head.TransformPoint(new Vector3(sg * 0.2f, -0.62f, 0.0f));
                var pole = Head.TransformDirection(new Vector3(sg * 0.6f, -1f, 0.1f));
                var target = i == 0 ? LeftHand.position : RightHand.position;
                Geo.TwoBone(armUpper[i], armFore[i], shoulder, target - (i == 0 ? LeftHand.forward : RightHand.forward) * 0.02f, pole, 0.34f, 0.32f);
            }

            // lock-on marker
            if (lockMarker != null)
            {
                lockMarker.gameObject.SetActive(LockedOn && Boss != null);
                if (LockedOn && Boss != null)
                {
                    lockMarker.position = LockPoint();
                    lockMarker.rotation = Quaternion.LookRotation(lockMarker.position - Head.position);
                    lockMarker.localScale = Vector3.one * (0.16f + Mathf.Sin(Time.time * 6f) * 0.01f) * Vector3.Distance(Head.position, lockMarker.position) / 4f;
                }
            }
        }

        /// <summary>A steady aim point on the boss: its root plus a fixed height, so steps and breathing don't jiggle the camera.</summary>
        Vector3 LockPoint() => Geo.Flat(Boss.transform.position) + Vector3.up * Boss.height * 0.6f;

        Pose ChooseViewPose()
        {
            if (IsStunned) return VmStun;
            if (healPending) return VmHeal;
            if (!GuardHeld) return VmReady;
            var a = Boss != null ? Boss.Incoming : null;
            if (a == null || a.kind == AttackKind.PerilousThrust) return VmGuardMid;
            if (a.anticip.pitch > 100f) return VmGuardHigh;
            if (a.anticip.az > 40f) return VmGuardLeft;   // boss's right is the player's left
            if (a.anticip.az < -40f) return VmGuardRight;
            return VmGuardMid;
        }

        void UpdateFeedback()
        {
            float dt = Time.unscaledDeltaTime;
            dashVignette = Mathf.Max(0, dashVignette - dt * 4f);
            float black = Mathf.Max(fade, dashVignette * 0.45f);
            fadeMat.color = new Color(0f, 0f, 0f, black);
        }
    }
}
