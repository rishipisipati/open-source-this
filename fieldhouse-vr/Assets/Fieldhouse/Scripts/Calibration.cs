using UnityEngine;

namespace Fieldhouse
{
    /// <summary>
    /// Fits the game to your body, in about ten seconds (VR):
    ///  1. Floor: touch the floor with either controller and pull its trigger. The game takes the lowest point that
    ///     controller reached, and raises or lowers the whole tracked space so that point is the game's floor. Quest's
    ///     own floor is often a few centimetres off, and every centimetre it is off makes you that much shorter or
    ///     taller in the game, and the ball that much higher or lower relative to your real swing. A/X keeps Quest's floor.
    ///  2. Height: stand tall, look ahead, pull a trigger. Your eye height on the corrected floor becomes your height.
    ///  3. Check: your height in feet/inches and cm. If it's off from what you know, the stick moves the floor 1 cm at a time
    ///     (that is the only thing that can be off), then trigger or A/X to save.
    /// Saved for next time. It runs once on first launch and from the menu ("Height") after that.
    /// The strike zone, the tee, where you stand in the box and the coach's card all follow the saved height.
    /// </summary>
    public class Calibration : MonoBehaviour
    {
        enum Step { Off, Floor, Stand, Check }

        /// <summary>The tracked controller point (OpenXR grip pose) sits about this far above the floor when the controller is pressed flat on it.</summary>
        const float ControllerClearance = 0.04f;
        /// <summary>Corrections beyond this mean the touch didn't happen (or Quest's floor is badly wrong: redo it in Quest).</summary>
        const float MaxCorrection = 0.3f;
        const float Width = 1.45f, LineH = 0.075f;
        const int Rows = 7;
        static readonly Color Text = new Color(0.92f, 0.93f, 0.95f), Dim = new Color(0.55f, 0.58f, 0.62f), Accent = new Color(1f, 0.8f, 0.35f),
            Good = new Color(0.55f, 0.95f, 0.6f), Warn = new Color(1f, 0.55f, 0.4f);

        Game game;
        Player player;
        Panel panel;
        Step step;
        readonly float[] low = new float[2], prevTrig = new float[2];
        float peakEye, eye, stepT, savedFloor, savedEye;
        string warn;
        bool stickArmed = true;

        public bool Active => step != Step.Off;

        public void Init(Game g)
        {
            game = g;
            player = g.Player;
            panel = new Panel(transform, Vector3.zero, Vector3.zero, Width, Rows, LineH, new Color(0.02f, 0.03f, 0.07f, 0.97f), Accent, false);
            foreach (var r in panel.root.GetComponentsInChildren<Renderer>(true)) r.sortingOrder += 20;
            panel.Show(false);
        }

        public void Begin()
        {
            if (Active) return;
            savedFloor = player.FloorOffset;
            savedEye = player.SavedEye;
            player.Calibrating = true;
            player.MenuOpen = true; // the drills pause as they do for the menu (the machine waits, banners step aside)
            Go(Step.Floor);
            panel.Show(true);
            Debug.Log("[Calib] started");
        }

        void Go(Step s)
        {
            step = s;
            stepT = 0f;
            warn = null;
            for (int i = 0; i < 2; i++) { low[i] = 9f; prevTrig[i] = 1f; } // a trigger already held doesn't count
            peakEye = 0f;
            Place();
            Sfx.Ding(s == Step.Floor ? 1.2f : 1.35f);
        }

        void Place()
        {
            // in front of you, a little below eye level, level with the floor
            var f = Geo.Flat(player.Head.forward).normalized;
            if (f.sqrMagnitude < 0.01f) f = Vector3.forward;
            float h = LineH * (Rows + 2.2f);
            var at = player.HeadPos + f * 1.15f + Vector3.up * (h * 0.5f - 0.1f);
            if (!player.Vr) { var cam = player.Head; at = cam.position + cam.forward * 0.95f + cam.up * (h * 0.5f - LineH * 0.9f); }
            panel.root.SetPositionAndRotation(at, player.Vr ? Quaternion.LookRotation(f) : player.Head.rotation);
        }

