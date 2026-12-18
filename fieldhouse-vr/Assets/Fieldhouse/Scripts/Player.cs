using System.Collections.Generic;
using UnityEngine;
using UnityEngine.InputSystem;
using UnityEngine.InputSystem.XR;
using UnityEngine.XR;

namespace Fieldhouse
{
    /// <summary>
    /// First-person player rig. Two modes, chosen at startup (same as Breakpoint VR):
    ///  VR   - head and both hands tracked through OpenXR. The drills read real hand motion: the bat follows your
    ///         hands, and a shot leaves your hand with the velocity and wrist spin you gave it.
    ///  Flat - mouse and keyboard with first-person arms. Each drill maps the same skill onto the mouse
    ///         (a contact point and swing timing for batting, aim, arc and power for shooting).
    /// The rig only knows about hands and input. What is in the hands is up to the active drill.
    /// </summary>
    public class Player : MonoBehaviour
    {
        const float EyeHeight = 1.65f, FlatFov = 70f;

        public bool Vr { get; private set; }
        public Camera Cam { get; private set; }
        public Transform Head => Cam.transform;
        public Transform LeftHand { get; private set; }
        public Transform RightHand { get; private set; }

        /// <summary>Shoots (and throws) left-handed. In VR it decides which controller is the shooting hand.</summary>
        public bool LeftHanded { get; private set; }
        public Transform Dominant => LeftHanded ? LeftHand : RightHand;
        public Transform OffHand => LeftHanded ? RightHand : LeftHand;
        public const string LeftyKey = "fieldhouse.lefty";

        /// <summary>Bats left (stands on the first-base side). Separate from the shooting hand: plenty of players bat one way and shoot the other.</summary>
        public bool BatsLeft { get; private set; }
        /// <summary>The controller that holds the bat in VR: the right hand for a right-handed batter, the left for a lefty.</summary>
        public Transform BatHand => BatsLeft ? LeftHand : RightHand;
        public const string BatsLeftKey = "fieldhouse.batsLeft";

        public bool InputLocked;
        /// <summary>The settings menu is up: drill input, walking and turning pause; the menu reads the controls.</summary>
        public bool MenuOpen;
        /// <summary>The drill holds the player in place (batter's box, shooting spot). Snap turn still works in VR.</summary>
        public bool MoveLocked;
        /// <summary>
        /// VR: goes up when the headset starts tracking and when the player recenters (hold the Oculus button). A drill that
        /// placed you before then (the head wasn't tracked yet, so your spot in the room wasn't known) places you again.
        /// </summary>
        public int PlaceEpoch { get; private set; }
        bool headTracked;
        /// <summary>Flat mode: the mouse drives a drill cursor (the batting contact point) instead of the camera.</summary>
        public bool FlatCursorMode;
        /// <summary>Flat mode: the drill positions the hands each frame, just before the arm IK runs.</summary>
        public System.Action FlatPose;
        public System.Func<Vector3, Vector3> ClampArea = p => p;

        public Vector3 HeadPos => Head.position;
        /// <summary>Eye height above the floor (the corrected floor, once calibrated).</summary>
        public float HeadHeight => Head.position.y - transform.position.y + floorOffset;
        /// <summary>Standing eye height: the calibrated one, else the tallest head height seen. Fits the strike zone, tee and stance to each player.</summary>
        public float StandingHeight => standingHeight;
        /// <summary>Top of the head: eye height plus the eye-to-crown distance of an average adult.</summary>
        public float BodyHeight => standingHeight + EyeToCrown;
        public const float EyeToCrown = 0.11f;

        /// <summary>
        /// The calibration step is up (Calibration.cs). Like the menu, it pauses drill input and walking.
        /// </summary>
        public bool Calibrating;
        /// <summary>VR: how far the rig is raised so the floor you touched is the game's floor. Undoes an off Quest floor.</summary>
        public float FloorOffset => floorOffset;
        public bool HeightCalibrated => calibratedEye > 0f;
        public const string FloorKey = "fieldhouse.floorOffset", EyeKey = "fieldhouse.eyeHeight";
        float floorOffset, calibratedEye = -1f;
        public float Yaw => yaw;
        public float Pitch => pitch;

        float yaw, pitch, standingHeight = EyeHeight, bobPhase, lastStepPhase;
        bool snapArmed = true;
        Transform viewRoot;
        readonly Transform[] armUpper = new Transform[2], armFore = new Transform[2];
        readonly List<Transform> gloves = new List<Transform>();
        Material fadeMat;
        float fade;

