using UnityEngine;

namespace Fieldhouse
{
    /// <summary>
    /// A board of text in the world: a backing panel, a title and up to `rows` lines. Used for the scoreboards, the
    /// coach's card and the session roster. Readable in a headset (it lives in the world, not on your face).
    /// </summary>
    public class Panel
    {
        public readonly Transform root;
        readonly TextMesh title;
        readonly TextMesh[] lines;
        readonly Material back;

        public Panel(Transform parent, Vector3 pos, Vector3 euler, float width, int rows, float lineH, Color bg, Color titleColor, bool occlude = true)
        {
            root = Build.Empty("Panel", parent, pos, euler);
            float h = lineH * (rows + 2.2f);
            back = Mat.Unlit(bg);
            var q = Build.Prim(PrimitiveType.Quad, root, new Vector3(0, -h / 2f + lineH * 0.9f, 0.01f), new Vector3(width, h, 1), back, default, false);
            q.GetComponent<Renderer>().sortingOrder = 1;
            // a thin accent bar under the title
            Build.Prim(PrimitiveType.Quad, root, new Vector3(0, -lineH * 0.55f, 0.008f), new Vector3(width * 0.94f, lineH * 0.06f, 1), Mat.Unlit(titleColor * new Color(1, 1, 1, 0.8f)), default, false)
                .GetComponent<Renderer>().sortingOrder = 2;
            title = Build.Text(root, "", new Vector3(-width / 2f + lineH * 0.4f, 0, 0), lineH * 1.15f, titleColor, TextAnchor.MiddleLeft, occlude);
            lines = new TextMesh[rows];
            for (int i = 0; i < rows; i++)
                lines[i] = Build.Text(root, "", new Vector3(-width / 2f + lineH * 0.4f, -lineH * (1.35f + i), 0), lineH * 0.82f, new Color(0.92f, 0.93f, 0.95f), TextAnchor.MiddleLeft, occlude);
            // text draws after its backing (the backing is transparent, so it would otherwise dim the text)
            title.GetComponent<MeshRenderer>().sortingOrder = 3;
            foreach (var l in lines) l.GetComponent<MeshRenderer>().sortingOrder = 3;
        }

        public void Set(string t, params string[] rows)
        {
            title.text = t;
            for (int i = 0; i < lines.Length; i++) lines[i].text = rows != null && i < rows.Length ? rows[i] : "";
        }

        public void Line(int i, string text, Color? c = null)
        {
            if (i < 0 || i >= lines.Length) return;
            lines[i].text = text;
            lines[i].color = c ?? new Color(0.92f, 0.93f, 0.95f);
        }

        public void Show(bool on) => root.gameObject.SetActive(on);
    }

    /// <summary>
    /// Head-locked banners (big title, subtitle, hint line) like Breakpoint's, plus the desktop reticle and a small
    /// coaching card in the corner of the screen. In VR the coaching card lives in the venue instead.
    /// </summary>
    public class Hud : MonoBehaviour
    {
        Player player;
        Transform msgRoot, band;
        TextMesh big, sub, hint;
        Material bandMat;
        float bigUntil, bigStart, hintUntil;
        public Panel card, net;
        public Transform reticle;
        Material reticleMat;
        public Transform meter, meterFill;
        Material meterMat;

