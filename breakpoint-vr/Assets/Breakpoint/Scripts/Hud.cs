using UnityEngine;

namespace Breakpoint
{
    /// <summary>
    /// A bar built from quads: a thin frame, a dark track (the part that's gone), and a bright fill (what's left).
    /// Health bars drain from the right; centered bars grow from the middle (posture). The quads are see-through and
    /// nearly touching, so each gets a fixed draw order; sorting them by distance made them flicker in the headset.
    /// </summary>
    public class Bar
    {
        readonly Transform fill, root;
        readonly Material fillMat;
        readonly float width;
        readonly bool centered;
        float value = 1f;

        public Bar(Transform parent, Vector3 pos, float width, float height, Color color, bool centered, bool frame = true)
        {
            this.width = width;
            this.centered = centered;
            root = Build.Empty("Bar", parent, pos);
            if (frame)
            {
                Layer(Build.Prim(PrimitiveType.Quad, root, new Vector3(0, 0, 0.002f), new Vector3(width + height * 0.4f, height * 1.6f, 1), Mat.Unlit(new Color(0.75f, 0.68f, 0.5f, 0.6f)), default, false), 10);
                Layer(Build.Prim(PrimitiveType.Quad, root, new Vector3(0, 0, 0.001f), new Vector3(width, height, 1), Mat.Unlit(new Color(0.04f, 0.035f, 0.035f, 0.95f)), default, false), 11);
            }
            fillMat = Mat.Unlit(color);
            fill = Layer(Build.Prim(PrimitiveType.Quad, root, Vector3.zero, new Vector3(width, height, 1), fillMat, default, false), 12).transform;
        }

        static GameObject Layer(GameObject g, int order)
        {
            g.GetComponent<Renderer>().sortingOrder = order;
            return g;
        }

        public void Set(float v)
        {
            v = Mathf.Clamp01(v);
            if (Mathf.Approximately(v, value)) return;
            value = v;
            Place(fill, value);
        }

        public void Tick(float dt) { }

        void Place(Transform t, float v)
        {
            var s = t.localScale;
            s.x = Mathf.Max(0.0001f, width * v);
            t.localScale = s;
            var p = t.localPosition;
            p.x = centered ? 0f : -width * (1f - v) * 0.5f;
            t.localPosition = p;
        }

        public void SetColor(Color c) => fillMat.color = c;
        public void Show(bool on) => root.gameObject.SetActive(on);
    }

    /// <summary>
    /// VR: player bars live on the left wrist (glance to read), boss bars float above the boss.
    /// Flat: souls-style layout. Player vitals top-left, posture bars centered, boss name and health along the bottom.
    /// Banners are head-locked with a dark band behind them in both modes.
    /// </summary>
    public class Hud : MonoBehaviour
    {
        Player player;
        Boss boss;
        Transform playerPanel, bossPanel, bossPosturePanel, msgRoot, slash, deflectRing;
        Bar hpBar, postureBar, bossHp, bossPosture;
        TextMesh flaskText, bossName, bossLives, big, sub, hint;
        Material bandMat, slashMat, ringMat, crossMat;
        Transform crossGuide;
        float bigUntil, bigStart, hintUntil, slashT = 9f, ringT = 9f, crossT = 9f;
        int glances;
        Transform band;

        public static readonly Color HpColor = new Color(0.95f, 0.1f, 0.07f);
        static readonly Color PostureColor = new Color(1f, 0.62f, 0.18f);

