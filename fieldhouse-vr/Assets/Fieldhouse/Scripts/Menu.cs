using System.Collections.Generic;
using UnityEngine;

namespace Fieldhouse
{
    /// <summary>
    /// The settings menu: Esc on desktop, the menu button (left controller) in VR. A panel opens in front of you.
    /// VR: point a controller at a row (a laser shows where) and pull its trigger; or flick a stick up/down and press A/X.
    /// Desktop: click a row, or W/S (arrows) and Enter. Drill input pauses while it's open; the session keeps running.
    /// </summary>
    public class Menu : MonoBehaviour
    {
        class Item
        {
            public System.Func<string> label;
            public System.Action activate;
            public System.Func<bool> enabled = () => true;
        }

        const float Width = 0.92f, LineH = 0.075f;
        static readonly Color Text = new Color(0.92f, 0.93f, 0.95f), Dim = new Color(0.5f, 0.52f, 0.56f), Accent = new Color(1f, 0.8f, 0.35f);

        Game game;
        Player player;
        Panel panel;
        Transform highlight;
        readonly List<Item> items = new List<Item>();
        readonly LineRenderer[] lasers = new LineRenderer[2];
        readonly float[] prevTrig = new float[2];
        int selected;
        bool stickArmed = true;

        public bool Open => player != null && player.MenuOpen;

        public void Init(Game g)
        {
            game = g;
            player = g.Player;
            items.Add(new Item { label = () => "Bats            " + Choice(player.BatsLeft, "Left", "Right"), activate = () => SetBats(!player.BatsLeft) });
            items.Add(new Item { label = () => "Shoots          " + Choice(player.LeftHanded, "Left", "Right"), activate = () => SetShoots(!player.LeftHanded) });
            items.Add(new Item
            {
                label = () => "Height          " + (!player.Vr ? "VR only" : player.HeightCalibrated ? Player.FeetInches(player.BodyHeight) + "  - redo" : "not set  - fit to you"),
                activate = () => { Close(); g.Calib.Begin(); },
                enabled = () => player.Vr,
            });
            items.Add(new Item { label = () => "Network panel   " + (g.Hud.NetShown ? "On" : "Off"), activate = () => g.Hud.ToggleNet() });
            // switch drills from where you stand: nobody has to walk to a pad
            items.Add(new Item { label = () => "Go to batting", activate = () => { Close(); g.Go(1); }, enabled = () => g.VenueIndex != 1 });
            items.Add(new Item { label = () => "Go to shooting", activate = () => { Close(); g.Go(2); }, enabled = () => g.VenueIndex != 2 });
            items.Add(new Item { label = () => "Go to lobby", activate = () => { Close(); g.Go(0); }, enabled = () => g.VenueIndex != 0 });
            items.Add(new Item { label = () => "Resume", activate = Close });

            panel = new Panel(transform, Vector3.zero, Vector3.zero, Width, items.Count + 1, LineH, new Color(0.02f, 0.03f, 0.07f, 0.97f), Accent, false);
            var hm = Mat.Unlit(new Color(1f, 0.8f, 0.35f, 0.22f));
            highlight = Build.Prim(PrimitiveType.Quad, panel.root, Vector3.zero, new Vector3(Width * 0.96f, LineH * 0.98f, 1), hm, default, false).transform;
            highlight.GetComponent<Renderer>().sortingOrder = 2;
            // draw above the HUD banners and hints (their text ignores depth too)
            foreach (var r in panel.root.GetComponentsInChildren<Renderer>(true)) r.sortingOrder += 20;
            if (player.Vr)
                for (int i = 0; i < 2; i++)
                {
                    var lr = new GameObject("Laser").AddComponent<LineRenderer>();
                    lr.transform.SetParent(transform, false);
                    lr.sharedMaterial = Mat.Unlit(new Color(1f, 0.85f, 0.5f, 0.8f));
                    lr.widthMultiplier = 0.004f;
                    lr.positionCount = 2;
                    lr.enabled = false;
                    lasers[i] = lr;
                }
            panel.Show(false);
        }

        static string Choice(bool left, string a, string b) => left ? $"[{a}]  {b} " : $" {a}  [{b}]";

        void SetBats(bool left)
        {
            player.SetBatsLeft(left);
            game.Hud.Hint(left ? "Batting left-handed: you stand on the first-base side." : "Batting right-handed: you stand on the third-base side.", 2.5f);
        }

        void SetShoots(bool left)
        {
            player.SetLeftHanded(left);
            game.Hud.Hint(left ? "Shooting left-handed." : "Shooting right-handed.", 2.5f);
        }

        public void Toggle() { if (Open) Close(); else Show(); }