        /// <summary>The frame it closed: the menu button that cancelled it mustn't also open the menu.</summary>
        public int EndedFrame { get; private set; } = -1;

        /// <summary>Dev (-shots -calib): step through on desktop for screenshots. Never saves.</summary>
        public void DevAdvance()
        {
            if (step == Step.Floor) Go(Step.Stand);
            else if (step == Step.Stand) { eye = player.HeadHeight; Go(Step.Check); }
            else if (step == Step.Check) Finish(false);
        }

        void Finish(bool save)
        {
            EndedFrame = Time.frameCount;
            if (save && !player.Vr) save = false; // desktop has nothing to measure: never overwrite a VR calibration from it
            if (save)
            {
                player.SaveCalibration(eye);
                game.Hud.Hint($"Height set: {Player.FeetInches(eye + Player.EyeToCrown)}. The zone, the tee and your stance fit you now.", 4f);
                Sfx.Ding(1.6f);
            }
            else
            {
                player.RestoreCalibration(savedFloor, savedEye);
                Debug.Log("[Calib] cancelled");
                Sfx.Ding(0.9f);
            }
            step = Step.Off;
            panel.Show(false);
            player.Calibrating = false;
            player.MenuOpen = false;
            player.ClearHistory();
        }

        /// <summary>A trigger crossing 0.6 this frame on that hand.</summary>
        bool TriggerClick(int i)
        {
            float t = player.RawTrigger(i == 0);
            bool c = t > 0.6f && prevTrig[i] <= 0.6f;
            prevTrig[i] = t;
            return c;
        }

        void Update()
        {
            if (!Active) return;
            float dt = Time.unscaledDeltaTime;
            stepT += dt;
            if (player.MenuPressed) { Finish(false); return; }
            bool select = player.MenuSelectPressed; // A/X, or Enter on desktop
            if (!player.Vr && player.MouseClicked) select = true;

            switch (step)
            {
                case Step.Floor: FloorStep(dt, select); break;
                case Step.Stand: StandStep(dt, select); break;
                case Step.Check: CheckStep(select); break;
            }
        }

        void FloorStep(float dt, bool select)
        {
            // each hand's lowest point, forgetting slowly (5 cm/s), so a touch a moment before the trigger still counts
            for (int i = 0; i < 2; i++)
            {
                var hand = i == 0 ? player.LeftHand : player.RightHand;
                float y = player.Vr ? hand.localPosition.y : 1.0f;
                low[i] = Mathf.Min(low[i] + dt * 0.05f, y);
            }
            int lowHand = low[0] < low[1] ? 0 : 1;
            float above = low[lowHand] - ControllerClearance; // above Quest's floor

            if (select && stepT > 0.3f) { player.SetFloorOffset(0f); Debug.Log("[Calib] floor: kept Quest's floor"); Go(Step.Stand); return; }
            for (int i = 0; i < 2; i++)
            {
                if (!TriggerClick(i) || stepT < 0.3f) continue;
                float a = low[i] - ControllerClearance;
                if (a > 0.35f) { warn = "Put the controller on the floor first, then pull its trigger."; Haptics.Pulse(i == 0, 0.3f, 0.05f); continue; }
                if (Mathf.Abs(a) > MaxCorrection) { warn = $"That's {a * 100f:0} cm from Quest's floor: too far. Redo the floor in Quest's settings."; continue; }
                player.SetFloorOffset(-a);
                Haptics.Pulse(i == 0, 0.6f, 0.06f);
                Debug.Log($"[Calib] floor: touched {a * 100f:+0.0;-0.0} cm from Quest's floor, correcting by {-a * 100f:+0.0;-0.0} cm");
                Go(Step.Stand);
                return;
            }

            panel.Set("FIT TO YOU  1/2  FLOOR");
            panel.Line(0, "Touch the floor with either controller,", Text);
            panel.Line(1, "then pull that controller's trigger.", Text);
            panel.Line(2, "", Text);
            panel.Line(3, player.Vr
                ? (above < 0.6f ? $"Lowest controller: {above * 100f:0} cm above Quest's floor" : "Lowest controller: reach down to the floor")
                : "Desktop: no controllers. Enter skips.", above < 0.06f && above > -0.06f ? Good : Dim);
            panel.Line(4, warn ?? "", Warn);
            panel.Line(5, "A / X: keep Quest's floor and skip", Dim);
            panel.Line(6, "Menu button: cancel", Dim);
        }