        InputAction move, turn, look, fire, alt, gripL, gripR, trigL, trigR, primL, primR, secL, secR, menuL;
        InputAction keyMode, keyNet, keyNetProfile, keyBack, keyEsc, keyAssist, keyUp, keyDown, keySelect;
        readonly InputAction[] keyNum = new InputAction[4];
        readonly List<InputAction> owned = new List<InputAction>();

        // hand history for throw velocity and wrist spin
        const int HistLen = 48;
        class Hist
        {
            public readonly Vector3[] p = new Vector3[HistLen];
            public readonly Quaternion[] r = new Quaternion[HistLen];
            public readonly float[] t = new float[HistLen];
            public int head, n;
        }
        readonly Hist histL = new Hist(), histR = new Hist();

        // ---------------------------------------------------------------- setup

        public static Player Create()
        {
            var p = new GameObject("Player").AddComponent<Player>();
            p.Setup();
            return p;
        }

        void Setup()
        {
            Vr = XRSettings.isDeviceActive;
            if (Vr)
            {
                Application.runInBackground = true;
                InputSystem.settings.backgroundBehavior = InputSettings.BackgroundBehavior.IgnoreFocus;
            }

            var camGo = new GameObject("Head") { tag = "MainCamera" };
            camGo.transform.SetParent(transform, false);
            Cam = camGo.AddComponent<Camera>();
            Cam.nearClipPlane = 0.03f;
            Cam.farClipPlane = 400f;
            Cam.fieldOfView = FlatFov;
            camGo.AddComponent<AudioListener>();

            LeftHand = Build.Empty("LeftHand", transform, new Vector3(-0.25f, 1.1f, 0.3f));
            RightHand = Build.Empty("RightHand", transform, new Vector3(0.25f, 1.1f, 0.3f));
            var glove = Mat.Lit(new Color(0.85f, 0.85f, 0.88f), 0.35f, 0f, Surf.Leather, 2f);
            var strap = Mat.Lit(new Color(0.08f, 0.2f, 0.55f), 0.3f, 0f, Surf.Cloth, 3f);

            if (Vr)
            {
                Track(camGo, "<XRHMD>/centerEyePosition", "<XRHMD>/centerEyeRotation");
                Track(LeftHand.gameObject, "<XRController>{LeftHand}/devicePosition", "<XRController>{LeftHand}/deviceRotation");
                Track(RightHand.gameObject, "<XRController>{RightHand}/devicePosition", "<XRController>{RightHand}/deviceRotation");
                var subs = new List<XRInputSubsystem>();
                SubsystemManager.GetSubsystems(subs);
                foreach (var s in subs)
                {
                    s.TrySetTrackingOriginMode(TrackingOriginModeFlags.Floor);
                    s.trackingOriginUpdated += _ => PlaceEpoch++;
                }
            }
            else
            {
                camGo.transform.localPosition = new Vector3(0, EyeHeight, 0);
                viewRoot = Build.Empty("ViewRoot", camGo.transform, Vector3.zero);
                RightHand.SetParent(camGo.transform, false);
                LeftHand.SetParent(camGo.transform, false);
                var sleeve = Mat.Cloth(new Color(0.08f, 0.18f, 0.45f));
                var skin = Mat.Lit(new Color(0.62f, 0.45f, 0.34f), 0.35f);
                for (int i = 0; i < 2; i++)
                {
                    armUpper[i] = Build.Empty("UpperArm", Head, Vector3.zero);
                    armFore[i] = Build.Empty("ForeArm", Head, Vector3.zero);
                    Build.Mesh(Meshes.Limb(0.3f, 0.05f, 0.042f), armUpper[i], Vector3.zero, sleeve, default, null, false);
                    Build.Mesh(Meshes.Limb(0.28f, 0.036f, 0.03f), armFore[i], Vector3.zero, skin, default, null, false);
                }
            }
            // batting gloves: a padded palm block with a wrist strap, both modes
            foreach (var h in new[] { LeftHand, RightHand })
            {
                var g = Build.Empty("Glove", h, Vector3.zero);
                Build.Mesh(Meshes.RoundedBox(new Vector3(0.075f, 0.06f, 0.095f), 0.027f), g, new Vector3(0, -0.005f, -0.005f), glove, default, null, false);
                Build.Mesh(Meshes.RoundedBox(new Vector3(0.07f, 0.055f, 0.03f), 0.012f), g, new Vector3(0, -0.005f, -0.06f), strap, default, null, false);
                gloves.Add(g);
            }

            var fq = Build.Prim(PrimitiveType.Quad, Head, new Vector3(0, 0, Cam.nearClipPlane + 0.02f), Vector3.one * 0.5f, Mat.Unlit(new Color(0, 0, 0, 0)), default, false);
            fadeMat = fq.GetComponent<Renderer>().material;
            fq.GetComponent<Renderer>().sortingOrder = 100;

            BindInputs();
            LeftHanded = PlayerPrefs.GetInt(LeftyKey, 0) == 1;
            BatsLeft = PlayerPrefs.GetInt(BatsLeftKey, LeftHanded ? 1 : 0) == 1;
            if (Vr)
            {
                floorOffset = PlayerPrefs.GetFloat(FloorKey, 0f);
                calibratedEye = PlayerPrefs.GetFloat(EyeKey, -1f);
                if (calibratedEye > 0f) standingHeight = calibratedEye;
                transform.position = new Vector3(transform.position.x, floorOffset, transform.position.z);
                Debug.Log(HeightCalibrated
                    ? $"[Calib] saved: floor {floorOffset * 100f:+0.0;-0.0} cm, eye {calibratedEye:0.000} m, height {FeetInches(BodyHeight)}"
                    : "[Calib] not calibrated yet: Quest's floor, height from the tallest head pose");
            }
        }