        public void Init(Player p)
        {
            player = p;
            var cam = p.Head;
            const float D = 0.8f; // flat HUD plane distance

            if (p.Vr)
            {
                playerPanel = Build.Empty("WristHud", p.GourdHand, new Vector3(0, 0.07f, -0.06f));
                playerPanel.localScale = Vector3.one * 0.5f;
                bossPanel = Build.Empty("BossHud", null, Vector3.zero);
                bossPanel.localScale = Vector3.one * 1.6f;
                bossPosturePanel = bossPanel;
            }
            else
            {
                playerPanel = Build.Empty("PlayerHud", cam, new Vector3(-0.56f, 0.36f, D));
                bossPanel = Build.Empty("BossHud", cam, new Vector3(0, -0.36f, D));
                bossPosturePanel = Build.Empty("BossPosture", cam, new Vector3(0, 0.37f, D));
                Build.Prim(PrimitiveType.Quad, cam, new Vector3(0, 0, D), Vector3.one * 0.006f, Mat.Unlit(new Color(1, 1, 1, 0.45f)), default, false);
            }

            if (p.Vr)
            {
                hpBar = new Bar(playerPanel, new Vector3(0, 0.03f, 0), 0.3f, 0.018f, HpColor, false);
                postureBar = new Bar(playerPanel, new Vector3(0, 0f, 0), 0.24f, 0.012f, PostureColor, true);
                flaskText = Build.Text(playerPanel, "", new Vector3(0.17f, 0.03f, 0), 0.03f, new Color(0.75f, 1f, 0.8f), TextAnchor.MiddleLeft);
                bossName = Build.Text(bossPanel, "", new Vector3(0, 0.045f, 0), 0.03f, new Color(0.95f, 0.9f, 0.8f));
                bossHp = new Bar(bossPanel, new Vector3(0, 0.015f, 0), 0.5f, 0.016f, HpColor, false);
                bossPosture = new Bar(bossPanel, new Vector3(0, -0.01f, 0), 0.4f, 0.012f, PostureColor, true);
                bossLives = Build.Text(bossPanel, "", new Vector3(0.27f, 0.015f, 0), 0.025f, new Color(1f, 0.4f, 0.3f), TextAnchor.MiddleLeft);
            }
            else
            {
                hpBar = new Bar(playerPanel, new Vector3(0.16f, 0, 0), 0.32f, 0.0085f, HpColor, false);
                flaskText = Build.Text(playerPanel, "", new Vector3(0.0f, -0.03f, 0), 0.022f, new Color(0.85f, 0.95f, 0.85f), TextAnchor.MiddleLeft);
                postureBar = new Bar(cam, new Vector3(0, -0.3f, D), 0.24f, 0.006f, PostureColor, true);
                bossName = Build.Text(bossPanel, "", new Vector3(-0.3f, 0.026f, 0), 0.024f, new Color(0.92f, 0.88f, 0.8f), TextAnchor.MiddleLeft);
                bossHp = new Bar(bossPanel, new Vector3(0, 0, 0), 0.6f, 0.0085f, HpColor, false);
                bossPosture = new Bar(bossPosturePanel, Vector3.zero, 0.3f, 0.006f, PostureColor, true);
                bossLives = Build.Text(bossPanel, "", new Vector3(0.3f, 0.026f, 0), 0.022f, new Color(1f, 0.45f, 0.3f), TextAnchor.MiddleRight);
            }
            ShowBoss(false);

            msgRoot = Build.Empty("Messages", cam, new Vector3(0, 0.02f, 1.4f));
            bandMat = Mat.AlphaBlend(new Color(0f, 0f, 0f, 0.0f), Tex.Band);
            band = Build.Prim(PrimitiveType.Quad, msgRoot, new Vector3(0, -0.01f, 0.01f), new Vector3(3.0f, 0.34f, 1), bandMat, default, false).transform;
            big = Build.Text(msgRoot, "", new Vector3(0, 0.035f, 0), 0.1f, Color.white);
            sub = Build.Text(msgRoot, "", new Vector3(0, -0.075f, 0), 0.04f, Color.white);
            hint = Build.Text(msgRoot, "", new Vector3(0, -0.36f, 0), 0.035f, new Color(1f, 0.95f, 0.8f));

            slashMat = Mat.Additive(new Color(1f, 0.15f, 0.08f), Tex.Streak);
            slash = Build.Prim(PrimitiveType.Quad, msgRoot, new Vector3(0, 0, -0.01f), new Vector3(1.6f, 0.05f, 1), slashMat, new Vector3(0, 0, 28), false).transform;
            slash.gameObject.SetActive(false);
            ringMat = Mat.Additive(new Color(1f, 0.85f, 0.5f), Tex.Ring);
            deflectRing = Build.Prim(PrimitiveType.Quad, msgRoot, new Vector3(0, -0.02f, -0.4f), Vector3.one * 0.1f, ringMat, default, false).transform;
            deflectRing.gameObject.SetActive(false);

            // the armor-glance cue: a faint X showing the two cuts that do bite
            crossMat = Mat.Additive(new Color(0.75f, 0.78f, 0.85f), Tex.Streak);
            crossGuide = Build.Empty("CrossGuide", msgRoot, new Vector3(0, -0.02f, -0.3f));
            Build.Prim(PrimitiveType.Quad, crossGuide, Vector3.zero, new Vector3(0.5f, 0.025f, 1), crossMat, new Vector3(0, 0, 45), false);
            Build.Prim(PrimitiveType.Quad, crossGuide, Vector3.zero, new Vector3(0.5f, 0.025f, 1), crossMat, new Vector3(0, 0, -45), false);
            crossGuide.gameObject.SetActive(false);
        }

