using UnityEngine;

namespace Fieldhouse
{
    /// <summary>
    /// A teammate's body, rebuilt from exactly what a VR client sends over the network: a head pose and two hand poses.
    /// The torso hangs under the head and turns toward where the hands are, the arms are solved with two-bone IK,
    /// and the feet plant and step on their own when the body moves. Remote players, bots and the coach all use it.
    /// </summary>
    public class Avatar : MonoBehaviour
    {
        // targets (world space), written by whoever drives this avatar
        public Vector3 headPos = new Vector3(0, 1.65f, 0), handLPos, handRPos;
        public Quaternion headRot = Quaternion.identity, handLRot = Quaternion.identity, handRRot = Quaternion.identity;

        public string displayName;
        public float height = 1.75f;
        Transform headT, torsoT, pelvisT, nameRoot;
        readonly Transform[] upper = new Transform[2], fore = new Transform[2], handT = new Transform[2];
        readonly Transform[] thigh = new Transform[2], shin = new Transform[2], footT = new Transform[2];
        readonly Vector3[] footPos = new Vector3[2], footFrom = new Vector3[2], footTo = new Vector3[2];
        readonly float[] footT01 = { 1f, 1f };
        TextMesh nameText, tagText;
        float bodyYaw;
        bool init;

        const float Upper = 0.3f, Fore = 0.28f, Thigh = 0.45f, Shin = 0.44f;

        public enum Kit { Baseball, Basketball, Coach }

        public static Avatar Create(Transform parent, string name, Color jersey, int number, Kit kit, Color skin)
        {
            var go = new GameObject("Avatar_" + name);
            go.transform.SetParent(parent, false);
            var a = go.AddComponent<Avatar>();
            a.displayName = name;
            a.BuildBody(jersey, number, kit, skin);
            return a;
        }

