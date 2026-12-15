using UnityEngine;

namespace Breakpoint
{
    /// <summary>
    /// The two demo bosses. Both are original designs: fully armored, faceless guardians built from
    /// procedural meshes on a procedural rig. In production the meshes would come from an artist or an
    /// AI 3D-asset tool and the joints from a skinned skeleton; the pose and combat data stay the same.
    /// </summary>
    public static partial class Bosses
    {
        public const int Count = 10;

        public static readonly string[] Names =
        {
            "THE BELL WARDEN", "THE MOONLIT LANCER", "THE ASHEN RONIN", "THE FROSTBOUND ABBESS", "THE IRON MAW",
            "THE VERMILION WIDOW", "THE BAMBOO SHADE", "THE STORM HERALD", "THE JADE SENTINEL", "THE HOLLOW SHOGUN",
        };
        public static readonly string[] Subtitles =
        {
            "Slow, heavy, and hits like a falling bell", "Three quick jabs, then the long thrust", "Fast hands. Don't blink.",
            "Her staff reaches further than it looks", "One hit from that hammer hurts", "Keeps you at the end of her naginata",
            "The fastest of the ten, and the easiest to break", "Gets back up once. Save a drink.",
            "Patient. She waits for you to swing first.", "The last gate. Nobody's inside the armor.",
        };
        /// <summary>Each guardian's color: its gate in the hall, and the glow of its arena's entrance barrier.</summary>
        public static readonly Color[] GateColors =
        {
            new Color(1f, 0.5f, 0.18f), new Color(0.4f, 0.65f, 1f), new Color(0.95f, 0.9f, 0.82f), new Color(0.5f, 0.95f, 1f),
            new Color(1f, 0.2f, 0.1f), new Color(1f, 0.3f, 0.6f), new Color(0.75f, 0.6f, 1f), new Color(1f, 0.88f, 0.3f),
            new Color(0.3f, 1f, 0.6f), new Color(0.6f, 0.15f, 1f),
        };

        public static Boss Create(int index, Transform parent) =>
            index == 0 ? BellWarden(parent) : index == 1 ? MoonlitLancer(parent) : Forge(Guardians[index - 2], index, parent);

        static Pose P(float az, float r, float h, float pitch, float yaw = 0, float roll = 0,
            float twist = 0, float lean = 0, float side = 0, float crouch = 0, float stride = 0, float release = 0)
            => Pose.Make(az, r, h, pitch, yaw, roll, twist, lean, side, crouch, stride, release);

        static Boss NewBoss(Transform parent, string name)
        {
            var go = new GameObject(name);
            go.transform.SetParent(parent, false);
            var b = go.AddComponent<Boss>();
            b.body = go.AddComponent<Body>();
            return b;
        }

        static GameObject M(Mesh mesh, Transform parent, Vector3 pos, Material mat, Vector3 euler = default, Vector3? scale = null)
            => Build.Mesh(mesh, parent, pos, mat, euler, scale);

        static Material TwoSided(Material m)
        {
            m.SetFloat("_Cull", 0f);
            m.doubleSidedGI = true;
            return m;
        }

        static Transform Dangling(Transform parent, Vector3 pos, Vector3 euler, float stiffness = 9f, float limit = 30f)
        {
            var t = Build.Empty("Dangle", parent, pos, euler);
            var d = t.gameObject.AddComponent<Dangle>();
            d.stiffness = stiffness;
            d.limit = limit;
            return t;
        }

        /// <summary>A ring of hanging armor plates around the hips (they swing as the body moves).</summary>
        static void Skirt(Transform pelvis, int count, float radius, Vector3 plate, Material mat, Material trim, float y)
        {
            for (int i = 0; i < count; i++)
            {
                // evenly around the hips, starting at the front
                float a = i * 360f / count;
                var dir = Quaternion.Euler(0, a, 0) * Vector3.forward;
                var pv = Dangling(pelvis, dir * radius + Vector3.up * y, default, 7f, 28f);
                pv.localRotation = Quaternion.LookRotation(dir) * Quaternion.Euler(-8f, 0, 0);
                M(Meshes.Plate(plate.x, plate.y, 0.05f, plate.z), pv, new Vector3(0, -plate.y * 0.5f, 0.01f), mat);
                if (trim != null) M(Meshes.RoundedBox(new Vector3(plate.x * 0.98f, 0.035f, plate.z * 1.6f), 0.012f), pv, new Vector3(0, -plate.y + 0.02f, 0.012f), trim);
            }
        }

        /// <summary>Layered shoulder guard on the chest joint.</summary>
        static void Pauldron(Transform chest, float sgn, Vector3 at, float width, float height, int layers, Material a, Material b, float tilt)
        {
            var pv = Dangling(chest, new Vector3(sgn * at.x, at.y, at.z), new Vector3(0, 0, -sgn * tilt), 14f, 12f);
            for (int k = 0; k < layers; k++)
            {
                var plate = M(Meshes.Plate(width + 0.04f * k, height, 0.1f, 0.035f), pv, new Vector3(sgn * 0.02f * k, -height * 0.62f * k, 0), k % 2 == 0 ? a : b, new Vector3(0, sgn * 90f, 0));
                plate.name = "Pauldron";
            }
            M(Meshes.Lathe(new[] { new Vector2(0.001f, 0.1f), new Vector2(0.08f, 0.09f), new Vector2(0.15f, 0.04f), new Vector2(0.17f, -0.02f) }, 16), pv,
                new Vector3(sgn * -0.03f, 0.02f, 0), a, default, new Vector3(width / 0.34f, 1f, 1.1f));
        }