        void StandStep(float dt, bool select)
        {
            // the tallest eye height in the last moment (forgets 3 cm/s): a slight dip as you pull the trigger doesn't count
            peakEye = Mathf.Max(peakEye - dt * 0.03f, player.HeadHeight);
            bool click = select && stepT > 0.3f;
            for (int i = 0; i < 2; i++) if (TriggerClick(i) && stepT > 0.4f) click = true;
            if (click)
            {
                if (peakEye < 1.0f || peakEye > 2.2f) warn = $"Eye height {peakEye:0.00} m doesn't look like standing. Stand tall and try again.";
                else
                {
                    eye = peakEye;
                    Debug.Log($"[Calib] stand: eye {eye:0.000} m, height {Player.FeetInches(eye + Player.EyeToCrown)}");
                    Go(Step.Check);
                    return;
                }
            }

            panel.Set("FIT TO YOU  2/2  HEIGHT");
            panel.Line(0, "Stand tall, feet flat, and look straight ahead.", Text);
            panel.Line(1, "Then pull a trigger.", Text);
            panel.Line(2, "", Text);
            panel.Line(3, $"Reading:  {Player.FeetInches(peakEye + Player.EyeToCrown)}", Accent);
            panel.Line(4, warn ?? "", Warn);
            panel.Line(5, "", Dim);
            panel.Line(6, "Menu button: cancel", Dim);
        }

        void CheckStep(bool select)
        {
            // the stick nudges the floor 1 cm a step: your eye height on it moves with it
            float y = player.Vr ? player.Stick(true).y + player.Stick(false).y : 0f;
            if (!player.Vr) { if (player.MenuUpPressed) y = 1f; else if (player.MenuDownPressed) y = -1f; }
            if ((stickArmed || !player.Vr) && Mathf.Abs(y) > 0.7f)
            {
                float d = Mathf.Sign(y) * 0.01f;
                if (Mathf.Abs(player.FloorOffset + d) <= MaxCorrection)
                {
                    player.SetFloorOffset(player.FloorOffset + d);
                    eye += d;
                    Haptics.Pulse(y > 0, 0.2f, 0.02f);
                    Sfx.Ding(y > 0 ? 1.45f : 1.3f);
                }
                stickArmed = false;
            }
            else if (Mathf.Abs(y) < 0.3f) stickArmed = true;

            bool click = select && stepT > 0.3f;
            for (int i = 0; i < 2; i++) if (TriggerClick(i) && stepT > 0.4f) click = true;
            if (click) { Finish(true); return; }

            panel.Set("FIT TO YOU  CHECK");
            panel.Line(0, "You are:", Text);
            panel.Line(1, "   " + Player.FeetInches(eye + Player.EyeToCrown), Good);
            panel.Line(2, $"Floor fix {player.FloorOffset * 100f:+0;-0;0} cm    eye height {eye:0.00} m", Dim);
            panel.Line(3, "Not right? Stick up / down: 1 cm taller / shorter", Text);
            panel.Line(4, "(it moves the floor: the one thing that can be off)", Dim);
            panel.Line(5, "Trigger or A / X: save", Accent);
            panel.Line(6, "Menu button: cancel", Dim);
        }
    }
}