        void BuildBody(Color jersey, int number, Kit kit, Color skin)
        {
            var shirt = Mat.Cloth(jersey, Surf.Cloth, 3f);
            var pants = Mat.Cloth(kit == Kit.Baseball ? new Color(0.85f, 0.85f, 0.82f) : kit == Kit.Coach ? new Color(0.15f, 0.16f, 0.2f) : jersey * 0.8f, Surf.Cloth, 3f);
            var skinM = Mat.Lit(skin, 0.35f, 0f, Surf.Leather, 6f, 0.2f);
            var shoe = Mat.Lit(new Color(0.92f, 0.92f, 0.94f), 0.4f);
            var dark = Mat.Lit(new Color(0.08f, 0.08f, 0.1f), 0.4f);

            pelvisT = Build.Empty("Pelvis", transform, Vector3.zero);
            torsoT = Build.Empty("Torso", transform, Vector3.zero);
            Build.Mesh(Meshes.RoundedBox(new Vector3(0.36f, 0.5f, 0.2f), 0.08f), torsoT, new Vector3(0, -0.25f, 0), shirt, default, null, true);
            Build.Mesh(Meshes.RoundedBox(new Vector3(0.32f, 0.2f, 0.19f), 0.07f), pelvisT, new Vector3(0, -0.02f, 0), pants, default, null, true);
            // jersey number on the back and the chest
            var num = number.ToString();
            var back = Build.Text(torsoT, num, new Vector3(0, -0.2f, -0.105f), 0.2f, Color.white, TextAnchor.MiddleCenter, true);
            back.transform.localRotation = Quaternion.Euler(0, 180, 0);
            Build.Text(torsoT, num, new Vector3(0.09f, -0.12f, 0.105f), 0.08f, Color.white, TextAnchor.MiddleCenter, true);

            headT = Build.Empty("Head", transform, Vector3.zero);
            Build.Prim(PrimitiveType.Sphere, headT, new Vector3(0, -0.02f, 0), new Vector3(0.19f, 0.23f, 0.21f), skinM, default, true);
            Build.Mesh(Meshes.Limb(0.12f, 0.05f, 0.045f), headT, new Vector3(0, -0.2f, 0), skinM, new Vector3(-90, 0, 0), null, true); // neck
            if (kit == Kit.Baseball)
            {
                // batting helmet with a brim and an ear flap
                var helm = Mat.Lit(jersey * 0.9f, 0.85f, 0.1f, Surf.Lacquer);
                Build.Prim(PrimitiveType.Sphere, headT, new Vector3(0, 0.035f, -0.005f), new Vector3(0.23f, 0.2f, 0.25f), helm, default, true);
                Build.Mesh(Meshes.RoundedBox(new Vector3(0.2f, 0.015f, 0.08f), 0.006f), headT, new Vector3(0, 0.0f, 0.14f), helm, new Vector3(-8, 0, 0), null, true);
            }
            else if (kit == Kit.Coach)
            {
                var cap = Mat.Cloth(new Color(0.1f, 0.15f, 0.35f));
                Build.Prim(PrimitiveType.Sphere, headT, new Vector3(0, 0.05f, 0), new Vector3(0.21f, 0.14f, 0.22f), cap, default, true);
                Build.Mesh(Meshes.RoundedBox(new Vector3(0.18f, 0.012f, 0.1f), 0.005f), headT, new Vector3(0, 0.03f, 0.14f), cap, new Vector3(-5, 0, 0), null, true);
            }
            else
            {
                Build.Mesh(Meshes.Torus(0.1f, 0.018f, 20, 6), headT, new Vector3(0, 0.05f, 0), Mat.Cloth(jersey), new Vector3(0, 0, 0), null, false); // headband
            }
            // eyes, so you can read where someone is looking
            Build.Prim(PrimitiveType.Sphere, headT, new Vector3(-0.04f, 0.0f, 0.095f), Vector3.one * 0.025f, dark, default, false);
            Build.Prim(PrimitiveType.Sphere, headT, new Vector3(0.04f, 0.0f, 0.095f), Vector3.one * 0.025f, dark, default, false);

            for (int i = 0; i < 2; i++)
            {
                upper[i] = Build.Empty("Upper", transform, Vector3.zero);
                fore[i] = Build.Empty("Fore", transform, Vector3.zero);
                Build.Mesh(Meshes.Limb(Upper, 0.055f, 0.045f), upper[i], Vector3.zero, shirt, default, null, true);
                Build.Mesh(Meshes.Limb(Fore, 0.04f, 0.032f), fore[i], Vector3.zero, skinM, default, null, true);
                handT[i] = Build.Empty("Hand", transform, Vector3.zero);
                Build.Mesh(Meshes.RoundedBox(new Vector3(0.07f, 0.05f, 0.09f), 0.022f), handT[i], Vector3.zero, kit == Kit.Baseball ? Mat.Lit(new Color(0.9f, 0.9f, 0.92f), 0.3f, 0f, Surf.Leather) : skinM, default, null, true);
                thigh[i] = Build.Empty("Thigh", transform, Vector3.zero);
                shin[i] = Build.Empty("Shin", transform, Vector3.zero);
                Build.Mesh(Meshes.Limb(Thigh, 0.075f, 0.058f), thigh[i], Vector3.zero, pants, default, null, true);
                Build.Mesh(Meshes.Limb(Shin, 0.05f, 0.04f), shin[i], Vector3.zero, kit == Kit.Basketball ? skinM : pants, default, null, true);
                footT[i] = Build.Empty("Foot", transform, Vector3.zero);
                Build.Mesh(Meshes.RoundedBox(new Vector3(0.1f, 0.07f, 0.27f), 0.03f), footT[i], new Vector3(0, 0.035f, 0.05f), shoe, default, null, true);
            }

            nameRoot = Build.Empty("Name", transform, Vector3.zero);
            nameText = Build.Text(nameRoot, displayName, new Vector3(0, 0.05f, 0), 0.09f, Color.white);
            tagText = Build.Text(nameRoot, "", new Vector3(0, -0.04f, 0), 0.05f, new Color(0.75f, 0.85f, 1f));
        }

        /// <summary>Second line under the name: ping, "batting", "on deck"...</summary>
        public void SetTag(string s, Color c) { tagText.text = s; tagText.color = c; }
        public void SetNameColor(Color c) => nameText.color = c;