        /// <summary>Raise (or lower) the whole tracked space so the touched floor sits on the game's floor.</summary>
        public void SetFloorOffset(float v)
        {
            if (!Vr) return;
            floorOffset = v;
            transform.position = new Vector3(transform.position.x, v, transform.position.z);
        }

        /// <summary>Lock in a measured standing eye height (on the corrected floor) and save both, for next time.</summary>
        public void SaveCalibration(float eye)
        {
            calibratedEye = eye;
            standingHeight = eye;
            PlayerPrefs.SetFloat(FloorKey, floorOffset);
            PlayerPrefs.SetFloat(EyeKey, eye);
            PlayerPrefs.Save();
            PlaceEpoch++; // the drill places you again, with the stance for your height (and wherever the floor touch took you)
            Debug.Log($"[Calib] set: floor {floorOffset * 100f:+0.0;-0.0} cm, eye {eye:0.000} m, height {FeetInches(BodyHeight)}");
        }

        /// <summary>Put back what was saved (a calibration cancelled half way).</summary>
        public void RestoreCalibration(float floor, float eye)
        {
            SetFloorOffset(floor);
            calibratedEye = eye;
            if (eye > 0f) standingHeight = eye;
            if (Vr) PlaceEpoch++;
        }

        public float SavedEye => calibratedEye;

        public static string FeetInches(float m)
        {
            int inches = Mathf.RoundToInt(m / 0.0254f);
            return $"{inches / 12}' {inches % 12}\"  ({m * 100f:0} cm)";
        }

        public void SetLeftHanded(bool on)
        {
            LeftHanded = on;
            Haptics.Swap = on;
            PlayerPrefs.SetInt(LeftyKey, on ? 1 : 0);
            PlayerPrefs.Save();
        }

        public void SetBatsLeft(bool on)
        {
            BatsLeft = on;
            PlayerPrefs.SetInt(BatsLeftKey, on ? 1 : 0);
            PlayerPrefs.Save();
        }

        /// <summary>Hide a hand's glove (the basketball covers the hands in flat mode, a held bat doesn't).</summary>
        public void ShowGloves(bool on) { foreach (var g in gloves) g.gameObject.SetActive(on); }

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

        InputAction Own(InputAction a) { owned.Add(a); a.Enable(); return a; }

        InputAction Button(string name, params string[] bindings)
        {
            var a = new InputAction(name, InputActionType.Button);
            foreach (var b in bindings) a.AddBinding(b);
            return Own(a);
        }