        // ==============================================================================================
        // Boss 1: THE BELL WARDEN. A hulking temple guardian, head sealed in a bronze bell, swinging a
        // bell-headed iron club. Slow, heavy, readable. Teaches deflect timing, delays, and ducking.
        // ==============================================================================================
        static Boss BellWarden(Transform parent)
        {
            var b = NewBoss(parent, "BellWarden");
            b.title = Names[0];
            b.subtitle = Subtitles[0];
            b.lives = 1;
            b.maxHp = 140; b.maxPosture = 110; b.postureRegen = 9;
            b.moveSpeed = 1.4f; b.runSpeed = 3.4f; b.turnSpeed = 130; b.preferredRange = 3.0f; b.radius = 0.95f; b.height = 3.0f;
            b.blockPosture = 6; b.hitDamage = 10;

            var body = b.body;
            body.hipH = 1.2f; body.thigh = 0.6f; body.shin = 0.6f; body.torso = 0.85f; body.neckLen = 0.2f;
            body.shoulderW = 0.44f; body.shoulderY = 0.08f; body.hipW = 0.2f; body.upper = 0.52f; body.fore = 0.5f; body.offHand = 0.3f;
            body.stanceW = 0.32f; body.stepThreshold = 0.42f; body.stepTime = 0.42f; body.stepLift = 0.16f; body.heavyFeet = true;
            body.Rig();

            var bronze = Mat.Lit(new Color(0.3f, 0.22f, 0.13f), 0.5f, 0.8f, Surf.Bronze, 1.5f);
            var iron = Mat.Lit(new Color(0.15f, 0.15f, 0.16f), 0.5f, 0.85f, Surf.Metal, 1.5f);
            var lacquer = Mat.Lit(new Color(0.2f, 0.03f, 0.025f), 0.62f, 0f, Surf.Lacquer, 1f);
            var mail = Mat.Lit(new Color(0.14f, 0.13f, 0.13f), 0.45f, 0.7f, Surf.Metal, 4f, 1.6f);
            var cloth = TwoSided(Mat.Cloth(new Color(0.2f, 0.04f, 0.035f)));
            var dark = Mat.Cloth(new Color(0.09f, 0.08f, 0.08f));
            var rope = Mat.Lit(new Color(0.72f, 0.62f, 0.42f), 0.1f, 0f, Surf.Rope, 3f);
            var paper = TwoSided(Mat.Cloth(new Color(0.92f, 0.9f, 0.84f), Surf.Paper, 1f));
            var leather = Mat.Lit(new Color(0.13f, 0.09f, 0.07f), 0.35f, 0f, Surf.Leather, 2f);
            b.eyeColor = new Color(1f, 0.6f, 0.2f);
            b.eyeColorPhase2 = new Color(1f, 0.2f, 0.08f);
            b.eyeMat = Mat.Glow(b.eyeColor, 2.5f, shared: false);
            b.weaponIdle = new Color(0.9f, 0.55f, 0.2f) * 0.08f;
            b.weaponMat = Mat.Glow(new Color(0.9f, 0.55f, 0.2f), 0.08f, shared: false, smooth: 0.7f, metal: 0.9f);
            b.weaponMat.SetColor("_BaseColor", new Color(0.36f, 0.26f, 0.14f));
            b.weaponMat.SetTexture("_BumpMap", Tex.Normal(Surf.Bronze));
            b.weaponMat.SetTexture("_BaseMap", Tex.Albedo(Surf.Bronze));
            b.trailColor = new Color(1f, 0.8f, 0.55f, 0.55f);

            // ---- pelvis: rope belt with paper streamers, lacquered plate skirt
            var pelvis = body.pelvis;
            M(Meshes.RoundedBox(new Vector3(0.7f, 0.36f, 0.5f), 0.12f), pelvis, new Vector3(0, -0.02f, 0), dark);
            M(Meshes.Torus(0.39f, 0.045f, 28, 10), pelvis, new Vector3(0, 0.12f, 0), rope, default, new Vector3(1f, 1f, 0.78f));
            Skirt(pelvis, 8, 0.36f, new Vector3(0.32f, 0.5f, 0.03f), lacquer, bronze, 0.08f);

            // ---- spine and chest
            M(Meshes.RoundedBox(new Vector3(0.66f, 0.46f, 0.46f), 0.16f), body.spine, new Vector3(0, 0.05f, 0), mail);
            var chest = body.chest;
            M(Meshes.RoundedBox(new Vector3(1.0f, 0.72f, 0.62f), 0.2f), chest, new Vector3(0, -0.18f, -0.02f), bronze);
            M(Meshes.Plate(0.82f, 0.56f, 0.12f, 0.06f), chest, new Vector3(0, -0.16f, 0.29f), lacquer, new Vector3(-6, 0, 0));
            M(Meshes.Torus(0.11f, 0.022f, 24, 8), chest, new Vector3(0, -0.12f, 0.34f), bronze, new Vector3(90, 0, 0));
            M(Meshes.Lathe(new[] { new Vector2(0.24f, -0.05f), new Vector2(0.3f, 0.06f), new Vector2(0.22f, 0.16f) }, 20), chest, new Vector3(0, 0.12f, 0), iron); // gorget
            M(Meshes.Torus(0.32f, 0.05f, 24, 8), chest, new Vector3(0, -0.02f, -0.36f), rope, new Vector3(75, 0, 0)); // shimenawa ring on the back
            Pauldron(chest, -1f, new Vector3(0.56f, 0.12f, 0f), 0.42f, 0.2f, 3, lacquer, bronze, 26f);
            Pauldron(chest, 1f, new Vector3(0.56f, 0.12f, 0f), 0.42f, 0.2f, 3, lacquer, bronze, 26f);

            // ---- head: sealed in a temple bell
            var head = body.head;
            var bell = new[]
            {
                new Vector2(0.31f, -0.26f), new Vector2(0.3f, -0.2f), new Vector2(0.26f, -0.05f), new Vector2(0.24f, 0.12f),
                new Vector2(0.22f, 0.24f), new Vector2(0.16f, 0.32f), new Vector2(0.07f, 0.355f), new Vector2(0.001f, 0.36f),
            };
            M(Meshes.Lathe(bell, 28), head, new Vector3(0, 0.08f, 0), bronze);
            M(Meshes.Torus(0.305f, 0.028f, 28, 8), head, new Vector3(0, -0.17f, 0), bronze);
            M(Meshes.Torus(0.245f, 0.014f, 28, 6), head, new Vector3(0, 0.14f, 0), bronze);
            M(Meshes.Torus(0.075f, 0.025f, 16, 8), head, new Vector3(0, 0.47f, 0), iron, new Vector3(0, 0, 90));
            for (int row = 0; row < 2; row++)
            for (int i = 0; i < 8; i++)
            {
                float a = i * 45f + 22.5f + row * 22.5f;
                if (Mathf.Abs(Mathf.DeltaAngle(a, 0)) < 30f) continue; // keep the face clear for the slit
                var d = Quaternion.Euler(0, a, 0) * Vector3.forward;
                float y = 0.2f + row * 0.1f;
                M(Meshes.Lathe(new[] { new Vector2(0.025f, 0f), new Vector2(0.02f, 0.02f), new Vector2(0.001f, 0.03f) }, 8), head,
                    d * (0.255f - row * 0.03f) + Vector3.up * y, bronze, Quaternion.LookRotation(Vector3.up, -d).eulerAngles + new Vector3(90, 0, 0));
            }
            M(Meshes.RoundedBox(new Vector3(0.34f, 0.08f, 0.06f), 0.025f), head, new Vector3(0, 0.02f, 0.235f), iron);
            M(Meshes.RoundedBox(new Vector3(0.24f, 0.016f, 0.03f), 0.007f), head, new Vector3(0, 0.02f, 0.258f), b.eyeMat);
            M(Meshes.Lathe(new[] { new Vector2(0.26f, -0.18f), new Vector2(0.3f, -0.3f), new Vector2(0.34f, -0.36f) }, 20), head, Vector3.zero, Mat.Cloth(new Color(0.07f, 0.065f, 0.065f), Surf.Metal, 4f));

            // ---- arms
            for (int i = 0; i < 2; i++)
            {
                M(Meshes.Limb(body.upper, 0.14f, 0.12f), body.upperArm[i], Vector3.zero, mail);
                M(Meshes.Lathe(new[] { new Vector2(0.15f, 0.1f), new Vector2(0.165f, 0.25f), new Vector2(0.15f, 0.4f) }, 16, true), body.upperArm[i], Vector3.zero, lacquer);
                M(Meshes.Limb(body.fore, 0.12f, 0.1f), body.foreArm[i], Vector3.zero, mail);
                M(Meshes.Lathe(new[] { new Vector2(0.125f, 0.08f), new Vector2(0.15f, 0.22f), new Vector2(0.135f, 0.44f), new Vector2(0.12f, 0.46f) }, 16, true), body.foreArm[i], Vector3.zero, bronze);
                M(Meshes.Lathe(new[] { new Vector2(0.001f, -0.13f), new Vector2(0.1f, -0.1f), new Vector2(0.135f, 0f), new Vector2(0.1f, 0.1f), new Vector2(0.001f, 0.13f) }, 14, true), body.foreArm[i], Vector3.zero, iron); // elbow cop
                M(Meshes.RoundedBox(new Vector3(0.16f, 0.14f, 0.18f), 0.05f), body.hand[i], new Vector3(0, 0, 0), iron);
            }

            // ---- legs
            for (int i = 0; i < 2; i++)
            {
                M(Meshes.Lathe(new[] { new Vector2(0.17f, -0.05f), new Vector2(0.22f, 0.15f), new Vector2(0.21f, 0.4f), new Vector2(0.15f, 0.6f) }, 18, true), body.thighT[i], Vector3.zero, cloth);
                M(Meshes.Limb(body.shin, 0.12f, 0.1f), body.shinT[i], Vector3.zero, mail);
                M(Meshes.Lathe(new[] { new Vector2(0.12f, 0.06f), new Vector2(0.145f, 0.28f), new Vector2(0.125f, 0.5f), new Vector2(0.14f, 0.56f) }, 16, true), body.shinT[i], Vector3.zero, bronze);
                M(Meshes.Lathe(new[] { new Vector2(0.001f, -0.14f), new Vector2(0.12f, -0.1f), new Vector2(0.15f, 0f), new Vector2(0.11f, 0.1f), new Vector2(0.001f, 0.13f) }, 14, true), body.shinT[i], Vector3.zero, bronze); // knee
                M(Meshes.RoundedBox(new Vector3(0.24f, 0.14f, 0.4f), 0.06f), body.foot[i], new Vector3(0, -0.02f, 0.08f), iron);
            }

            // ---- weapon: a bell-headed iron club, held two-handed
            var w = body.weapon;
            M(Meshes.Lathe(new[] { new Vector2(0.05f, -0.44f), new Vector2(0.055f, -0.4f), new Vector2(0.048f, 0.35f), new Vector2(0.065f, 0.4f) }, 12, true), w, Vector3.zero, leather);
            M(Meshes.Torus(0.06f, 0.02f, 16, 6), w, new Vector3(0, 0, -0.46f), iron, new Vector3(90, 0, 0));
            M(Meshes.Lathe(new[] { new Vector2(0.07f, 0.4f), new Vector2(0.1f, 0.6f), new Vector2(0.13f, 1.15f), new Vector2(0.12f, 1.25f) }, 14, true), w, Vector3.zero, iron);
            for (int ring = 0; ring < 3; ring++)
            for (int k = 0; k < 6; k++)
            {
                float a = k * 60f + ring * 30f;
                float z = 0.7f + ring * 0.18f;
                float rr = Mathf.Lerp(0.1f, 0.13f, (z - 0.6f) / 0.55f);
                var d = Quaternion.Euler(0, 0, a) * Vector3.up;
                M(Meshes.Lathe(new[] { new Vector2(0.03f, 0f), new Vector2(0.02f, 0.035f), new Vector2(0.001f, 0.05f) }, 6), w, d * rr + Vector3.forward * z, iron,
                    Quaternion.LookRotation(Vector3.forward, d).eulerAngles);
            }
            M(Meshes.Lathe(new[] { new Vector2(0.11f, 1.2f), new Vector2(0.16f, 1.25f), new Vector2(0.18f, 1.4f), new Vector2(0.15f, 1.52f), new Vector2(0.06f, 1.58f), new Vector2(0.001f, 1.6f) }, 24, true), w, Vector3.zero, b.weaponMat);
            M(Meshes.Torus(0.17f, 0.016f, 24, 6), w, new Vector3(0, 0, 1.3f), b.weaponMat, new Vector3(90, 0, 0));
            b.weaponBase = Build.Empty("Base", w, new Vector3(0, 0, 0.5f));
            b.weaponTip = Build.Empty("Tip", w, new Vector3(0, 0, 1.55f));

            // ---- cloth: tabard and paper streamers (verlet ribbons)
            var tabard = Ribbon.Create(pelvis, new Vector3(0, 0.08f, 0.33f), cloth, 9, 0.1f, 0.4f);
            tabard.transform.SetParent(parent, false);
            tabard.taper = 0.8f;
            tabard.collide = p => PushOut(p, body.pelvis, 0.36f);
            var back = Ribbon.Create(pelvis, new Vector3(0, 0.1f, -0.33f), cloth, 10, 0.11f, 0.46f);
            back.transform.SetParent(parent, false);
            back.taper = 0.85f;
            back.collide = p => PushOut(p, body.pelvis, 0.36f, true);
            foreach (var x in new[] { -0.3f, -0.12f, 0.12f, 0.3f })
            {
                var s = Ribbon.Create(pelvis, new Vector3(x, 0.1f, 0.36f), paper, 5, 0.06f, 0.07f);
                s.transform.SetParent(parent, false);
                s.taper = 1f;
            }

            // ---- poses
            b.ready = P(18, 0.55f, 1.4f, 55, 0, 0, twist: -10, lean: 6, crouch: 0.1f, stride: 0.28f);
            b.guard = P(6, 0.6f, 1.55f, 72, 0, 0, twist: -4, lean: 9, crouch: 0.14f, stride: 0.32f);
            b.kneel = P(32, 0.62f, 0.95f, -62, 0, 0, twist: 10, lean: 38, side: 6, crouch: 0.48f, stride: 0.55f, release: 0.7f);
            b.rise = P(22, 0.6f, 1.15f, -35, 0, 0, twist: 4, lean: 20, crouch: 0.3f, stride: 0.42f, release: 0.4f);
            b.challenge = P(42, 0.45f, 2.45f, 100, 10, 0, twist: 18, lean: -16, crouch: 0.14f, stride: 0.42f, release: 0.95f);

            // ---- attacks
            var slam = new AttackDef
            {
                name = "Tolling Slam", windup = 1.0f, active = 0.34f, impactAt = 0.55f, recovery = 1.15f,
                damage = 26, posture = 30, deflectPosture = 22, maxRange = 3.6f, reach = 3.9f, arc = 40, lunge = 0.7f, heavy = true, sound = 1,
                anticip = P(4, 0.25f, 2.65f, 145, 0, 0, twist: 6, lean: -14, crouch: 0.05f, stride: 0.36f),
                contact = P(0, 0.88f, 0.95f, -35, 0, 0, twist: -2, lean: 30, crouch: 0.34f, stride: 0.58f),
                follow = P(-4, 0.88f, 0.55f, -58, 0, 0, twist: -4, lean: 34, crouch: 0.4f, stride: 0.58f),
            };
            var delayed = new AttackDef
            {
                name = "Held Toll", windup = 0.85f, hold = 0.7f, active = 0.32f, impactAt = 0.55f, recovery = 1.1f,
                damage = 26, posture = 30, deflectPosture = 24, maxRange = 3.6f, reach = 3.9f, arc = 40, lunge = 0.7f, heavy = true, sound = 1, weight = 0.7f,
                anticip = P(55, 0.3f, 2.45f, 160, 25, 0, twist: 32, lean: -10, side: -6, crouch: 0.1f, stride: 0.38f),
                contact = slam.contact,
                follow = slam.follow,
            };
            var swing = new AttackDef
            {
                name = "Swing", windup = 0.75f, active = 0.3f, impactAt = 0.5f, recovery = 0.85f,
                damage = 20, posture = 24, deflectPosture = 18, maxRange = 3.4f, reach = 3.7f, arc = 75, lunge = 0.45f, sound = 1,
                anticip = P(112, 0.55f, 1.65f, 12, 38, -90, twist: 48, lean: 0, side: -8, crouch: 0.16f, stride: 0.3f),
                contact = P(0, 0.8f, 1.5f, 5, -5, -90, twist: 0, lean: 10, crouch: 0.2f, stride: 0.46f),
                follow = P(-98, 0.6f, 1.3f, -6, -42, -90, twist: -48, lean: 10, side: 6, crouch: 0.2f, stride: 0.46f),
            };
            var backswing = new AttackDef
            {
                name = "Backswing", windup = 0.42f, active = 0.28f, impactAt = 0.5f, recovery = 0.9f,
                damage = 18, posture = 22, deflectPosture = 16, maxRange = 3.4f, reach = 3.7f, arc = 75, lunge = 0.35f, sound = 1, weight = 0,
                anticip = P(-112, 0.5f, 1.6f, 14, -38, 90, twist: -52, crouch: 0.18f, stride: 0.36f, release: 0.25f),
                contact = P(0, 0.8f, 1.55f, 5, 5, 90, twist: 0, lean: 8, crouch: 0.2f, stride: 0.46f),
                follow = P(98, 0.55f, 1.65f, 10, 42, 90, twist: 46, crouch: 0.18f, stride: 0.4f),
            };
            var sweep = new AttackDef
            {
                name = "Bell Sweep", kind = AttackKind.PerilousSweep, windup = 1.15f, active = 0.4f, impactAt = 0.5f, recovery = 1.3f,
                damage = 32, posture = 40, maxRange = 3.8f, reach = 4.1f, arc = 110, lunge = 0.3f, sound = 1, weight = 0.8f,
                anticip = P(135, 0.5f, 1.75f, 6, 45, -90, twist: 62, lean: -6, side: -10, crouch: 0.24f, stride: 0.46f),
                contact = P(0, 0.9f, 1.65f, 0, -10, -90, twist: 0, crouch: 0.3f, stride: 0.56f),
                follow = P(-140, 0.6f, 1.65f, 0, -48, -90, twist: -66, crouch: 0.28f, stride: 0.5f),
            };
            var leap = new AttackDef
            {
                name = "Bellquake", windup = 0.9f, active = 0.55f, impactAt = 0.62f, recovery = 1.2f,
                damage = 24, posture = 30, deflectPosture = 24, minRange = 4.2f, maxRange = 8.5f, reach = 3.2f, arc = 60, lunge = 3.8f, hop = 1.0f, heavy = true, sound = 1,
                anticip = P(10, 0.3f, 2.2f, 130, 0, 0, twist: 4, lean: 18, crouch: 0.4f, stride: 0.3f),
                contact = slam.contact,
                follow = slam.follow,
            };
            swing.next = backswing; swing.nextChance = 0.55f;
            backswing.next = slam; backswing.nextChance = 0.35f;
            b.attacks.Add(slam);
            b.attacks.Add(delayed);
            b.attacks.Add(swing);
            b.attacks.Add(backswing);
            b.attacks.Add(sweep);
            b.attacks.Add(leap);
            b.counter = new AttackDef
            {
                name = "Shove", windup = 0.35f, active = 0.2f, impactAt = 0.5f, recovery = 0.7f,
                damage = 12, posture = 30, deflectPosture = 12, reach = 2.8f, arc = 70, lunge = 0.6f, sound = 1,
                anticip = P(10, 0.3f, 1.7f, 80, 0, 0, twist: 12, lean: -6, crouch: 0.12f, stride: 0.3f),
                contact = P(0, 0.85f, 1.65f, 82, 0, 0, twist: -6, lean: 16, crouch: 0.16f, stride: 0.5f),
                follow = P(0, 0.8f, 1.6f, 80, 0, 0, twist: -4, lean: 14, crouch: 0.16f, stride: 0.5f),
            };

            b.FinishRig();
            return b;
        }