        /// <summary>Moves the VR wrist panel to the gourd hand (after a handedness change).</summary>
        public void AttachWrist()
        {
            if (player == null || !player.Vr || playerPanel == null) return;
            playerPanel.SetParent(player.GourdHand, false);
            playerPanel.localPosition = new Vector3(0, 0.07f, -0.06f);
        }

        /// <summary>A swing glanced off armor: flash the X guide, and explain the rule (in full the first few times).</summary>
        public void Glance()
        {
            crossT = 0f;
            crossGuide.gameObject.SetActive(true);
            glances++;
            if (glances <= 3 || glances % 6 == 0) Hint("Bounced off. Cut diagonally from high to low, or stab.", 2.2f);
            else Hint("Bounced off", 0.7f);
        }

        /// <summary>Its posture just broke.</summary>
        public void Broken() => Hint(player.Vr ? "It's open! Stab it before it gets up." : "It's open! Press F to stab it.", 2.5f);

        /// <summary>A cut landed on a broken opponent. Only a stab finishes it.</summary>
        public void NeedStab() => Hint(player.Vr ? "Cuts won't finish it. Stab!" : "Cuts won't finish it. Press F to stab!", 1.4f);

        void ShowBoss(bool on)
        {
            bossPanel.gameObject.SetActive(on);
            bossPosturePanel.gameObject.SetActive(on);
        }

        public void SetBoss(Boss b)
        {
            boss = b;
            ShowBoss(false);
            if (b != null)
            {
                bossName.text = player.Vr ? b.title : ToTitle(b.title);
                bossHp.Set(1f);
            }
        }

        /// <summary>Reveal the boss bars (after its name card).</summary>
        public void RevealBoss() => ShowBoss(boss != null);

        static string ToTitle(string s)
        {
            var parts = s.ToLowerInvariant().Split(' ');
            for (int i = 0; i < parts.Length; i++)
                if (parts[i].Length > 0) parts[i] = char.ToUpperInvariant(parts[i][0]) + parts[i].Substring(1);
            return string.Join(" ", parts);
        }

        public void Big(string title, string subtitle, float seconds, Color color)
        {
            big.text = Build.Spaced(title);
            sub.text = subtitle;
            big.color = color;
            sub.color = new Color(0.9f, 0.88f, 0.82f);
            bigStart = Time.unscaledTime;
            bigUntil = Time.unscaledTime + seconds;
        }

        public void Hint(string text, float seconds = 2f)
        {
            hint.text = text;
            hintUntil = Time.unscaledTime + seconds;
        }

        public void Deflected()
        {
            ringT = 0f;
            deflectRing.gameObject.SetActive(true);
        }