        InputAction Axis(string name, string binding) =>
            Own(new InputAction(name, InputActionType.Value, binding, expectedControlType: "Axis"));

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
            fire = Button("fire", "<Mouse>/leftButton");
            alt = Button("alt", "<Mouse>/rightButton");
            gripL = Axis("gripL", "<XRController>{LeftHand}/{Grip}");
            gripR = Axis("gripR", "<XRController>{RightHand}/{Grip}");
            trigL = Axis("trigL", "<XRController>{LeftHand}/{Trigger}");
            trigR = Axis("trigR", "<XRController>{RightHand}/{Trigger}");
            primL = Button("primL", "<XRController>{LeftHand}/{PrimaryButton}");
            primR = Button("primR", "<XRController>{RightHand}/{PrimaryButton}");
            secL = Button("secL", "<XRController>{LeftHand}/{SecondaryButton}");
            secR = Button("secR", "<XRController>{RightHand}/{SecondaryButton}");
            menuL = Button("menuL", "<XRController>{LeftHand}/{MenuButton}");
            keyMode = Button("mode", "<Keyboard>/m");
            keyUp = Button("menuUp", "<Keyboard>/w", "<Keyboard>/upArrow");
            keyDown = Button("menuDown", "<Keyboard>/s", "<Keyboard>/downArrow");
            keySelect = Button("menuSelect", "<Keyboard>/enter", "<Keyboard>/numpadEnter", "<Keyboard>/space");
            keyNet = Button("net", "<Keyboard>/tab");
            keyNetProfile = Button("netProfile", "<Keyboard>/n");
            keyAssist = Button("assist", "<Keyboard>/g", "<XRController>{RightHand}/{Primary2DAxisClick}");
            keyBack = Button("back", "<Keyboard>/backspace");
            keyEsc = Button("esc", "<Keyboard>/escape");
            for (int i = 0; i < 4; i++) keyNum[i] = Button("num" + i, "<Keyboard>/" + (i + 1), "<Keyboard>/numpad" + (i + 1));
        }

        void OnDestroy() { foreach (var a in owned) a.Dispose(); }

        // ---------------------------------------------------------------- input queries (for the drills)

        bool Captured => Cursor.lockState == CursorLockMode.Locked;
        float captureGrace;
        bool Live => !MenuOpen && !Calibrating;
        public bool FirePressed => Live && !Vr && Captured && Time.unscaledTime > captureGrace && fire.WasPressedThisFrame();
        public bool FireHeld => Live && !Vr && Captured && Time.unscaledTime > captureGrace && fire.IsPressed();
        public bool FireReleased => !Vr && Captured && fire.WasReleasedThisFrame();
        public bool AltPressed => Live && !Vr && Captured && alt.WasPressedThisFrame();
        public Vector2 MouseDelta => Live && !Vr && Captured ? look.ReadValue<Vector2>() : Vector2.zero;
        public float Grip(bool left) => Live ? (left ? gripL : gripR).ReadValue<float>() : 0f;
        public float Trigger(bool left) => Live ? (left ? trigL : trigR).ReadValue<float>() : 0f;
        /// <summary>Either a grip or a trigger on that hand: the "hold" gesture for a ball.</summary>
        public float Hold(bool left) => Mathf.Max(Grip(left), Trigger(left));
        public bool IsLeft(Transform hand) => hand == LeftHand;
        public int NumberPressed { get { if (!Live) return -1; for (int i = 0; i < 4; i++) if (keyNum[i].WasPressedThisFrame()) return i; return -1; } }
        /// <summary>M, or X/A on the off hand: switch between solo practice and the match with other players.</summary>
        public bool ModePressed => Live && (keyMode.WasPressedThisFrame() || (Vr && (LeftHanded ? primR : primL).WasPressedThisFrame()));
        /// <summary>Y, or Backspace: back to the lobby.</summary>
        public bool BackPressed => Live && (keyBack.WasPressedThisFrame() || (Vr && secL.WasPressedThisFrame()));
        /// <summary>A/X on the dominant hand, or 1-4: cycle the drill level.</summary>
        public bool LevelPressed => Live && Vr && (LeftHanded ? primL : primR).WasPressedThisFrame();
        public bool NetPanelPressed => Live && (keyNet.WasPressedThisFrame() || (Vr && secR.WasPressedThisFrame()));
        public bool NetProfilePressed => Live && keyNetProfile.WasPressedThisFrame();
        public bool AssistPressed => Live && keyAssist.WasPressedThisFrame();

        // ---------------------------------------------------------------- menu input (read even while the menu is open)

