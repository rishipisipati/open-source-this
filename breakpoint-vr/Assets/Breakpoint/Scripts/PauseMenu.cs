using System.Collections;
using System.Collections.Generic;
using UnityEngine;
using UnityEngine.InputSystem;

namespace Breakpoint
{
    /// <summary>
    /// The in-game menu, so the game can be paused, set up and quit from inside the headset (no need for the
    /// headset's own system bar). Open/close: the left controller's menu button, or B / Y; Esc on the desktop.
    /// Move with either thumbstick (or W/S, arrows); choose with a trigger or A / X (or Enter, Space, a click).
    /// The game is frozen while it is open.
    /// </summary>
    public class PauseMenu : MonoBehaviour
    {
        enum Item { Resume, Hand, Leave, ClearTimes, Quit }

        Player player;
        Transform root;
        readonly List<TextMesh> rows = new List<TextMesh>();
        readonly List<Item> items = new List<Item>();
        TextMesh title, footer;
        InputAction nav, select;
        int sel;
        bool open, navArmed = true, confirmClear, confirmQuit;
        float openedAt;

        static readonly Color Normal = new Color(0.82f, 0.8f, 0.76f);
        static readonly Color Chosen = new Color(1f, 0.82f, 0.45f);

        public void Init(Player p)
        {
            player = p;
            root = Build.Empty("PauseMenu", null, Vector3.zero);
            DontDestroyOnLoad(root.gameObject);
            Build.Prim(PrimitiveType.Quad, root, new Vector3(0, -0.06f, 0.02f), new Vector3(0.78f, 0.64f, 1f), Mat.Unlit(new Color(0.03f, 0.03f, 0.035f, 0.88f)), default, false);
            Build.Prim(PrimitiveType.Quad, root, new Vector3(0, 0.155f, 0.015f), new Vector3(0.6f, 0.003f, 1f), Mat.Unlit(new Color(0.75f, 0.6f, 0.35f, 0.8f)), default, false);
            title = Build.Text(root, Build.Spaced("PAUSED"), new Vector3(0, 0.2f, 0), 0.055f, new Color(1f, 0.86f, 0.58f));
            for (int i = 0; i < 5; i++) rows.Add(Build.Text(root, "", new Vector3(0, 0.09f - i * 0.075f, 0), 0.04f, Normal));
            footer = Build.Text(root, "", new Vector3(0, -0.33f, 0), 0.022f, new Color(0.6f, 0.58f, 0.55f));
            root.gameObject.SetActive(false);

            nav = new InputAction("menuNav", InputActionType.Value, expectedControlType: "Vector2");
            nav.AddBinding("<XRController>{LeftHand}/{Primary2DAxis}");
            nav.AddBinding("<XRController>{RightHand}/{Primary2DAxis}");
            nav.AddCompositeBinding("2DVector").With("Up", "<Keyboard>/w").With("Down", "<Keyboard>/s").With("Left", "<Keyboard>/a").With("Right", "<Keyboard>/d");
            nav.AddCompositeBinding("2DVector").With("Up", "<Keyboard>/upArrow").With("Down", "<Keyboard>/downArrow").With("Left", "<Keyboard>/leftArrow").With("Right", "<Keyboard>/rightArrow");
            nav.Enable();
            select = new InputAction("menuSelect", InputActionType.Button);
            foreach (var b in new[] { "<XRController>/{TriggerButton}", "<XRController>/{PrimaryButton}", "<Keyboard>/enter", "<Keyboard>/space", "<Mouse>/leftButton" })
                select.AddBinding(b);
            select.Enable();
        }

        void OnDestroy()
        {
            nav?.Dispose();
            select?.Dispose();
        }

        void Update()
        {
            if (player == null) return;
            if (!open)
            {
                if (player.MenuPressed && Game.I.CanPause) Open();
                return;
            }
            if (player.MenuPressed && Time.unscaledTime > openedAt + 0.1f) { Close(); return; }

            float y = nav.ReadValue<Vector2>().y;
            if (navArmed && Mathf.Abs(y) > 0.6f)
            {
                sel = (sel + (y < 0f ? 1 : -1) + items.Count) % items.Count;
                navArmed = false;
                confirmClear = confirmQuit = false;
                Haptics.Pulse(true, 0.15f, 0.02f);
                Haptics.Pulse(false, 0.15f, 0.02f);
                Refresh();
            }
            else if (Mathf.Abs(y) < 0.3f) navArmed = true;

            if (select.WasPressedThisFrame() && Time.unscaledTime > openedAt + 0.15f) Choose(items[sel]);
        }