        public void Init(Player p)
        {
            player = p;
            var cam = p.Head;
            msgRoot = Build.Empty("Messages", cam, new Vector3(0, 0.12f, 1.4f));
            bandMat = Mat.AlphaBlend(new Color(0f, 0f, 0f, 0f), Tex.Band);
            band = Build.Prim(PrimitiveType.Quad, msgRoot, new Vector3(0, -0.01f, 0.01f), new Vector3(3.0f, 0.34f, 1), bandMat, default, false).transform;
            big = Build.Text(msgRoot, "", new Vector3(0, 0.035f, 0), 0.1f, Color.white);
            sub = Build.Text(msgRoot, "", new Vector3(0, -0.075f, 0), 0.04f, Color.white);
            hint = Build.Text(msgRoot, "", new Vector3(0, -0.42f, 0), 0.035f, new Color(1f, 0.95f, 0.8f));

            if (!p.Vr)
            {
                // coaching card bottom-left, network panel top-right (Tab)
                card = new Panel(cam, new Vector3(-0.47f, -0.2f, 0.8f), Vector3.zero, 0.36f, 8, 0.019f, new Color(0.02f, 0.03f, 0.06f, 0.72f), new Color(1f, 0.8f, 0.3f), false);
                net = new Panel(cam, new Vector3(0.36f, 0.33f, 0.8f), Vector3.zero, 0.5f, 6, 0.016f, new Color(0.02f, 0.03f, 0.06f, 0.75f), new Color(0.5f, 0.85f, 1f), false);
                net.Show(false);
                reticleMat = Mat.Additive(new Color(1f, 1f, 1f), Tex.Ring);
                reticle = Build.Prim(PrimitiveType.Quad, cam, new Vector3(0, 0, 0.8f), Vector3.one * 0.012f, reticleMat, default, false).transform;
                meter = Build.Empty("Meter", cam, new Vector3(0.06f, -0.05f, 0.8f));
                Build.Prim(PrimitiveType.Quad, meter, new Vector3(0, 0.03f, 0.001f), new Vector3(0.008f, 0.064f, 1), Mat.Unlit(new Color(0, 0, 0, 0.6f)), default, false);
                meterMat = Mat.Unlit(new Color(1f, 0.75f, 0.2f, 0.95f));
                meterFill = Build.Prim(PrimitiveType.Quad, meter, Vector3.zero, new Vector3(0.006f, 0.06f, 1), meterMat, default, false).transform;
                meter.gameObject.SetActive(false);
            }
            else
            {
                // VR: the network panel floats where you can glance at it (toggled with B)
                net = new Panel(null, Vector3.zero, Vector3.zero, 1.1f, 6, 0.04f, new Color(0.02f, 0.03f, 0.06f, 0.8f), new Color(0.5f, 0.85f, 1f));
                net.Show(false);
            }
        }

        public void Big(string title, string subtitle, float seconds, Color color)
        {
            big.text = Build.Spaced(title);
            sub.text = subtitle;
            big.color = color;
            sub.color = new Color(0.92f, 0.9f, 0.85f);
            bigStart = Time.unscaledTime;
            bigUntil = Time.unscaledTime + seconds;
        }

        public void Hint(string text, float seconds = 2.5f)
        {
            hint.text = text;
            hintUntil = Time.unscaledTime + seconds;
        }

        /// <summary>The desktop reticle: a ring at a point in front of the camera, sized in screen terms.</summary>
        public void Reticle(bool on, Vector3 world = default, float size = 0.012f, Color? c = null)
        {
            if (reticle == null) return;
            reticle.gameObject.SetActive(on);
            if (!on) return;
            var cam = player.Head;
            var local = cam.InverseTransformPoint(world);
            if (local.z < 0.1f) { reticle.gameObject.SetActive(false); return; }
            reticle.localPosition = local / local.z * 0.8f;
            reticle.localScale = Vector3.one * size;
            reticleMat.SetColor("_TintColor", (c ?? Color.white) * 0.5f);
        }

        public void Meter(bool on, float v = 0f, Color? c = null)
        {
            if (meter == null) return;
            meter.gameObject.SetActive(on);
            if (!on) return;
            v = Mathf.Clamp01(v);
            meterFill.localScale = new Vector3(0.006f, Mathf.Max(0.0005f, 0.06f * v), 1);
            meterFill.localPosition = new Vector3(0, 0.06f * v * 0.5f, 0);
            meterMat.color = c ?? new Color(1f, 0.75f, 0.2f, 0.95f);
        }

        public void ToggleNet()
        {
            bool on = !net.root.gameObject.activeSelf;
            net.Show(on);
        }

        public bool NetShown => net.root.gameObject.activeSelf;

        void LateUpdate()
        {
            if (player == null) return;
            float now = Time.unscaledTime;
            float ba = Mathf.Clamp01((bigUntil - now) / 0.6f) * Mathf.Clamp01((now - bigStart) / 0.35f);
            float menuHide = player.MenuOpen ? 0f : 1f; // banners and hints step aside for the menu
            ba *= menuHide;
            big.color = WithAlpha(big.color, ba);
            sub.color = WithAlpha(sub.color, ba);
            bandMat.SetColor("_TintColor", new Color(0f, 0f, 0f, 0.42f * ba));
            msgRoot.localScale = Vector3.one * (1f + (1f - ba) * 0.04f);
            hint.color = WithAlpha(hint.color, Mathf.Clamp01((hintUntil - now) / 0.3f) * menuHide);

            if (player.Vr && net.root.gameObject.activeSelf)
            {
                // float the network panel ahead and below eye line, facing you
                var f = Geo.Flat(player.Head.forward).normalized;
                var target = player.HeadPos + f * 1.6f + Vector3.down * 0.35f;
                net.root.position = Vector3.Lerp(net.root.position, target, 1f - Mathf.Exp(-Time.unscaledDeltaTime * 4f));
                Build.FaceCamera(net.root, player.Cam);
            }
        }

        static Color WithAlpha(Color c, float a) { c.a = a; return c; }
    }
}