        /// <summary>Esc, or the menu button on the left controller: open or close the settings menu.</summary>
        public bool MenuPressed => keyEsc.WasPressedThisFrame() || (Vr && menuL.WasPressedThisFrame());
        public bool MenuUpPressed => keyUp.WasPressedThisFrame();
        public bool MenuDownPressed => keyDown.WasPressedThisFrame();
        public bool MenuSelectPressed => keySelect.WasPressedThisFrame() || (Vr && (primL.WasPressedThisFrame() || primR.WasPressedThisFrame()));
        public bool MouseClicked => !Vr && fire.WasPressedThisFrame();
        public Vector2 MousePosition => Mouse.current != null ? Mouse.current.position.ReadValue() : Vector2.zero;
        public Vector2 Stick(bool left) => (left ? move : turn).ReadValue<Vector2>();
        public float RawTrigger(bool left) => (left ? trigL : trigR).ReadValue<float>();

        /// <summary>Desktop: free the mouse for the menu, or take it back afterwards (without the click counting as a swing).</summary>
        public void ReleaseCursor(bool release)
        {
            if (Vr) return;
            Cursor.lockState = release ? CursorLockMode.None : CursorLockMode.Locked;
            Cursor.visible = release;
            if (!release) captureGrace = Time.unscaledTime + 0.25f;
        }

        // ---------------------------------------------------------------- hand motion

        /// <summary>Average hand velocity over the last `window` seconds (the standard way to read a VR throw).</summary>
        public Vector3 HandVelocity(Transform hand, float window = 0.06f)
        {
            var h = hand == LeftHand ? histL : histR;
            if (h.n < 2) return Vector3.zero;
            int newest = (h.head - 1 + HistLen) % HistLen;
            int oldest = newest;
            for (int i = 1; i < h.n; i++)
            {
                int k = (h.head - 1 - i + HistLen) % HistLen;
                oldest = k;
                if (h.t[newest] - h.t[k] >= window) break;
            }
            float dt = h.t[newest] - h.t[oldest];
            return dt > 1e-4f ? (h.p[newest] - h.p[oldest]) / dt : Vector3.zero;
        }

        /// <summary>Hand angular velocity (rad/s, world axis) over the last window: the wrist flick that puts backspin on a shot.</summary>
        public Vector3 HandAngularVelocity(Transform hand, float window = 0.06f)
        {
            var h = hand == LeftHand ? histL : histR;
            if (h.n < 2) return Vector3.zero;
            int newest = (h.head - 1 + HistLen) % HistLen;
            int oldest = newest;
            for (int i = 1; i < h.n; i++)
            {
                int k = (h.head - 1 - i + HistLen) % HistLen;
                oldest = k;
                if (h.t[newest] - h.t[k] >= window) break;
            }
            float dt = h.t[newest] - h.t[oldest];
            if (dt < 1e-4f) return Vector3.zero;
            var dq = h.r[newest] * Quaternion.Inverse(h.r[oldest]);
            dq.ToAngleAxis(out float ang, out var axis);
            if (ang > 180f) ang -= 360f;
            if (float.IsNaN(axis.x) || float.IsInfinity(axis.x)) return Vector3.zero;
            return axis * (ang * Mathf.Deg2Rad / dt);
        }

        void Record(Hist h, Transform t)
        {
            h.p[h.head] = t.position;
            h.r[h.head] = t.rotation;
            h.t[h.head] = Time.time;
            h.head = (h.head + 1) % HistLen;
            h.n = Mathf.Min(h.n + 1, HistLen);
        }

        public void ClearHistory() { histL.n = histR.n = 0; }

        // ---------------------------------------------------------------- placement