        public void Show()
        {
            player.MenuOpen = true;
            selected = items.Count - 1;
            float h = LineH * (items.Count + 1 + 2.2f);
            if (player.Vr)
            {
                // level, in front of you just below eye height
                var f = Geo.Flat(player.Head.forward).normalized;
                if (f.sqrMagnitude < 0.01f) f = Vector3.forward;
                panel.root.SetPositionAndRotation(player.HeadPos + f * 1.1f + Vector3.up * (h * 0.5f - 0.12f), Quaternion.LookRotation(f));
            }
            else
            {
                // centred on the screen, square to the camera, whatever angle you're looking at
                var cam = player.Head;
                panel.root.SetPositionAndRotation(cam.position + cam.forward * 0.9f + cam.up * (h * 0.5f - LineH * 0.9f), cam.rotation);
            }
            panel.Show(true);
            player.ReleaseCursor(true);
            for (int i = 0; i < 2; i++) prevTrig[i] = 1f; // a trigger already held doesn't click
            Sfx.Ding(1.2f);
            Refresh();
        }

        public void Close()
        {
            player.MenuOpen = false;
            panel.Show(false);
            foreach (var l in lasers) if (l != null) l.enabled = false;
            player.ReleaseCursor(false);
            Sfx.Ding(0.9f);
        }

        void Update()
        {
            if (player == null) return;
            if (player.Calibrating || game.Calib.EndedFrame == Time.frameCount) return; // the calibration owns the controls
            if (player.MenuPressed) { Toggle(); return; }
            if (!Open) return;

            // keyboard and stick
            if (player.MenuUpPressed) Move(-1);
            if (player.MenuDownPressed) Move(1);
            if (player.Vr)
            {
                float y = player.Stick(true).y + player.Stick(false).y;
                if (stickArmed && Mathf.Abs(y) > 0.7f) { Move(y > 0 ? -1 : 1); stickArmed = false; }
                else if (Mathf.Abs(y) < 0.3f) stickArmed = true;
            }
            if (player.MenuSelectPressed) { Activate(selected); return; }

            if (player.Vr)
            {
                // a laser from each controller; whichever points at a row selects it, its trigger clicks
                for (int i = 0; i < 2; i++)
                {
                    bool left = i == 0;
                    var hand = left ? player.LeftHand : player.RightHand;
                    var ray = new Ray(hand.position, hand.forward);
                    int row = RowAt(ray, out var hit);
                    var lr = lasers[i];
                    lr.enabled = true;
                    lr.SetPosition(0, ray.origin);
                    lr.SetPosition(1, row >= -1 ? hit : ray.origin + ray.direction * 0.4f);
                    float trig = player.RawTrigger(left);
                    bool click = trig > 0.6f && prevTrig[i] <= 0.6f;
                    prevTrig[i] = trig;
                    if (row >= 0)
                    {
                        if (row != selected) { selected = row; Haptics.Pulse(left, 0.2f, 0.02f); }
                        if (click) { Activate(row); return; }
                    }
                }
            }
            else
            {
                var cam = player.Cam;
                int row = RowAt(cam.ScreenPointToRay(player.MousePosition), out _);
                if (row >= 0) selected = row;
                if (player.MouseClicked && row >= 0) { Activate(row); return; }
            }
            Refresh();
        }

        /// <summary>Which row a ray hits: -2 misses the panel, -1 hits the panel but no row.</summary>
        int RowAt(Ray ray, out Vector3 hit)
        {
            hit = default;
            var t = panel.root;
            var plane = new Plane(-t.forward, t.position);
            if (!plane.Raycast(ray, out float dist) || dist > 4f) return -2;
            hit = ray.GetPoint(dist);
            var local = t.InverseTransformPoint(hit);
            float h = LineH * (items.Count + 1 + 2.2f);
            if (Mathf.Abs(local.x) > Width / 2f || local.y > LineH * 0.9f || local.y < LineH * 0.9f - h) return -2;
            int row = Mathf.RoundToInt(-local.y / LineH - 1.35f) - 1;
            return row >= 0 && row < items.Count && items[row].enabled() ? row : -1;
        }

        /// <summary>Dev (-shots -menu): press a row as if clicked.</summary>
        public void DevPress(int row) => Activate(row);

        void Move(int dir)
        {
            for (int k = 0; k < items.Count; k++)
            {
                selected = (selected + dir + items.Count) % items.Count;
                if (items[selected].enabled()) break;
            }
            Refresh();
        }

        void Activate(int i)
        {
            if (i < 0 || i >= items.Count || !items[i].enabled()) return;
            selected = i;
            items[i].activate();
            if (player.Vr) Haptics.Pulse(true, 0.5f, 0.04f);
            Sfx.Ding(1.5f);
            if (Open) Refresh();
        }

        void Refresh()
        {
            panel.Set("MENU");
            panel.Line(0, player.Vr ? "Point + trigger, or stick + A/X." : "Click a row, or W/S + Enter.", Dim);
            for (int i = 0; i < items.Count; i++)
            {
                bool on = items[i].enabled();
                panel.Line(i + 1, (i == selected ? "> " : "  ") + items[i].label(), !on ? Dim : i == selected ? Accent : Text);
            }
            highlight.gameObject.SetActive(items[selected].enabled());
            highlight.localPosition = new Vector3(0, -LineH * (1.35f + selected + 1), 0.005f);
        }
    }
}