        // ==============================================================================================
        // Boss 2: THE MOONLIT LANCER. A swift spear duelist in midnight lacquer, crescent-crested.
        // Two lives. Fast jab strings, a delayed overhead feint, a lunging thrust you must sidestep,
        // a leaping plunge to close distance, and in its second life a sweeping reap you must duck.
        // ==============================================================================================
        static Boss MoonlitLancer(Transform parent)
        {
            var b = NewBoss(parent, "MoonlitLancer");
            b.title = Names[1];
            b.subtitle = Subtitles[1];
            b.lives = 2;
            b.maxHp = 110; b.maxPosture = 95; b.postureRegen = 12;
            b.moveSpeed = 2.2f; b.runSpeed = 5f; b.turnSpeed = 260; b.preferredRange = 3.4f; b.radius = 0.7f; b.height = 2.3f;
            b.blockPosture = 5; b.hitDamage = 9; b.woodFloor = true;

            var body = b.body;
            body.hipH = 1.02f; body.thigh = 0.5f; body.shin = 0.5f; body.torso = 0.66f; body.neckLen = 0.16f;
            body.shoulderW = 0.24f; body.shoulderY = 0.05f; body.hipW = 0.12f; body.upper = 0.34f; body.fore = 0.32f; body.offHand = -0.55f;
            body.stanceW = 0.2f; body.stepThreshold = 0.3f; body.stepTime = 0.24f; body.stepLift = 0.12f;
            body.Rig();

            var navy = Mat.Lit(new Color(0.05f, 0.07f, 0.15f), 0.7f, 0f, Surf.Lacquer, 1f);
            var navy2 = Mat.Cloth(new Color(0.05f, 0.07f, 0.15f), Surf.Lacquer, 1f);
            var silver = Mat.Lit(new Color(0.68f, 0.7f, 0.75f), 0.75f, 0.95f, Surf.Metal, 1f);
            var gold = Mat.Lit(new Color(0.7f, 0.52f, 0.24f), 0.65f, 0.95f, Surf.Bronze, 1f);
            var goldGlow = TwoSided(Mat.Glow(new Color(0.95f, 0.8f, 0.45f), 0.6f, shared: false, smooth: 0.7f, metal: 0.9f));
            var mail = Mat.Lit(new Color(0.1f, 0.1f, 0.12f), 0.45f, 0.7f, Surf.Metal, 4f, 1.6f);
            var hakama = TwoSided(Mat.Cloth(new Color(0.1f, 0.1f, 0.14f)));
            var scarf = TwoSided(Mat.Cloth(new Color(0.78f, 0.8f, 0.86f)));
            var wood = Mat.Lit(new Color(0.12f, 0.07f, 0.05f), 0.5f, 0f, Surf.Lacquer, 1f);
            var tasselMat = TwoSided(Mat.Cloth(new Color(0.55f, 0.06f, 0.06f)));
            b.eyeColor = new Color(0.55f, 0.8f, 1f);
            b.eyeColorPhase2 = new Color(1f, 0.25f, 0.2f);
            b.eyeMat = Mat.Glow(b.eyeColor, 6f, shared: false);
            b.weaponIdle = new Color(0.5f, 0.7f, 1f) * 0.25f;
            b.weaponMat = Mat.Glow(new Color(0.5f, 0.7f, 1f), 0.25f, shared: false, smooth: 0.85f, metal: 0.95f);
            b.weaponMat.SetColor("_BaseColor", new Color(0.75f, 0.78f, 0.82f));
            b.trailColor = new Color(0.65f, 0.85f, 1f, 0.6f);
            b.OnPhase2 = () => Mat.SetGlow(goldGlow, new Color(1f, 0.35f, 0.2f) * 2.5f);

            // ---- pelvis
            var pelvis = body.pelvis;
            M(Meshes.RoundedBox(new Vector3(0.42f, 0.26f, 0.3f), 0.1f), pelvis, new Vector3(0, -0.02f, 0), mail);
            M(Meshes.Torus(0.21f, 0.016f, 24, 6), pelvis, new Vector3(0, 0.08f, 0), silver, default, new Vector3(1f, 1f, 0.8f));
            Skirt(pelvis, 8, 0.22f, new Vector3(0.2f, 0.4f, 0.025f), navy, silver, 0.06f);

            // ---- spine and chest
            M(Meshes.RoundedBox(new Vector3(0.38f, 0.34f, 0.28f), 0.12f), body.spine, new Vector3(0, 0.04f, 0), mail);
            var chest = body.chest;
            M(Meshes.RoundedBox(new Vector3(0.56f, 0.5f, 0.36f), 0.14f), chest, new Vector3(0, -0.17f, -0.01f), navy);
            for (int k = 0; k < 3; k++)
                M(Meshes.Plate(0.46f, 0.1f, 0.08f, 0.03f), chest, new Vector3(0, -0.06f - k * 0.11f, 0.18f), k == 1 ? silver : navy, new Vector3(-4, 0, 0));
            M(Meshes.Lathe(new[] { new Vector2(0.13f, -0.04f), new Vector2(0.17f, 0.05f), new Vector2(0.12f, 0.12f) }, 18), chest, new Vector3(0, 0.08f, 0), navy);
            Pauldron(chest, -1f, new Vector3(0.32f, 0.08f, 0f), 0.26f, 0.12f, 4, navy, silver, 30f);
            Pauldron(chest, 1f, new Vector3(0.32f, 0.08f, 0f), 0.26f, 0.12f, 4, navy, silver, 30f);

            // ---- head: kabuto-style helm, full face mask, crescent crest
            var head = body.head;
            M(Meshes.Lathe(new[] { new Vector2(0.15f, -0.04f), new Vector2(0.155f, 0.05f), new Vector2(0.135f, 0.14f), new Vector2(0.08f, 0.2f), new Vector2(0.001f, 0.215f) }, 24), head, new Vector3(0, 0.04f, 0), navy);
            for (int k = 0; k < 3; k++)
                M(Meshes.Lathe(new[] { new Vector2(0.16f + k * 0.035f, -0.01f - k * 0.05f), new Vector2(0.2f + k * 0.035f, -0.06f - k * 0.05f) }, 24), head,
                    new Vector3(0, 0.02f, -0.01f), k == 1 ? goldGlow : navy2);
            M(Meshes.Lathe(new[] { new Vector2(0.16f, 0f), new Vector2(0.21f, 0.01f), new Vector2(0.22f, 0.02f) }, 24), head, new Vector3(0, 0.03f, 0.02f), navy2, default, new Vector3(1f, 1f, 1.1f)); // brim
            M(Meshes.Crescent(0.19f, 0.06f), head, new Vector3(0, 0.33f, 0.1f), goldGlow, new Vector3(-12, 0, 0));
            M(Meshes.RoundedBox(new Vector3(0.22f, 0.2f, 0.09f), 0.04f), head, new Vector3(0, -0.04f, 0.115f), silver);
            M(Meshes.RoundedBox(new Vector3(0.16f, 0.045f, 0.02f), 0.01f), head, new Vector3(0, 0.0f, 0.163f), Mat.Lit(Color.black, 0.2f));
            M(Meshes.RoundedBox(new Vector3(0.045f, 0.016f, 0.02f), 0.006f), head, new Vector3(-0.045f, 0.0f, 0.168f), b.eyeMat, new Vector3(0, 0, -8));
            M(Meshes.RoundedBox(new Vector3(0.045f, 0.016f, 0.02f), 0.006f), head, new Vector3(0.045f, 0.0f, 0.168f), b.eyeMat, new Vector3(0, 0, 8));

            // ---- arms
            for (int i = 0; i < 2; i++)
            {
                M(Meshes.Limb(body.upper, 0.085f, 0.072f), body.upperArm[i], Vector3.zero, mail);
                M(Meshes.Limb(body.fore, 0.07f, 0.058f), body.foreArm[i], Vector3.zero, mail);
                M(Meshes.Lathe(new[] { new Vector2(0.075f, 0.06f), new Vector2(0.088f, 0.18f), new Vector2(0.075f, 0.3f) }, 14, true), body.foreArm[i], Vector3.zero, silver);
                M(Meshes.Lathe(new[] { new Vector2(0.001f, -0.08f), new Vector2(0.07f, -0.05f), new Vector2(0.085f, 0f), new Vector2(0.06f, 0.06f), new Vector2(0.001f, 0.08f) }, 12, true), body.foreArm[i], Vector3.zero, navy);
                M(Meshes.RoundedBox(new Vector3(0.09f, 0.085f, 0.11f), 0.035f), body.hand[i], Vector3.zero, navy);
            }

            // ---- legs: flowing hakama over greaves
            for (int i = 0; i < 2; i++)
            {
                M(Meshes.Lathe(new[] { new Vector2(0.11f, -0.04f), new Vector2(0.16f, 0.2f), new Vector2(0.2f, 0.45f), new Vector2(0.21f, 0.52f) }, 18, true), body.thighT[i], Vector3.zero, hakama);
                M(Meshes.Lathe(new[] { new Vector2(0.21f, -0.02f), new Vector2(0.2f, 0.12f), new Vector2(0.14f, 0.24f) }, 18, true), body.shinT[i], Vector3.zero, hakama);
                M(Meshes.Limb(body.shin, 0.075f, 0.06f), body.shinT[i], Vector3.zero, mail);
                M(Meshes.Lathe(new[] { new Vector2(0.08f, 0.2f), new Vector2(0.09f, 0.34f), new Vector2(0.075f, 0.48f) }, 14, true), body.shinT[i], Vector3.zero, navy);
                M(Meshes.RoundedBox(new Vector3(0.12f, 0.08f, 0.26f), 0.035f), body.foot[i], new Vector3(0, -0.04f, 0.06f), mail);
            }

            // ---- weapon: spear. Right hand at the grip, left hand 0.55 m further up the shaft.
            var w = body.weapon;
            M(Meshes.Lathe(new[] { new Vector2(0.024f, -1.0f), new Vector2(0.022f, 1.5f) }, 10, true), w, Vector3.zero, wood);
            M(Meshes.Lathe(new[] { new Vector2(0.001f, -1.08f), new Vector2(0.03f, -1.04f), new Vector2(0.028f, -0.94f) }, 10, true), w, Vector3.zero, silver);
            M(Meshes.Lathe(new[] { new Vector2(0.03f, 1.42f), new Vector2(0.032f, 1.52f), new Vector2(0.02f, 1.56f) }, 12, true), w, Vector3.zero, gold);
            M(Meshes.Crescent(0.11f, 0.03f), w, new Vector3(0, -0.02f, 1.53f), goldGlow, new Vector3(-90, 0, 0));
            M(Meshes.SpearHead(0.52f, 0.1f, 0.03f), w, new Vector3(0, 0, 1.54f), b.weaponMat);
            for (int k = 0; k < 4; k++)
                M(Meshes.Torus(0.026f, 0.006f, 12, 4), w, new Vector3(0, 0, -0.1f + k * 0.08f), gold, new Vector3(90, 0, 0));
            b.weaponBase = Build.Empty("Base", w, new Vector3(0, 0, 1.0f));
            b.weaponTip = Build.Empty("Tip", w, new Vector3(0, 0, 2.05f));
            var tassel = Ribbon.Create(w, new Vector3(0, 0, 1.45f), tasselMat, 5, 0.06f, 0.06f);
            tassel.transform.SetParent(parent, false);
            tassel.taper = 0.3f;

            // ---- scarf streaming from the neck
            for (int k = 0; k < 2; k++)
            {
                var sc = Ribbon.Create(chest, new Vector3(k == 0 ? -0.07f : 0.07f, 0.1f, -0.15f), scarf, 13, 0.11f, 0.15f);
                sc.transform.SetParent(parent, false);
                sc.taper = 0.6f;
                sc.gravity = 4f;
                sc.drag = 0.04f;
                sc.wind = new Vector3(1.6f, 0.4f, 0.9f);
                sc.collide = p => PushOut(p, body.chest, 0.24f, true);
            }

            // ---- poses (spear: azimuth around the body, yaw aims the shaft)
            b.ready = P(28, 0.36f, 1.2f, 8, -28, 0, twist: -18, lean: 6, crouch: 0.12f, stride: 0.38f);
            b.guard = P(18, 0.36f, 1.35f, 22, -18, 0, twist: -12, lean: 4, crouch: 0.16f, stride: 0.42f);
            b.kneel = P(32, 0.45f, 0.75f, -40, -10, 0, twist: 10, lean: 30, crouch: 0.42f, stride: 0.5f, release: 0.75f);
            b.rise = P(26, 0.45f, 0.95f, -15, -15, 0, twist: 6, lean: 16, crouch: 0.28f, stride: 0.42f, release: 0.4f);
            b.challenge = P(40, 0.38f, 1.4f, 75, 0, 0, twist: 22, lean: -8, crouch: 0.1f, stride: 0.32f, release: 0.95f);

            AttackDef Jab(string name, float windup, float lunge) => new AttackDef
            {
                name = name, windup = windup, active = 0.15f, impactAt = 0.5f, recovery = 0.55f,
                damage = 12, posture = 14, deflectPosture = 14, maxRange = 3.6f, reach = 3.9f, arc = 30, lunge = lunge, sound = 2,
                anticip = P(38, 0.2f, 1.32f, 4, -38, 0, twist: -32, lean: -4, crouch: 0.14f, stride: 0.3f),
                contact = P(8, 0.72f, 1.48f, 2, -8, 0, twist: 12, lean: 12, crouch: 0.18f, stride: 0.62f),
                follow = P(10, 0.64f, 1.46f, 2, -10, 0, twist: 10, lean: 10, crouch: 0.17f, stride: 0.6f),
            };
            var jab1 = Jab("Jab", 0.5f, 0.7f);
            var jab2 = Jab("Jab II", 0.32f, 0.5f); jab2.weight = 0;
            var jab3 = Jab("Jab III", 0.3f, 0.5f); jab3.weight = 0;
            jab1.next = jab2; jab1.nextChance = 0.65f;
            jab2.next = jab3; jab2.nextChance = 0.5f;
            var crescent = new AttackDef
            {
                name = "Crescent Sweep", windup = 0.7f, active = 0.3f, impactAt = 0.5f, recovery = 0.8f,
                damage = 18, posture = 22, deflectPosture = 18, maxRange = 3.6f, reach = 3.9f, arc = 80, lunge = 0.4f, sound = 2,
                anticip = P(122, 0.4f, 1.5f, 14, 52, -90, twist: 56, crouch: 0.18f, stride: 0.36f),
                contact = P(10, 0.55f, 1.48f, 0, 0, -90, twist: 0, lean: 8, crouch: 0.2f, stride: 0.5f),
                follow = P(-102, 0.45f, 1.42f, -5, -48, -90, twist: -52, crouch: 0.2f, stride: 0.46f),
            };
            var feint = new AttackDef
            {
                name = "Waning Feint", windup = 0.6f, hold = 0.55f, active = 0.28f, impactAt = 0.5f, recovery = 0.85f,
                damage = 20, posture = 24, deflectPosture = 22, maxRange = 3.6f, reach = 3.9f, arc = 40, lunge = 0.6f, sound = 2,
                anticip = P(14, 0.2f, 2.0f, 150, 0, 0, twist: 10, lean: -12, crouch: 0.05f, stride: 0.3f),
                contact = P(0, 0.62f, 1.42f, -20, 0, 0, lean: 20, crouch: 0.22f, stride: 0.56f),
                follow = P(-6, 0.56f, 1.0f, -46, 0, 0, lean: 25, crouch: 0.28f, stride: 0.56f),
            };
            var thrust = new AttackDef
            {
                name = "Piercing Thrust", kind = AttackKind.PerilousThrust, windup = 1.0f, active = 0.22f, impactAt = 0.5f, recovery = 1.1f,
                damage = 30, posture = 30, maxRange = 5f, reach = 5.6f, lunge = 2.3f, sound = 2, weight = 0.9f,
                anticip = P(52, 0.14f, 1.36f, 2, -52, 0, twist: -46, lean: -6, crouch: 0.26f, stride: 0.26f),
                contact = P(5, 0.78f, 1.42f, 0, -5, 0, twist: 16, lean: 18, crouch: 0.3f, stride: 0.78f),
                follow = P(5, 0.74f, 1.4f, -2, -5, 0, twist: 14, lean: 16, crouch: 0.3f, stride: 0.74f),
            };
            var leap = new AttackDef
            {
                name = "Moonfall", windup = 0.85f, active = 0.5f, impactAt = 0.62f, recovery = 1.0f,
                damage = 24, posture = 30, deflectPosture = 24, minRange = 4f, maxRange = 9f, reach = 2.8f, arc = 60, lunge = 3.9f, hop = 1.5f, heavy = true, sound = 2,
                anticip = P(20, 0.22f, 1.05f, 62, 0, 0, twist: 6, lean: 12, crouch: 0.36f, stride: 0.3f),
                contact = P(0, 0.6f, 1.2f, -55, 0, 0, lean: 30, crouch: 0.36f, stride: 0.5f),
                follow = P(0, 0.6f, 0.8f, -72, 0, 0, lean: 32, crouch: 0.4f, stride: 0.5f),
            };
            var reaper = new AttackDef
            {
                name = "Tide Reaper", kind = AttackKind.PerilousSweep, windup = 0.9f, active = 0.34f, impactAt = 0.5f, recovery = 1.1f,
                damage = 30, posture = 40, maxRange = 4f, reach = 4.3f, arc = 120, lunge = 0.6f, sound = 2, phase2Only = true,
                anticip = P(140, 0.38f, 1.7f, 4, 60, -90, twist: 66, lean: -6, side: -8, crouch: 0.22f, stride: 0.42f),
                contact = P(0, 0.62f, 1.62f, 0, -8, -90, twist: 0, crouch: 0.28f, stride: 0.56f),
                follow = P(-145, 0.42f, 1.6f, 0, -60, -90, twist: -70, crouch: 0.26f, stride: 0.5f),
            };
            crescent.next = jab1; crescent.nextChance = 0.3f;
            b.attacks.Add(jab1);
            b.attacks.Add(jab2);
            b.attacks.Add(jab3);
            b.attacks.Add(crescent);
            b.attacks.Add(feint);
            b.attacks.Add(thrust);
            b.attacks.Add(leap);
            b.attacks.Add(reaper);
            b.counter = Jab("Counter Jab", 0.28f, 0.8f);

            b.FinishRig();
            return b;
        }

        /// <summary>Keeps ribbon points out of a sphere around a joint (cloth doesn't sink into the body).</summary>
        static Vector3 PushOut(Vector3 p, Transform joint, float radius, bool backOnly = false)
        {
            var c = joint.position;
            var d = p - c;
            d.y *= 0.4f; // squash vertically: a capsule-ish torso
            float m = d.magnitude;
            if (m >= radius || m < 1e-5f) return p;
            var outDir = d / m;
            if (backOnly && Vector3.Dot(outDir, joint.forward) > 0f) outDir = -joint.forward;
            return c + new Vector3(outDir.x * radius, p.y - c.y, outDir.z * radius);
        }
    }
}