        /// <summary>Dev screenshots: open the menu as if the button were pressed.</summary>
        public void Show() { if (!open) Open(); }

        void Open()
        {
            open = true;
            openedAt = Time.unscaledTime;
            confirmClear = confirmQuit = false;
            items.Clear();
            items.Add(Item.Resume);
            if (player.Vr) items.Add(Item.Hand);
            if (Game.I.InArena) items.Add(Item.Leave);
            items.Add(Item.ClearTimes);
            items.Add(Item.Quit);
            sel = 0;

            // VR: hang the panel in front of the player at chest height; desktop: fixed in front of the camera
            var head = player.Head;
            if (player.Vr)
            {
                var f = Geo.Flat(head.forward).normalized;
                if (f.sqrMagnitude < 0.01f) f = Vector3.forward;
                root.SetParent(null, false);
                root.SetPositionAndRotation(head.position + f * 0.8f + Vector3.down * 0.12f, Quaternion.LookRotation(f));
            }
            else
            {
                root.SetParent(head, false);
                root.localPosition = new Vector3(0, 0, 0.9f);
                root.localRotation = Quaternion.identity;
            }
            footer.text = player.Vr ? "thumbstick to move  |  trigger or A / X to choose  |  menu button to resume"
                                    : "W / S to move  |  Enter or click to choose  |  Esc to resume";
            root.gameObject.SetActive(true);
            Refresh();

            player.MenuOpen = true;
            Game.Paused = true;
            Time.timeScale = 0f;
            AudioListener.pause = true;
        }

        void Close()
        {
            open = false;
            root.gameObject.SetActive(false);
            Game.Paused = false;
            Time.timeScale = 1f;
            AudioListener.pause = false;
            StartCoroutine(Unlock());
        }

        // Release the player a frame later, so the button that closed the menu doesn't also dash or drink.
        IEnumerator Unlock()
        {
            yield return null;
            if (!open) player.MenuOpen = false;
        }

        void Choose(Item it)
        {
            switch (it)
            {
                case Item.Resume:
                    Close();
                    break;
                case Item.Hand:
                    player.SetLeftHanded(!player.LeftHanded);
                    Haptics.Pulse(true, 0.5f, 0.08f);
                    Refresh();
                    break;
                case Item.Leave:
                    Close();
                    Game.I.LeaveFight();
                    break;
                case Item.ClearTimes:
                    if (!confirmClear) { confirmClear = true; Refresh(); break; }
                    Game.I.ClearBestTimes();
                    confirmClear = false;
                    Refresh();
                    rows[sel].text = "Best times cleared";
                    break;
                case Item.Quit:
                    if (!confirmQuit) { confirmQuit = true; Refresh(); break; }
                    Application.Quit();
#if UNITY_EDITOR
                    UnityEditor.EditorApplication.isPlaying = false;
#endif
                    break;
            }
        }

        void Refresh()
        {
            for (int i = 0; i < rows.Count; i++)
            {
                bool on = i < items.Count;
                rows[i].gameObject.SetActive(on);
                if (!on) continue;
                string label = Label(items[i]);
                rows[i].text = i == sel ? "›   " + label + "   ‹" : label;
                rows[i].color = i == sel ? Chosen : Normal;
            }
        }

        string Label(Item it)
        {
            switch (it)
            {
                case Item.Resume: return "Resume";
                case Item.Hand: return "Sword hand:   " + (player.LeftHanded ? "Left" : "Right");
                case Item.Leave: return "Leave this fight";
                case Item.ClearTimes: return confirmClear ? "Clear all best times?   Choose again" : "Clear best times";
                case Item.Quit: return confirmQuit ? "Quit the game?   Choose again" : "Quit game";
            }
            return "";
        }
    }
}
