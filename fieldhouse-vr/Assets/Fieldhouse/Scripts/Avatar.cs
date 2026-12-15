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
        Transform blob;
        float standH = -1f;
        bool wasAirborne;
        Vector3 moveVel, lastHome;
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
            bool hoops = kit == Kit.Basketball, ball = kit == Kit.Baseball, coach = kit == Kit.Coach;
            var shirt = Mat.Cloth(jersey, Surf.Cloth, 3f);
            var trim = Mat.Cloth(Color.Lerp(jersey, Color.white, 0.75f), Surf.Cloth, 3f);
            var pants = Mat.Cloth(ball ? new Color(0.9f, 0.9f, 0.87f) : coach ? new Color(0.15f, 0.16f, 0.2f) : jersey * 0.85f, Surf.Cloth, 3f);
            var skinM = Mat.Lit(skin, 0.4f, 0f, Surf.Leather, 6f, 0.15f);
            var lips = Mat.Lit(Color.Lerp(skin, new Color(0.45f, 0.15f, 0.15f), 0.45f), 0.45f);
            var white = Mat.Lit(new Color(0.95f, 0.95f, 0.95f), 0.6f);
            var dark = Mat.Lit(new Color(0.05f, 0.05f, 0.06f), 0.7f);
            float hv = Tex.Hash(number, 7, 3);
            var hair = Mat.Lit(Color.Lerp(new Color(0.05f, 0.04f, 0.03f), new Color(0.3f, 0.18f, 0.08f), hv * hv), 0.3f, 0f, Surf.Cloth, 10f);
            var shoe = Mat.Lit(hoops ? new Color(0.95f, 0.95f, 0.96f) : ball ? new Color(0.06f, 0.06f, 0.07f) : new Color(0.2f, 0.21f, 0.24f), 0.55f, 0f, Surf.Leather, 4f);
            var sole = Mat.Lit(hoops ? jersey : new Color(0.9f, 0.9f, 0.9f), 0.4f);
            var flat = new Vector3(1f, 1f, 0.6f);

            // torso: a lathe (neck, traps, shoulders, chest, waist) squashed front to back
            pelvisT = Build.Empty("Pelvis", transform, Vector3.zero);
            torsoT = Build.Empty("Torso", transform, Vector3.zero);
            Build.Mesh(Meshes.Lathe(new[]
            {
                new Vector2(0.001f, 0.0f), new Vector2(0.07f, -0.01f), new Vector2(0.15f, -0.05f), new Vector2(0.19f, -0.1f),
                new Vector2(0.19f, -0.22f), new Vector2(0.165f, -0.38f), new Vector2(0.155f, -0.5f), new Vector2(0.001f, -0.53f),
            }, 20), torsoT, Vector3.zero, shirt, default, flat, true);
            Build.Mesh(Meshes.Torus(0.068f, 0.013f, 20, 6), torsoT, new Vector3(0, -0.02f, 0.004f), trim, default, new Vector3(1f, 1f, 0.8f), false); // collar
            for (int k = -1; k <= 1; k += 2)
                Build.Prim(PrimitiveType.Sphere, torsoT, new Vector3(k * 0.172f, -0.08f, 0), new Vector3(0.1f, 0.1f, 0.095f), hoops ? skinM : shirt, default, true); // deltoids
            if (hoops) // sleeveless: the armholes show skin at the shoulder, trim around them
                for (int k = -1; k <= 1; k += 2)
                    Build.Mesh(Meshes.Torus(0.06f, 0.008f, 16, 4), torsoT, new Vector3(k * 0.155f, -0.12f, 0), trim, new Vector3(0, 0, 90), flat, false);
            // pelvis, belt for baseball
            Build.Mesh(Meshes.Lathe(new[] { new Vector2(0.001f, 0.06f), new Vector2(0.155f, 0.05f), new Vector2(0.165f, -0.06f), new Vector2(0.14f, -0.13f), new Vector2(0.001f, -0.14f) }, 20),
                pelvisT, Vector3.zero, pants, default, new Vector3(1f, 1f, 0.68f), true);
            if (ball)
                Build.Mesh(Meshes.Torus(0.158f, 0.018f, 24, 6), pelvisT, new Vector3(0, 0.03f, 0), dark, default, new Vector3(1f, 1f, 0.7f), false);
            // jersey number on the back and the chest, and the name above the number
            var num = number.ToString();
            var back = Build.Text(torsoT, num, new Vector3(0, -0.24f, -0.118f), 0.2f, coach ? new Color(1f, 0.8f, 0.35f) : Color.white, TextAnchor.MiddleCenter, true);
            back.transform.localRotation = Quaternion.Euler(0, 180, 0);
            if (!coach)
            {
                var plate = Build.Text(torsoT, (displayName ?? "").ToUpperInvariant(), new Vector3(0, -0.11f, -0.116f), 0.045f, Color.white, TextAnchor.MiddleCenter, true);
                plate.transform.localRotation = Quaternion.Euler(0, 180, 0);
                Build.Text(torsoT, num, new Vector3(-0.08f, -0.14f, 0.118f), 0.08f, Color.white, TextAnchor.MiddleCenter, true).transform.localRotation = Quaternion.Euler(0, 180, 0);
            }
            else Build.Text(torsoT, "FH", new Vector3(-0.08f, -0.13f, 0.116f), 0.05f, new Color(1f, 0.8f, 0.35f), TextAnchor.MiddleCenter, true).transform.localRotation = Quaternion.Euler(0, 180, 0);

            // head: skull, jaw, ears, nose, eyes with whites and pupils, brows, mouth
            headT = Build.Empty("Head", transform, Vector3.zero);
            Build.Prim(PrimitiveType.Sphere, headT, new Vector3(0, -0.005f, -0.005f), new Vector3(0.185f, 0.21f, 0.21f), skinM, default, true);
            Build.Prim(PrimitiveType.Sphere, headT, new Vector3(0, -0.065f, 0.02f), new Vector3(0.14f, 0.11f, 0.15f), skinM, default, false);
            Build.Mesh(Meshes.Limb(0.12f, 0.052f, 0.048f), headT, new Vector3(0, -0.2f, -0.01f), skinM, new Vector3(-90, 0, 0), null, true); // neck
            for (int k = -1; k <= 1; k += 2)
            {
                Build.Prim(PrimitiveType.Sphere, headT, new Vector3(k * 0.092f, -0.012f, -0.005f), new Vector3(0.025f, 0.055f, 0.04f), skinM, default, false);
                Build.Prim(PrimitiveType.Sphere, headT, new Vector3(k * 0.034f, 0.006f, 0.08f), new Vector3(0.026f, 0.02f, 0.026f), white, default, false);
                Build.Prim(PrimitiveType.Sphere, headT, new Vector3(k * 0.034f, 0.006f, 0.0905f), Vector3.one * 0.012f, dark, default, false);
                Build.Mesh(Meshes.RoundedBox(new Vector3(0.042f, 0.009f, 0.012f), 0.004f), headT, new Vector3(k * 0.035f, 0.03f, 0.091f), hair, new Vector3(0, 0, -k * 6f), null, false);
            }
            Build.Prim(PrimitiveType.Sphere, headT, new Vector3(0, -0.025f, 0.104f), new Vector3(0.03f, 0.045f, 0.035f), skinM, default, false);
            Build.Mesh(Meshes.RoundedBox(new Vector3(0.04f, 0.008f, 0.01f), 0.004f), headT, new Vector3(0, -0.068f, 0.09f), lips, default, null, false);
            if (ball)
            {
                // batting helmet: shell, brim, one ear flap, a team letter on the front
                var helm = Mat.Lit(jersey * 0.9f, 0.85f, 0.1f, Surf.Lacquer);
                Build.Prim(PrimitiveType.Sphere, headT, new Vector3(0, 0.035f, -0.008f), new Vector3(0.225f, 0.2f, 0.245f), helm, default, true);
                Build.Mesh(Meshes.RoundedBox(new Vector3(0.18f, 0.014f, 0.075f), 0.006f), headT, new Vector3(0, 0.012f, 0.13f), helm, new Vector3(-10, 0, 0), null, false);
                Build.Prim(PrimitiveType.Sphere, headT, new Vector3(-0.1f, -0.03f, -0.005f), new Vector3(0.05f, 0.11f, 0.11f), helm, default, false);
                var letter = Build.Text(headT, "F", new Vector3(0, 0.09f, 0.1f), 0.05f, Color.white, TextAnchor.MiddleCenter, true);
                letter.transform.localRotation = Quaternion.Euler(35, 180, 0);
            }
            else if (coach)
            {
                var cap = Mat.Cloth(new Color(0.1f, 0.15f, 0.35f));
                Build.Prim(PrimitiveType.Sphere, headT, new Vector3(0, 0.045f, -0.005f), new Vector3(0.2f, 0.15f, 0.215f), cap, default, true);
                Build.Mesh(Meshes.RoundedBox(new Vector3(0.17f, 0.012f, 0.09f), 0.005f), headT, new Vector3(0, 0.035f, 0.135f), cap, new Vector3(-6, 0, 0), null, false);
                var letter = Build.Text(headT, "FH", new Vector3(0, 0.075f, 0.1f), 0.035f, new Color(1f, 0.8f, 0.35f), TextAnchor.MiddleCenter, true);
                letter.transform.localRotation = Quaternion.Euler(30, 180, 0);
            }
            else
            {
                Build.Prim(PrimitiveType.Sphere, headT, new Vector3(0, 0.03f, -0.012f), new Vector3(0.195f, 0.175f, 0.21f), hair, default, true);
                Build.Mesh(Meshes.Torus(0.095f, 0.016f, 24, 6), headT, new Vector3(0, 0.045f, 0f), Mat.Cloth(Color.white), new Vector3(-6, 0, 0), new Vector3(1f, 1f, 1.1f), false); // headband
            }

            for (int i = 0; i < 2; i++)
            {
                float sg = i == 0 ? -1f : 1f;
                upper[i] = Build.Empty("Upper", transform, Vector3.zero);
                fore[i] = Build.Empty("Fore", transform, Vector3.zero);
                Build.Mesh(Meshes.Limb(Upper, 0.055f, 0.044f), upper[i], Vector3.zero, hoops ? skinM : shirt, default, null, true);
                if (coach) // short sleeves on the polo: skin below them
                    Build.Mesh(Meshes.Limb(Upper * 0.55f, 0.06f, 0.056f), upper[i], Vector3.zero, shirt, default, null, false);
                Build.Mesh(Meshes.Limb(Fore, 0.042f, 0.03f), fore[i], Vector3.zero, coach ? skinM : ball ? shirt : skinM, default, null, true);
                if (ball) Build.Mesh(Meshes.Limb(Fore * 0.35f, 0.034f, 0.032f), fore[i], new Vector3(0, 0, Fore * 0.65f), skinM, default, null, false); // wrists out of the sleeves
                if (coach) Build.Mesh(Meshes.Limb(Upper * 0.6f, 0.046f, 0.044f), upper[i], new Vector3(0, 0, Upper * 0.4f), skinM, default, null, false);
                // hand: palm and fingers in one rounded block, a thumb; batting gloves in team colours
                handT[i] = Build.Empty("Hand", transform, Vector3.zero);
                var handM = ball ? Mat.Lit(Color.Lerp(jersey, Color.white, 0.5f), 0.35f, 0f, Surf.Leather, 8f) : skinM;
                Build.Mesh(Meshes.RoundedBox(new Vector3(0.075f, 0.04f, 0.1f), 0.019f), handT[i], new Vector3(0, 0, 0.005f), handM, default, null, true);
                Build.Mesh(Meshes.Limb(0.045f, 0.015f, 0.012f), handT[i], new Vector3(-sg * 0.03f, 0.008f, -0.025f), handM, new Vector3(-20, -sg * 35f, 0), null, false);
                if (ball) Build.Mesh(Meshes.RoundedBox(new Vector3(0.08f, 0.045f, 0.03f), 0.012f), handT[i], new Vector3(0, 0, -0.04f), Mat.Lit(jersey * 0.6f, 0.3f), default, null, false); // cuff
                // legs
                thigh[i] = Build.Empty("Thigh", transform, Vector3.zero);
                shin[i] = Build.Empty("Shin", transform, Vector3.zero);
                Build.Mesh(Meshes.Limb(Thigh, 0.078f, 0.058f), thigh[i], Vector3.zero, hoops ? skinM : pants, default, null, true);
                if (hoops)
                {
                    // long shorts over the thigh, white socks over the calf
                    Build.Mesh(Meshes.Limb(Thigh * 0.8f, 0.098f, 0.09f), thigh[i], Vector3.zero, pants, default, null, true);
                    Build.Mesh(Meshes.Torus(0.09f, 0.008f, 16, 4), thigh[i], new Vector3(0, 0, Thigh * 0.8f), trim, new Vector3(90, 0, 0), null, false);
                }
                Build.Mesh(Meshes.Limb(Shin, 0.052f, 0.04f), shin[i], Vector3.zero, hoops ? skinM : pants, default, null, true);
                if (hoops) Build.Mesh(Meshes.Limb(Shin * 0.38f, 0.046f, 0.043f), shin[i], new Vector3(0, 0, Shin * 0.62f), white, default, null, false);
                if (ball) Build.Mesh(Meshes.Limb(Shin * 0.5f, 0.05f, 0.043f), shin[i], new Vector3(0, 0, Shin * 0.5f), shirt, default, null, false); // high socks
                // shoes: upper, sole, a high-top collar for basketball
                footT[i] = Build.Empty("Foot", transform, Vector3.zero);
                Build.Mesh(Meshes.RoundedBox(new Vector3(0.1f, 0.075f, 0.27f), 0.034f), footT[i], new Vector3(0, 0.045f, 0.05f), shoe, default, null, true);
                Build.Mesh(Meshes.RoundedBox(new Vector3(0.106f, 0.022f, 0.28f), 0.01f), footT[i], new Vector3(0, 0.011f, 0.05f), sole, default, null, false);
                if (hoops) Build.Mesh(Meshes.Lathe(new[] { new Vector2(0.055f, 0f), new Vector2(0.052f, 0.07f), new Vector2(0.048f, 0.075f) }, 14), footT[i], new Vector3(0, 0.06f, -0.03f), shoe, default, new Vector3(1f, 1f, 1.15f), false);
                if (hoops) Build.Mesh(Meshes.RoundedBox(new Vector3(0.006f, 0.03f, 0.1f), 0.003f), footT[i], new Vector3(sg * 0.051f, 0.05f, 0.06f), Mat.Lit(jersey, 0.4f), new Vector3(0, 0, 0), null, false); // stripe
            }
            // a soft contact shadow under the body (the sun casts the real one; this grounds it everywhere)
            blob = Art.Blob(transform, Vector3.zero, new Vector2(0.75f, 0.6f), 0.45f).transform;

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
            lastHome = Geo.Flat(feet); moveVel = Vector3.zero;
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

            // standing head height, learned from the pose itself: it follows slow drift (bob, posture) but not
            // crouches or jumps, so the legs can be sized to this body and stay nearly straight when standing
            if (standH < 0f) standH = Mathf.Clamp(headPos.y, 1.2f, 2.0f);
            else if (Mathf.Abs(headPos.y - standH) < 0.12f) standH = Mathf.MoveTowards(standH, Mathf.Clamp(headPos.y, 1.2f, 2.0f), dt * 0.08f);

            headT.SetPositionAndRotation(headPos, headRot);
            var neckBase = headPos + Vector3.down * 0.17f + body * new Vector3(0, 0, -0.03f);
            float crouch = Mathf.Clamp(standH - headPos.y, 0f, 0.6f);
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

            // legs sized to this body: hip joint to ankle when standing tall, plus a little so the knees stay soft
            // (the hip joint sits 0.75 + 0.06 m under the head; the ankle 0.08 m above the floor)
            float legLen = Mathf.Clamp(standH - 0.89f + 0.015f, 0.55f, 1.05f);
            float legScale = legLen / (Thigh + Shin);
            for (int i = 0; i < 2; i++) { thigh[i].localScale = shin[i].localScale = new Vector3(1f, 1f, legScale); }

            // feet: plant under the body, step when it drifts or turns away from them. A forward lean moves the hips
            // forward but not the weight much, so home is between hips and neck. In the air, the feet come up.
            var hipFlat = Geo.Flat(hip);
            var homeC = Geo.Flat(Vector3.Lerp(hip, neckBase, 0.5f));
            float hipJY = hip.y - 0.06f;
            // a real jump only: small rises (walk bob, going up on the toes) just straighten the legs
            float airborne = hipJY - 0.08f - legLen - 0.06f;
            // body velocity on the floor, so steps land where the body is going rather than where it was
            if ((homeC - lastHome).magnitude > 0.5f) moveVel = Vector3.zero; // a teleport, not a run
            else if (dt > 1e-4f) moveVel = Vector3.Lerp(moveVel, (homeC - lastHome) / dt, 1f - Mathf.Exp(-dt * 10f));
            lastHome = homeC;
            if (moveVel.magnitude > 3f) moveVel = moveVel.normalized * 3f;
            for (int i = 0; i < 2; i++)
            {
                float sg = i == 0 ? -1f : 1f;
                var home = homeC + body * new Vector3(sg * 0.13f, 0, 0.02f);
                if (airborne > 0f)
                {
                    // off the ground: feet hang under the hips (slightly tucked), and land where they are
                    var hipJi = pelvisT.TransformPoint(new Vector3(sg * 0.1f, -0.06f, 0));
                    var hang = Geo.Flat(hipJi) + Vector3.up * (airborne + 0.07f) + body * new Vector3(sg * 0.02f, 0, -0.05f * (1 + i));
                    footPos[i] = Vector3.Lerp(footPos[i], hang, 1f - Mathf.Exp(-dt * 25f));
                    footFrom[i] = footTo[i] = footPos[i];
                    footT01[i] = 1f;
                    wasAirborne = true;
                }
                else if (footPos[i].y > 0f && footT01[i] >= 1f)
                {
                    footPos[i].y = Mathf.Max(0f, footPos[i].y - dt * 3f);
                    if (footPos[i].y <= 0f && wasAirborne) { Sfx.Step(footPos[i], 0.25f); }
                }
                if (airborne <= 0f && footT01[i] >= 1f && footT01[1 - i] >= 1f && footPos[i].y <= 0f && (footPos[i] - home).magnitude > 0.22f)
                {
                    footFrom[i] = footPos[i];
                    footTo[i] = home + (home - footPos[i]).normalized * 0.05f + moveVel * 0.3f;
                    footT01[i] = 0f;
                }
                if (footT01[i] < 1f)
                {
                    footT01[i] = Mathf.Min(1f, footT01[i] + dt / (moveVel.magnitude > 0.5f ? 0.22f : 0.28f));
                    float u = Geo.Smooth(footT01[i]);
                    footPos[i] = Vector3.Lerp(footFrom[i], footTo[i], u) + Vector3.up * Mathf.Sin(u * Mathf.PI) * 0.08f;
                    if (footT01[i] >= 1f) { footPos[i].y = 0f; Sfx.Step(footPos[i], 0.15f); }
                }
                footT[i].SetPositionAndRotation(footPos[i], body * Quaternion.Euler(0, sg * 8f, 0));
                var hipJ = pelvisT.TransformPoint(new Vector3(sg * 0.1f, -0.06f, 0));
                Geo.TwoBone(thigh[i], shin[i], hipJ, footPos[i] + Vector3.up * 0.08f, body * Vector3.forward, Thigh * legScale, Shin * legScale);
            }
            if (airborne <= 0f && footPos[0].y <= 0f && footPos[1].y <= 0f) wasAirborne = false;

            blob.SetPositionAndRotation(new Vector3(hipFlat.x, 0.012f, hipFlat.z), Quaternion.Euler(90, bodyYaw, 0));

            // name tag floats above the head and faces the viewer
            nameRoot.position = headPos + Vector3.up * 0.38f;
            var cam = Camera.main;
            if (cam != null) Build.FaceCamera(nameRoot, cam);
        }
    }
}