        public void Deathblow()
        {
            slashT = 0f;
            slash.gameObject.SetActive(true);
        }

        void LateUpdate()
        {
            if (player == null) return;
            float dt = Time.unscaledDeltaTime;
            hpBar.Set(player.Hp / player.maxHp);
            hpBar.Tick(dt);
            postureBar.Set(player.Posture / player.maxPosture);
            postureBar.SetColor(Color.Lerp(PostureColor, new Color(1f, 0.15f, 0.05f), Mathf.InverseLerp(0.6f, 1f, player.Posture / player.maxPosture)));
            postureBar.Show(player.Posture > 0.5f);
            flaskText.text = "Gourd  " + player.Flasks;

            var cam = player.Cam;
            if (player.Vr) playerPanel.rotation = Quaternion.LookRotation(playerPanel.position - cam.transform.position, Vector3.up);

            if (crossT < 1f)
            {
                crossT += dt / 0.7f;
                crossMat.SetColor("_TintColor", new Color(0.75f, 0.78f, 0.85f) * 0.5f * Mathf.Clamp01(1f - crossT));
                crossGuide.localScale = Vector3.one * (1f + crossT * 0.15f);
                if (crossT >= 1f) crossGuide.gameObject.SetActive(false);
            }

            if (boss != null && bossPanel.gameObject.activeSelf)
            {
                bossHp.Set(boss.Hp / boss.maxHp);
                bossHp.Tick(dt);
                float pr = boss.Posture / boss.maxPosture;
                bossPosture.Set(pr);
                bossPosture.SetColor(boss.IsStaggered ? new Color(1f, 0.15f, 0.05f) * (0.7f + 0.3f * Mathf.Sin(Time.time * 18f)) : Color.Lerp(PostureColor, new Color(1f, 0.15f, 0.05f), Mathf.InverseLerp(0.6f, 1f, pr)));
                bossPosture.Show(pr > 0.005f);
                bossLives.text = boss.LivesLeft > 1 ? new string('*', boss.LivesLeft) : "";
                if (!boss.Alive) ShowBoss(false);
                if (player.Vr)
                {
                    bossPanel.position = boss.Top;
                    Build.FaceCamera(bossPanel, cam);
                }
            }

            float now = Time.unscaledTime;
            float ba = Mathf.Clamp01((bigUntil - now) / 0.6f) * Mathf.Clamp01((now - bigStart) / 0.35f);
            big.color = WithAlpha(big.color, ba);
            sub.color = WithAlpha(sub.color, ba);
            bandMat.SetColor("_TintColor", new Color(0f, 0f, 0f, 0.42f * ba));
            msgRoot.localScale = Vector3.one * (1f + (1f - ba) * 0.04f);
            hint.color = WithAlpha(hint.color, Mathf.Clamp01((hintUntil - now) / 0.3f));

            if (slash.gameObject.activeSelf)
            {
                slashT += dt;
                float k = slashT / 0.6f;
                slash.localScale = new Vector3(1.9f * Geo.EaseOutCubic(Mathf.Min(1f, k * 4f)), 0.07f * (1f - k) + 0.005f, 1);
                slashMat.SetColor("_TintColor", new Color(1f, 0.15f, 0.08f, 0.5f) * (1f - k));
                if (k >= 1f) slash.gameObject.SetActive(false);
            }
            if (deflectRing.gameObject.activeSelf)
            {
                ringT += dt;
                float k = ringT / 0.25f;
                deflectRing.localScale = Vector3.one * Mathf.Lerp(0.05f, 0.35f, Geo.EaseOutCubic(k));
                ringMat.SetColor("_TintColor", new Color(1f, 0.85f, 0.5f, 0.5f) * (1f - k));
                if (k >= 1f) deflectRing.gameObject.SetActive(false);
            }
        }

        static Color WithAlpha(Color c, float a)
        {
            c.a = a;
            return c;
        }
    }
}