        public void Place(Vector3 feet, float yawDeg)
        {
            var f = Quaternion.Euler(0, yawDeg, 0);
            headPos = feet + Vector3.up * (height - 0.1f);
            headRot = f;
            handLPos = feet + f * new Vector3(-0.22f, 0.85f, 0.1f);
            handRPos = feet + f * new Vector3(0.22f, 0.85f, 0.1f);
            handLRot = handRRot = f;
            bodyYaw = yawDeg;
            for (int i = 0; i < 2; i++) { footPos[i] = footTo[i] = footFrom[i] = feet + f * new Vector3(i == 0 ? -0.12f : 0.12f, 0, 0); footT01[i] = 1f; }
            init = true;
        }

        void LateUpdate()
        {
            float dt = Time.deltaTime;
            if (!init) Place(Geo.Flat(headPos), headRot.eulerAngles.y);

            // body yaw follows the head, pulled toward the hands (people face what they're holding)
            var hf = Geo.Flat(headRot * Vector3.forward);
            var mid = Geo.Flat((handLPos + handRPos) * 0.5f - headPos);
            var want = (hf.normalized + mid.normalized * 0.8f);
            if (want.sqrMagnitude > 1e-4f)
            {
                float target = Mathf.Atan2(want.x, want.z) * Mathf.Rad2Deg;
                bodyYaw = Mathf.LerpAngle(bodyYaw, target, 1f - Mathf.Exp(-dt * 6f));
            }
            var body = Quaternion.Euler(0, bodyYaw, 0);

            headT.SetPositionAndRotation(headPos, headRot);
            var neckBase = headPos + Vector3.down * 0.17f + body * new Vector3(0, 0, -0.03f);
            float crouch = Mathf.Clamp(height - 0.1f - headPos.y, 0f, 0.6f);
            var lean = Quaternion.Euler(Mathf.Clamp(crouch * 50f, 0f, 30f), 0, 0);
            torsoT.SetPositionAndRotation(neckBase + Vector3.down * 0.06f, body * lean);
            var hip = torsoT.TransformPoint(new Vector3(0, -0.52f, 0));
            pelvisT.SetPositionAndRotation(hip, body);

            for (int i = 0; i < 2; i++)
            {
                float sg = i == 0 ? -1f : 1f;
                var shoulder = torsoT.TransformPoint(new Vector3(sg * 0.2f, -0.04f, 0));
                var hp = i == 0 ? handLPos : handRPos;
                var hr = i == 0 ? handLRot : handRRot;
                var pole = body * new Vector3(sg * 0.5f, -1f, -0.4f);
                Geo.TwoBone(upper[i], fore[i], shoulder, hp - hr * Vector3.forward * 0.04f, pole, Upper, Fore);
                handT[i].SetPositionAndRotation(hp, hr);
            }

            // feet: plant under the hips, step when the body drifts or turns away from them
            var hipFlat = Geo.Flat(hip);
            for (int i = 0; i < 2; i++)
            {
                float sg = i == 0 ? -1f : 1f;
                var home = hipFlat + body * new Vector3(sg * 0.13f, 0, 0.02f);
                if (footT01[i] >= 1f && footT01[1 - i] >= 1f && (footPos[i] - home).magnitude > 0.22f)
                {
                    footFrom[i] = footPos[i];
                    footTo[i] = home + (home - footPos[i]).normalized * 0.05f;
                    footT01[i] = 0f;
                }
                if (footT01[i] < 1f)
                {
                    footT01[i] = Mathf.Min(1f, footT01[i] + dt / 0.28f);
                    float u = Geo.Smooth(footT01[i]);
                    footPos[i] = Vector3.Lerp(footFrom[i], footTo[i], u) + Vector3.up * Mathf.Sin(u * Mathf.PI) * 0.08f;
                    if (footT01[i] >= 1f) { footPos[i].y = 0f; Sfx.Step(footPos[i], 0.15f); }
                }
                footT[i].SetPositionAndRotation(footPos[i], body * Quaternion.Euler(0, sg * 8f, 0));
                var hipJ = pelvisT.TransformPoint(new Vector3(sg * 0.1f, -0.06f, 0));
                Geo.TwoBone(thigh[i], shin[i], hipJ, footPos[i] + Vector3.up * 0.08f, body * Vector3.forward, Thigh, Shin);
            }

            // name tag floats above the head and faces the viewer
            nameRoot.position = headPos + Vector3.up * 0.38f;
            var cam = Camera.main;
            if (cam != null) Build.FaceCamera(nameRoot, cam);
        }
    }
}
