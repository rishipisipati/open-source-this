using UnityEngine;

namespace Breakpoint
{
    /// <summary>The player's blade. Tracks tip speed (used for VR swings and swat-parries) and leaves a trail.</summary>
    public class Sword : MonoBehaviour
    {
        public static readonly Vector3 BaseLocal = new Vector3(0, 0, 0.14f);
        public static readonly Vector3 TipLocal = new Vector3(0, 0, 0.96f);
        public static readonly Vector3 PommelLocal = new Vector3(0, 0, -0.16f);

        public Vector3 Base => transform.TransformPoint(BaseLocal);
        public Vector3 Tip => transform.TransformPoint(TipLocal);
        public Vector3 Mid => transform.TransformPoint((BaseLocal + TipLocal) * 0.5f);
        public float TipSpeed { get; private set; }
        public Trail Trail { get; private set; }

        Material bladeMat;
        Vector3 lastTip;
        float flash;
        Color flashColor;
        static readonly Color BladeIdle = new Color(0.55f, 0.75f, 1f) * 0.04f;

        public static Sword Create(Transform hand)
        {
            var root = Build.Empty("Sword", hand, Vector3.zero);
            var s = root.gameObject.AddComponent<Sword>();
            var wrap = Mat.Lit(new Color(0.16f, 0.13f, 0.18f), 0.15f, 0f, Surf.Rope, 6f);
            var gold = Mat.Lit(new Color(0.75f, 0.58f, 0.28f), 0.65f, 0.95f, Surf.Bronze);
            var iron = Mat.Lit(new Color(0.12f, 0.12f, 0.13f), 0.5f, 0.85f, Surf.Metal);
            s.bladeMat = Mat.Glow(BladeIdle, 1f, shared: false, smooth: 0.92f, metal: 1f);
            s.bladeMat.SetColor("_BaseColor", new Color(0.8f, 0.82f, 0.86f));

            Build.Mesh(Meshes.Lathe(new[] { new Vector2(0.018f, -0.2f), new Vector2(0.02f, -0.05f), new Vector2(0.019f, 0.085f) }, 10, true), root, Vector3.zero, wrap, default, null, false);
            Build.Mesh(Meshes.Lathe(new[] { new Vector2(0.001f, -0.225f), new Vector2(0.02f, -0.22f), new Vector2(0.021f, -0.195f) }, 10, true), root, Vector3.zero, gold, default, null, false);
            Build.Mesh(Meshes.Lathe(new[] { new Vector2(0.001f, 0.085f), new Vector2(0.045f, 0.085f), new Vector2(0.047f, 0.09f), new Vector2(0.045f, 0.096f), new Vector2(0.001f, 0.096f) }, 20, true), root, Vector3.zero, iron, default, new Vector3(1f, 1.15f, 1f), false);
            Build.Mesh(Meshes.RoundedBox(new Vector3(0.012f, 0.036f, 0.03f), 0.004f), root, new Vector3(0, 0.002f, 0.11f), gold, default, null, false);
            Build.Mesh(Meshes.Blade(0.86f, 0.032f, 0.008f, 0.035f, 0.07f), root, new Vector3(0, 0, 0.1f), s.bladeMat, default, null, false);

            s.Trail = Trail.Create(root, BaseLocal + Vector3.forward * 0.2f, TipLocal, new Color(0.75f, 0.85f, 1f, 0.5f));
            s.Trail.life = 0.12f;
            s.lastTip = s.Tip;
            return s;
        }

        public void Flash(Color c)
        {
            flash = 1f;
            flashColor = c;
        }

        void LateUpdate()
        {
            float dt = Mathf.Max(Time.unscaledDeltaTime, 1e-4f);
            var tip = Tip;
            TipSpeed = Mathf.Lerp(TipSpeed, (tip - lastTip).magnitude / dt, 0.5f);
            lastTip = tip;

            if (flash > 0f)
            {
                flash = Mathf.Max(0f, flash - dt * 3f);
                Mat.SetGlow(bladeMat, Color.Lerp(BladeIdle, flashColor * 4f, flash));
            }
        }
    }
}