        /// <summary>Moves the rig so the player's head stands over pos, facing yawDeg.</summary>
        public void Teleport(Vector3 pos, float yawDeg, float pitchDeg = 0f)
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
                pitch = pitchDeg;
                transform.SetPositionAndRotation(Geo.Flat(pos), Quaternion.Euler(0, yaw, 0));
                Head.localRotation = Quaternion.Euler(pitch, 0, 0);
            }
            ClearHistory();
        }

        /// <summary>VR: slide the rig so your head is over pos, without turning you.</summary>
        public void HoldOver(Vector3 pos)
        {
            transform.position += Geo.Flat(pos - Head.position);
            ClearHistory();
        }

        /// <summary>Flat mode: point the camera (used by the batting drill, which fixes the view on the pitcher).</summary>
        public void SetView(float yawDeg, float pitchDeg)
        {
            if (Vr) return;
            yaw = yawDeg;
            pitch = pitchDeg;
        }

        public void SetFade(float a) => fade = a;

        // ---------------------------------------------------------------- update

        void Update()
        {
            float dt = Time.deltaTime;
            if (Vr)
            {
                if (!HeightCalibrated)
                {
                    float h = HeadHeight;
                    if (h > standingHeight || standingHeight == EyeHeight) standingHeight = Mathf.Max(1.0f, h);
                    else standingHeight = Mathf.Max(1.0f, standingHeight - dt * 0.005f);
                }
                // the first tracked head pose: now we know where in the room you stand
                bool tracked = Head.localPosition.sqrMagnitude > 0.01f;
                if (tracked && !headTracked) PlaceEpoch++;
                headTracked = tracked;
            }
            else FlatLook();

            if (!InputLocked && !MenuOpen && !Calibrating) Locomotion(dt);
            var c = ClampArea(Head.position);
            transform.position += Geo.Flat(c - Head.position);
        }

        void FlatLook()
        {
            // Esc opens the menu (Menu.cs), which frees the mouse; a click on the game takes it back
            if (!Captured && !MenuOpen && fire.WasPressedThisFrame())
            {
                Cursor.lockState = CursorLockMode.Locked;
                Cursor.visible = false;
                captureGrace = Time.unscaledTime + 0.2f; // the click that captures the mouse doesn't swing or shoot
            }
            if (Captured && !FlatCursorMode && !InputLocked)
            {
                var d = look.ReadValue<Vector2>() * 0.12f;
                yaw += d.x;
                pitch = Mathf.Clamp(pitch - d.y, -80f, 80f);
            }
            transform.rotation = Quaternion.Euler(0, yaw, 0);
        }

        void Locomotion(float dt)
        {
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
            if (MoveLocked) return;
            var f = Geo.Flat(Head.forward).normalized;
            var r = Geo.Flat(Head.right).normalized;
            var mv = move.ReadValue<Vector2>();
            var wish = Vector3.ClampMagnitude(f * mv.y + r * mv.x, 1f);
            float speed = Vr ? 2.0f : 3.6f;
            transform.position += wish * speed * dt;
            if (!Vr && wish.sqrMagnitude > 0.01f)
            {
                bobPhase += dt * speed * 2.4f;
                if (Mathf.Floor(bobPhase / Mathf.PI) != Mathf.Floor(lastStepPhase / Mathf.PI)) Sfx.Step(transform.position, 0.25f);
                lastStepPhase = bobPhase;
            }
        }

        void LateUpdate()
        {
            if (!Vr)
            {
                float moving = MoveLocked || InputLocked || MenuOpen ? 0f : Mathf.Clamp01(move.ReadValue<Vector2>().magnitude);
                float bobY = Mathf.Sin(bobPhase * 2f) * 0.016f * moving, bobX = Mathf.Cos(bobPhase) * 0.01f * moving;
                float shake = Fx.Trauma * Fx.Trauma;
                float t = Time.unscaledTime;
                float sx = (Mathf.PerlinNoise(t * 12f, 0.1f) - 0.5f) * 2f * shake * 1.5f;
                float sy = (Mathf.PerlinNoise(0.3f, t * 12f) - 0.5f) * 2f * shake * 1.5f;
                Head.localPosition = new Vector3(bobX, EyeHeight + bobY, 0);
                Head.localRotation = Quaternion.Euler(pitch + sx, sy, 0);

                // hands: the drill places them, otherwise a relaxed ready position
                if (FlatPose != null) FlatPose();
                else
                {
                    RightHand.localPosition = new Vector3(0.2f, -0.42f, 0.35f);
                    RightHand.localRotation = Quaternion.Euler(-20, 0, 0);
                    LeftHand.localPosition = new Vector3(-0.2f, -0.42f, 0.35f);
                    LeftHand.localRotation = Quaternion.Euler(-20, 0, 0);
                }
                for (int i = 0; i < 2; i++)
                {
                    float sg = i == 0 ? -1f : 1f;
                    var shoulder = Head.TransformPoint(new Vector3(sg * 0.19f, -0.3f, -0.05f));
                    var pole = Head.TransformDirection(new Vector3(sg * 0.7f, -1f, -0.2f));
                    var hand = i == 0 ? LeftHand : RightHand;
                    Geo.TwoBone(armUpper[i], armFore[i], shoulder, hand.position - hand.forward * 0.05f, pole, 0.3f, 0.28f);
                }
            }
            Record(histL, LeftHand);
            Record(histR, RightHand);
            fadeMat.color = new Color(0f, 0f, 0f, fade);
        }
    }
}
