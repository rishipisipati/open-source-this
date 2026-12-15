using UnityEngine;

namespace Breakpoint
{
    /// <summary>
    /// Guardians 3 to 10. They share one armored-body builder and three move sets (sword, polearm, heavy), and differ in
    /// size and build, armor colors and finish, helmet, weapon, tempo and toughness. All original designs.
    /// </summary>
    public static partial class Bosses
    {
        enum Arm { Katana, Nodachi, Hammer, Axe, Staff, Naginata, Halberd }
        enum Helm { Kasa, Hood, Oni, Plume, Horns, Sun, Antlers }

        class Spec
        {
            public Arm arm;
            public Helm helm;
            public int lives = 1;
            public float scale = 1f, bulk = 1f;          // height, and extra width on top of it (1 = the Lancer's build)
            public float hp = 120f, posture = 100f, regen = 10f, move = 2f, run = 4.5f, turn = 220f, range = 3f, block = 5f, hit = 9f;
            public float tempo = 1f, dmg = 1f;            // tempo > 1 attacks faster; dmg scales damage and posture damage
            public Color plate, plate2, trim, cloth, glow, eye, eye2 = new Color(1f, 0.2f, 0.1f), steel = new Color(0.75f, 0.78f, 0.82f);
            public Color ribbon = new Color(0.5f, 0.5f, 0.5f);
            public Surf plateSurf = Surf.Lacquer;
            public float plateSmooth = 0.6f, plateMetal;
            public bool heavy, scarf, cape, sweepEarly;
            /// <summary>A woman warrior: same full armor and fighting strength; long tied-back hair, a lighter voice, a slightly narrower build.</summary>
            public bool woman;
            public Color hair = new Color(0.04f, 0.035f, 0.035f);
            public int skirt = 8;
        }

        static readonly Spec[] Guardians =
        {
            // 3. THE ASHEN RONIN: a lone swordsman under a straw hat, ash-grey and scorched. Quick, clean cuts.
            new Spec
            {
                arm = Arm.Katana, helm = Helm.Kasa, scale = 1f, bulk = 0.92f,
                hp = 105, posture = 90, regen = 12, move = 2.3f, run = 5.2f, turn = 290, range = 2.7f, hit = 9.5f, tempo = 1.12f,
                plate = new Color(0.14f, 0.13f, 0.13f), plate2 = new Color(0.26f, 0.24f, 0.22f), trim = new Color(0.55f, 0.52f, 0.48f),
                cloth = new Color(0.32f, 0.3f, 0.28f), glow = new Color(1f, 0.55f, 0.25f), eye = new Color(1f, 0.6f, 0.3f),
                ribbon = new Color(0.62f, 0.6f, 0.56f), scarf = true, skirt = 6,
            },
            // 4. THE FROSTBOUND ABBESS: a warrior-nun in white lacquer with a long iron-capped staff. Sweeps early.
            new Spec
            {
                arm = Arm.Staff, helm = Helm.Hood, scale = 1.02f, bulk = 1.08f, woman = true, hair = new Color(0.72f, 0.74f, 0.78f),
                hp = 130, posture = 120, regen = 10, move = 1.8f, run = 4.2f, turn = 220, range = 3.2f, tempo = 0.95f, sweepEarly = true,
                plate = new Color(0.78f, 0.8f, 0.82f), plate2 = new Color(0.55f, 0.6f, 0.66f), trim = new Color(0.55f, 0.75f, 0.85f),
                cloth = new Color(0.36f, 0.4f, 0.46f), glow = new Color(0.5f, 0.9f, 1f), eye = new Color(0.55f, 0.95f, 1f),
                plateSmooth = 0.75f, cape = true, ribbon = new Color(0.82f, 0.84f, 0.88f),
            },
            // 5. THE IRON MAW: a hulking forge-brute in blackened iron with a glowing oni mouth and a smith's war-hammer.
            new Spec
            {
                arm = Arm.Hammer, helm = Helm.Oni, scale = 1.22f, bulk = 1.35f, heavy = true,
                hp = 170, posture = 130, regen = 8, move = 1.3f, run = 3.2f, turn = 120, range = 3.1f, block = 6, hit = 10, tempo = 0.92f, dmg = 1.1f,
                plate = new Color(0.1f, 0.09f, 0.09f), plate2 = new Color(0.22f, 0.12f, 0.08f), trim = new Color(0.45f, 0.3f, 0.18f),
                cloth = new Color(0.2f, 0.08f, 0.05f), glow = new Color(1f, 0.35f, 0.08f), eye = new Color(1f, 0.45f, 0.1f),
                plateSurf = Surf.Metal, plateSmooth = 0.45f, plateMetal = 0.8f, skirt = 10,
            },
            // 6. THE VERMILION WIDOW: an onna-musha with a naginata, in red lacquer and gold, a long plume streaming from her helm.
            new Spec
            {
                arm = Arm.Naginata, helm = Helm.Plume, scale = 1.02f, bulk = 0.9f, woman = true,
                hp = 115, posture = 95, regen = 12, move = 2.2f, run = 5f, turn = 260, range = 3.5f, tempo = 1.05f,
                plate = new Color(0.45f, 0.05f, 0.05f), plate2 = new Color(0.12f, 0.03f, 0.03f), trim = new Color(0.75f, 0.56f, 0.24f),
                cloth = new Color(0.16f, 0.05f, 0.06f), glow = new Color(1f, 0.35f, 0.55f), eye = new Color(1f, 0.45f, 0.6f),
                ribbon = new Color(0.75f, 0.08f, 0.08f), scarf = true,
            },
            // 7. THE BAMBOO SHADE: a slight, hooded night-stalker with a short blade. Fastest of all, and fragile. A woman.
            new Spec
            {
                arm = Arm.Katana, helm = Helm.Hood, scale = 0.96f, bulk = 0.86f, woman = true,
                hp = 90, posture = 80, regen = 16, move = 2.8f, run = 6f, turn = 340, range = 2.6f, hit = 10, tempo = 1.3f, dmg = 0.9f,
                plate = new Color(0.06f, 0.07f, 0.06f), plate2 = new Color(0.12f, 0.16f, 0.12f), trim = new Color(0.3f, 0.32f, 0.36f),
                cloth = new Color(0.07f, 0.08f, 0.08f), glow = new Color(0.75f, 0.6f, 1f), eye = new Color(0.8f, 0.65f, 1f),
                ribbon = new Color(0.1f, 0.12f, 0.1f), scarf = true, skirt = 6,
            },
            // 8. THE STORM HERALD: a horned giant with a great axe. Two lives: the storm answers its second.
            new Spec
            {
                arm = Arm.Axe, helm = Helm.Horns, lives = 2, scale = 1.18f, bulk = 1.2f, heavy = true,
                hp = 135, posture = 115, regen = 10, move = 1.6f, run = 4f, turn = 160, range = 3.2f, block = 6, tempo = 1f, dmg = 1.05f,
                plate = new Color(0.16f, 0.18f, 0.22f), plate2 = new Color(0.3f, 0.32f, 0.36f), trim = new Color(0.7f, 0.6f, 0.3f),
                cloth = new Color(0.12f, 0.13f, 0.18f), glow = new Color(1f, 0.9f, 0.35f), eye = new Color(1f, 0.92f, 0.5f),
                eye2 = new Color(0.6f, 0.8f, 1f), plateSurf = Surf.Metal, plateSmooth = 0.55f, plateMetal = 0.7f, cape = true,
                ribbon = new Color(0.2f, 0.22f, 0.3f),
            },
            // 9. THE JADE SENTINEL: a temple guardswoman of green lacquer and gold under a sun-disc crest, with a cross-bladed spear.
            new Spec
            {
                arm = Arm.Halberd, helm = Helm.Sun, scale = 1.1f, bulk = 1.02f, woman = true,
                hp = 140, posture = 110, regen = 10, move = 1.9f, run = 4.4f, turn = 200, range = 3.6f, tempo = 1f,
                plate = new Color(0.05f, 0.3f, 0.2f), plate2 = new Color(0.03f, 0.14f, 0.1f), trim = new Color(0.8f, 0.62f, 0.26f),
                cloth = new Color(0.06f, 0.12f, 0.1f), glow = new Color(0.35f, 1f, 0.65f), eye = new Color(0.45f, 1f, 0.7f),
                plateSmooth = 0.8f, skirt = 10,
            },
            // 10. THE HOLLOW SHOGUN: the last gate. Black armor, an antlered helm with nothing inside it, and a field sword
            // as long as a spear. Two lives.
            new Spec
            {
                arm = Arm.Nodachi, helm = Helm.Antlers, lives = 2, scale = 1.14f, bulk = 1.14f,
                hp = 150, posture = 120, regen = 12, move = 2f, run = 4.8f, turn = 240, range = 3.2f, block = 5, tempo = 1.08f, dmg = 1.1f,
                plate = new Color(0.04f, 0.035f, 0.05f), plate2 = new Color(0.14f, 0.08f, 0.2f), trim = new Color(0.5f, 0.4f, 0.6f),
                cloth = new Color(0.08f, 0.05f, 0.1f), glow = new Color(0.65f, 0.25f, 1f), eye = new Color(0.75f, 0.4f, 1f),
                eye2 = new Color(1f, 0.15f, 0.3f), plateSmooth = 0.7f, cape = true, ribbon = new Color(0.18f, 0.06f, 0.22f), skirt = 10,
            },
        };

        static float OffHand(Arm a)
        {
            switch (a)
            {
                case Arm.Katana: return 0.2f;     // off hand below the main hand, on the handle
                case Arm.Nodachi: return 0.3f;
                case Arm.Hammer: case Arm.Axe: return 0.35f;
                default: return -0.55f;           // polearms: off hand further up the shaft
            }
        }

        static Pose Sc(Pose p, float k) { p.r *= k; p.h *= k; p.crouch *= k; p.stride *= k; return p; }

        /// <summary>Fit an attack to a guardian: size scales distances and poses, tempo scales timing, dmg scales damage.</summary>
        static AttackDef Fit(AttackDef a, Spec sp, float k)
        {
            a.windup /= sp.tempo; a.hold /= sp.tempo; a.recovery /= sp.tempo; a.active /= Mathf.Sqrt(sp.tempo);
            a.damage *= sp.dmg; a.posture *= sp.dmg;
            a.minRange *= k; a.maxRange *= k; a.reach *= k; a.lunge *= k; a.hop *= k;
            a.anticip = Sc(a.anticip, k); a.contact = Sc(a.contact, k); a.follow = Sc(a.follow, k);
            return a;
        }

        static Boss Forge(Spec sp, int index, Transform parent)
        {
            var b = NewBoss(parent, Names[index].Replace("THE ", "").Replace(" ", ""));
            b.title = Names[index];
            b.subtitle = Subtitles[index];
            b.lives = sp.lives;
            b.maxHp = sp.hp; b.maxPosture = sp.posture; b.postureRegen = sp.regen;
            b.moveSpeed = sp.move; b.runSpeed = sp.run; b.turnSpeed = sp.turn; b.preferredRange = sp.range;
            float s = sp.scale, w = sp.scale * sp.bulk;
            b.radius = 0.62f * w + 0.08f;
            b.height = 2.3f * s;
            b.blockPosture = sp.block; b.hitDamage = sp.hit;
            if (sp.woman) b.voicePitch = 1.3f;

            var body = b.body;
            body.hipH = 1.02f * s; body.thigh = 0.5f * s; body.shin = 0.5f * s; body.torso = 0.66f * s; body.neckLen = 0.16f * s;
            body.shoulderW = (sp.woman ? 0.225f : 0.24f) * w; body.shoulderY = 0.05f * s; body.hipW = 0.12f * w; body.upper = 0.34f * s; body.fore = 0.32f * s;
            body.offHand = OffHand(sp.arm) * s;
            body.stanceW = 0.2f * w; body.stepThreshold = 0.3f * s; body.stepTime = sp.heavy ? 0.38f : 0.24f; body.stepLift = 0.12f * s;
            body.heavyFeet = sp.heavy;
            body.Rig();

            // ---- materials
            var plate = Mat.Lit(sp.plate, sp.plateSmooth, sp.plateMetal, sp.plateSurf, 1f);
            var plate2 = Mat.Lit(sp.plate2, sp.plateSmooth * 0.85f, sp.plateMetal, sp.plateSurf, 1f);
            var trim = Mat.Lit(sp.trim, 0.65f, 0.95f, Surf.Bronze, 1f);
            var mail = Mat.Lit(new Color(0.1f, 0.1f, 0.12f), 0.45f, 0.7f, Surf.Metal, 4f, 1.6f);
            var cloth = TwoSided(Mat.Cloth(sp.cloth));
            var ribbon = TwoSided(Mat.Cloth(sp.ribbon));
            var dark = Mat.Lit(new Color(0.02f, 0.02f, 0.025f), 0.2f);
            var wood = Mat.Lit(new Color(0.12f, 0.07f, 0.05f), 0.5f, 0f, Surf.Lacquer, 1f);
            var glow = TwoSided(Mat.Glow(sp.glow, 0.7f, shared: false, smooth: 0.7f, metal: 0.9f));
            b.eyeColor = sp.eye;
            b.eyeColorPhase2 = sp.eye2;
            b.eyeMat = Mat.Glow(sp.eye, 5f, shared: false);
            b.weaponIdle = sp.glow * 0.15f;
            b.weaponMat = Mat.Glow(sp.glow, 0.15f, shared: false, smooth: 0.85f, metal: 0.95f);
            b.weaponMat.SetColor("_BaseColor", sp.steel);
            b.trailColor = new Color(Mathf.Lerp(sp.glow.r, 1f, 0.4f), Mathf.Lerp(sp.glow.g, 1f, 0.4f), Mathf.Lerp(sp.glow.b, 1f, 0.4f), 0.55f);
            b.woodFloor = false;
            var phase2 = sp.eye2;
            b.OnPhase2 = () => Mat.SetGlow(glow, phase2 * 2.5f);

            var T = new Vector3(w, s, w);              // torso pieces
            var L = new Vector3(w, w, s);              // limb and weapon pieces run along +Z
            var H = Vector3.one * s;                   // head
            GameObject P(Mesh mesh, Transform joint, Vector3 pos, Material mat, Vector3 sc, Vector3 euler = default)
                => M(mesh, joint, Vector3.Scale(pos, sc), mat, euler, sc);

            // ---- pelvis, spine, chest
            var pelvis = body.pelvis;
            P(Meshes.RoundedBox(new Vector3(0.42f, 0.26f, 0.3f), 0.1f), pelvis, new Vector3(0, -0.02f, 0), mail, T);
            P(Meshes.Torus(0.21f, 0.018f, 24, 6), pelvis, new Vector3(0, 0.08f, 0), trim, Vector3.Scale(T, new Vector3(1f, 1f, 0.8f)));
            Skirt(pelvis, sp.skirt, 0.22f * w, new Vector3(0.21f * w * 8f / sp.skirt * 0.95f, 0.4f * s, 0.025f), plate, trim, 0.06f * s);

            P(Meshes.RoundedBox(new Vector3(0.38f, 0.34f, 0.28f), 0.12f), body.spine, new Vector3(0, 0.04f, 0), mail, T);
            var chest = body.chest;
            P(Meshes.RoundedBox(new Vector3(0.56f, 0.5f, 0.36f), 0.14f), chest, new Vector3(0, -0.17f, -0.01f), plate, T);
            for (int k = 0; k < 3; k++)
                P(Meshes.Plate(0.46f, 0.1f, 0.08f, 0.03f), chest, new Vector3(0, -0.06f - k * 0.11f, 0.18f), k == 1 ? trim : plate2, T, new Vector3(-4, 0, 0));
            P(Meshes.Lathe(new[] { new Vector2(0.13f, -0.04f), new Vector2(0.17f, 0.05f), new Vector2(0.12f, 0.12f) }, 18), chest, new Vector3(0, 0.08f, 0), plate2, T);
            float pw = sp.heavy ? 0.32f : 0.26f;
            Pauldron(chest, -1f, new Vector3(0.32f * w, 0.08f * s, 0f), pw * w, 0.12f * s, 4, plate, plate2, 30f);
            Pauldron(chest, 1f, new Vector3(0.32f * w, 0.08f * s, 0f), pw * w, 0.12f * s, 4, plate, plate2, 30f);

            // ---- arms and legs
            for (int i = 0; i < 2; i++)
            {
                P(Meshes.Limb(0.34f, 0.085f, 0.072f), body.upperArm[i], Vector3.zero, mail, L);
                P(Meshes.Limb(0.32f, 0.07f, 0.058f), body.foreArm[i], Vector3.zero, mail, L);
                P(Meshes.Lathe(new[] { new Vector2(0.075f, 0.06f), new Vector2(0.09f, 0.18f), new Vector2(0.076f, 0.3f) }, 14, true), body.foreArm[i], Vector3.zero, plate, L);
                P(Meshes.Lathe(new[] { new Vector2(0.001f, -0.08f), new Vector2(0.07f, -0.05f), new Vector2(0.088f, 0f), new Vector2(0.06f, 0.06f), new Vector2(0.001f, 0.08f) }, 12, true), body.foreArm[i], Vector3.zero, trim, L);
                P(Meshes.Lathe(new[] { new Vector2(0.09f, 0.06f), new Vector2(0.1f, 0.18f), new Vector2(0.088f, 0.3f) }, 14, true), body.upperArm[i], Vector3.zero, plate2, L);
                P(Meshes.RoundedBox(new Vector3(0.09f, 0.085f, 0.11f), 0.035f), body.hand[i], Vector3.zero, plate2, Vector3.one * w);

                P(Meshes.Lathe(new[] { new Vector2(0.11f, -0.04f), new Vector2(0.16f, 0.2f), new Vector2(0.2f, 0.45f), new Vector2(0.21f, 0.52f) }, 18, true), body.thighT[i], Vector3.zero, cloth, L);
                P(Meshes.Lathe(new[] { new Vector2(0.21f, -0.02f), new Vector2(0.2f, 0.12f), new Vector2(0.14f, 0.24f) }, 18, true), body.shinT[i], Vector3.zero, cloth, L);
                P(Meshes.Limb(0.5f, 0.075f, 0.06f), body.shinT[i], Vector3.zero, mail, L);
                P(Meshes.Lathe(new[] { new Vector2(0.08f, 0.2f), new Vector2(0.092f, 0.34f), new Vector2(0.076f, 0.48f) }, 14, true), body.shinT[i], Vector3.zero, plate, L);
                if (sp.heavy)
                    P(Meshes.Lathe(new[] { new Vector2(0.001f, -0.1f), new Vector2(0.09f, -0.06f), new Vector2(0.11f, 0f), new Vector2(0.08f, 0.07f), new Vector2(0.001f, 0.1f) }, 14, true), body.shinT[i], Vector3.zero, plate2, L);
                P(Meshes.RoundedBox(new Vector3(0.12f, 0.08f, 0.26f), 0.035f), body.foot[i], new Vector3(0, -0.04f, 0.06f), sp.heavy ? plate2 : mail, new Vector3(w, s, w));
            }

            // ---- head
            Head(b, sp, body.head, chest, H, T, plate, plate2, trim, cloth, ribbon, glow, dark, parent);

            // ---- hair: a long tail tied at the back of the head, falling over the back of the armor
            if (sp.woman)
            {
                var hairMat = TwoSided(Mat.Lit(sp.hair, 0.45f, 0f, Surf.Cloth, 3f));
                var tie = Mat.Lit(sp.ribbon == new Color(0.5f, 0.5f, 0.5f) ? sp.trim : sp.ribbon, 0.4f, 0f, Surf.Cloth, 2f);
                M(Meshes.Lathe(new[] { new Vector2(0.001f, -0.05f), new Vector2(0.06f, -0.03f), new Vector2(0.065f, 0.02f), new Vector2(0.04f, 0.05f), new Vector2(0.001f, 0.06f) }, 12), body.head,
                    Vector3.Scale(new Vector3(0, 0.02f, -0.19f), H), hairMat, new Vector3(90, 0, 0), H);
                M(Meshes.Torus(0.035f, 0.012f, 12, 5), body.head, Vector3.Scale(new Vector3(0, 0.02f, -0.235f), H), tie, default, H);
                var tail = Ribbon.Create(body.head, Vector3.Scale(new Vector3(0, 0.02f, -0.24f), H), hairMat, 10, 0.075f * s, 0.075f * s);
                tail.transform.SetParent(parent, false);
                tail.taper = 0.55f; tail.gravity = 6f; tail.drag = 0.05f;
                tail.wind = new Vector3(0.5f, 0.2f, 0.4f);
                var ch = chest; float rr = 0.26f * w;
                tail.collide = p => PushOut(p, ch, rr, true);
                // two locks framing the face, falling to the collarbone: visible from the front, even under a hood
                for (int k = -1; k <= 1; k += 2)
                {
                    var lockR = Ribbon.Create(body.head, Vector3.Scale(new Vector3(k * 0.12f, -0.03f, 0.1f), H), hairMat, 6, 0.055f * s, 0.05f * s);
                    lockR.transform.SetParent(parent, false);
                    lockR.taper = 0.5f; lockR.gravity = 7f; lockR.drag = 0.06f;
                    lockR.wind = new Vector3(0.2f, 0f, 0.1f);
                    lockR.collide = p => PushOut(p, ch, rr * 0.95f, true);
                }
            }

            // ---- weapon
            Weapon(b, sp, body.weapon, L.z, trim, wood, dark, ribbon, parent);

            // ---- cloth: scarf at the neck, or a cape from the shoulders
            if (sp.scarf)
                for (int k = 0; k < 2; k++)
                {
                    var sc = Ribbon.Create(chest, new Vector3((k == 0 ? -0.07f : 0.07f) * w, 0.1f * s, -0.15f * w), ribbon, 12, 0.11f * s, 0.13f * s);
                    sc.transform.SetParent(parent, false);
                    sc.taper = 0.6f; sc.gravity = 4f; sc.drag = 0.04f;
                    sc.wind = new Vector3(1.4f, 0.4f, 0.9f);
                    var ch = chest; float rr = 0.24f * w;
                    sc.collide = p => PushOut(p, ch, rr, true);
                }
            if (sp.cape)
                for (int k = 0; k < 2; k++)
                {
                    var cp = Ribbon.Create(chest, new Vector3((k == 0 ? -0.13f : 0.13f) * w, 0.02f * s, -0.2f * w), ribbon, 10, 0.14f * s, 0.32f * w);
                    cp.transform.SetParent(parent, false);
                    cp.taper = 0.85f; cp.gravity = 6f;
                    var ch = chest; float rr = 0.3f * w;
                    cp.collide = p => PushOut(p, ch, rr, true);
                }

            // ---- move set
            switch (sp.arm)
            {
                case Arm.Katana: case Arm.Nodachi: SwordSet(b, sp, s, sp.arm == Arm.Nodachi ? 0.45f : 0f); break;
                case Arm.Hammer: case Arm.Axe: HeavySet(b, sp, 1.02f * s / 1.2f); break;
                default: PoleSet(b, sp, s); break;
            }

            b.FinishRig();
            return b;
        }

        // ============================================================================================== helmets

        static void Head(Boss b, Spec sp, Transform head, Transform chest, Vector3 H, Vector3 T, Material plate, Material plate2, Material trim,
            Material cloth, Material ribbon, Material glow, Material dark, Transform parent)
        {
            GameObject P(Mesh mesh, Transform joint, Vector3 pos, Material mat, Vector3 euler = default, Vector3? extra = null)
                => M(mesh, joint, Vector3.Scale(pos, H), mat, euler, Vector3.Scale(H, extra ?? Vector3.one));

            void Eyes(float z, float y = 0f, float gap = 0.045f)
            {
                P(Meshes.RoundedBox(new Vector3(0.045f, 0.016f, 0.02f), 0.006f), head, new Vector3(-gap, y, z), b.eyeMat, new Vector3(0, 0, -8));
                P(Meshes.RoundedBox(new Vector3(0.045f, 0.016f, 0.02f), 0.006f), head, new Vector3(gap, y, z), b.eyeMat, new Vector3(0, 0, 8));
            }

            void Kabuto(Material mid)
            {
                P(Meshes.Lathe(new[] { new Vector2(0.15f, -0.04f), new Vector2(0.155f, 0.05f), new Vector2(0.135f, 0.14f), new Vector2(0.08f, 0.2f), new Vector2(0.001f, 0.215f) }, 24), head, new Vector3(0, 0.04f, 0), plate);
                for (int k = 0; k < 3; k++)
                    P(Meshes.Lathe(new[] { new Vector2(0.16f + k * 0.035f, -0.01f - k * 0.05f), new Vector2(0.2f + k * 0.035f, -0.06f - k * 0.05f) }, 24), head,
                        new Vector3(0, 0.02f, -0.01f), k == 1 ? mid : plate2);
                P(Meshes.Lathe(new[] { new Vector2(0.16f, 0f), new Vector2(0.21f, 0.01f), new Vector2(0.22f, 0.02f) }, 24), head, new Vector3(0, 0.03f, 0.02f), plate2, default, new Vector3(1f, 1f, 1.1f));
                P(Meshes.RoundedBox(new Vector3(0.22f, 0.2f, 0.09f), 0.04f), head, new Vector3(0, -0.04f, 0.115f), trim);
                P(Meshes.RoundedBox(new Vector3(0.16f, 0.045f, 0.02f), 0.01f), head, new Vector3(0, 0f, 0.163f), dark);
                Eyes(0.168f);
            }

            switch (sp.helm)
            {
                case Helm.Kasa:
                {
                    // a wide straw hat over a cloth-wrapped face
                    var straw = Mat.Lit(new Color(0.5f, 0.42f, 0.27f), 0.1f, 0f, Surf.Rope, 6f);
                    P(Meshes.Lathe(new[] { new Vector2(0.15f, -0.1f), new Vector2(0.16f, 0.05f), new Vector2(0.12f, 0.16f), new Vector2(0.001f, 0.19f) }, 20), head, new Vector3(0, 0.02f, 0), cloth);
                    P(Meshes.Lathe(new[] { new Vector2(0.37f, 0.02f), new Vector2(0.38f, 0.035f), new Vector2(0.2f, 0.15f), new Vector2(0.001f, 0.25f) }, 28), head, new Vector3(0, 0.04f, 0), TwoSided(straw));
                    P(Meshes.Torus(0.16f, 0.012f, 24, 6), head, new Vector3(0, 0.15f, 0), Mat.Lit(new Color(0.35f, 0.06f, 0.05f), 0.3f));
                    P(Meshes.RoundedBox(new Vector3(0.2f, 0.16f, 0.08f), 0.035f), head, new Vector3(0, -0.05f, 0.12f), cloth);
                    P(Meshes.RoundedBox(new Vector3(0.17f, 0.05f, 0.02f), 0.01f), head, new Vector3(0, 0.005f, 0.152f), dark);
                    Eyes(0.157f, 0.005f);
                    break;
                }
                case Helm.Hood:
                {
                    // a deep cowl: no face inside, only the eyes
                    P(Meshes.Lathe(new[] { new Vector2(0.17f, -0.18f), new Vector2(0.19f, -0.04f), new Vector2(0.18f, 0.08f), new Vector2(0.13f, 0.19f), new Vector2(0.06f, 0.25f), new Vector2(0.001f, 0.26f) }, 22), head, new Vector3(0, 0f, -0.02f), cloth);
                    P(Meshes.Lathe(new[] { new Vector2(0.34f, -0.34f), new Vector2(0.27f, -0.2f), new Vector2(0.18f, -0.1f) }, 22), head, Vector3.zero, cloth);
                    P(Meshes.RoundedBox(new Vector3(0.21f, 0.24f, 0.06f), 0.04f), head, new Vector3(0, -0.01f, 0.12f), dark);
                    P(Meshes.Plate(0.26f, 0.08f, 0.06f, 0.02f), head, new Vector3(0, 0.12f, 0.13f), trim, new Vector3(-20, 0, 0));
                    Eyes(0.152f, 0.01f, 0.04f);
                    if (sp.arm == Arm.Staff)
                    {
                        // prayer beads around the neck, a large bead at the front
                        var beads = Mat.Lit(new Color(0.22f, 0.12f, 0.07f), 0.55f, 0f, Surf.Wood, 1f);
                        for (int k = 0; k < 16; k++)
                        {
                            var d = Quaternion.Euler(0, k * 22.5f, 0) * Vector3.forward;
                            float r = k == 0 ? 0.05f : 0.032f;
                            M(Meshes.Lathe(new[] { new Vector2(0.001f, -1f), new Vector2(0.7f, -0.7f), new Vector2(1f, 0f), new Vector2(0.7f, 0.7f), new Vector2(0.001f, 1f) }, 10), chest,
                                Vector3.Scale(d * 0.22f + Vector3.up * (0.04f - Mathf.Max(0f, d.z) * 0.12f), T), beads, default, Vector3.one * r * T.x);
                        }
                    }
                    break;
                }
                case Helm.Oni:
                {
                    // a blackened bowl, a demon face-plate with horns and fangs, a forge-glow mouth
                    P(Meshes.Lathe(new[] { new Vector2(0.16f, -0.04f), new Vector2(0.165f, 0.05f), new Vector2(0.14f, 0.15f), new Vector2(0.001f, 0.21f) }, 22), head, new Vector3(0, 0.04f, 0), plate);
                    for (int k = 0; k < 3; k++)
                        P(Meshes.Lathe(new[] { new Vector2(0.17f + k * 0.04f, -0.02f - k * 0.05f), new Vector2(0.22f + k * 0.04f, -0.07f - k * 0.05f) }, 22), head, Vector3.zero, k == 1 ? trim : plate2);
                    P(Meshes.RoundedBox(new Vector3(0.25f, 0.25f, 0.1f), 0.05f), head, new Vector3(0, -0.03f, 0.12f), plate2);
                    P(Meshes.RoundedBox(new Vector3(0.15f, 0.035f, 0.02f), 0.01f), head, new Vector3(0, -0.1f, 0.172f), glow);
                    for (int sgn = -1; sgn <= 1; sgn += 2)
                    {
                        P(Meshes.Limb(0.22f, 0.035f, 0.008f), head, new Vector3(sgn * 0.11f, 0.12f, 0.06f), trim, new Vector3(-60, sgn * 30f, 0));
                        P(Meshes.Limb(0.05f, 0.012f, 0.003f), head, new Vector3(sgn * 0.05f, -0.08f, 0.17f), Mat.Lit(new Color(0.8f, 0.76f, 0.66f), 0.4f), new Vector3(90, 0, 0));
                        P(Meshes.RoundedBox(new Vector3(0.07f, 0.025f, 0.03f), 0.01f), head, new Vector3(sgn * 0.055f, 0.03f, 0.168f), dark, new Vector3(0, 0, sgn * -14f));
                    }
                    Eyes(0.175f, 0.025f, 0.055f);
                    break;
                }
                case Helm.Plume:
                {
                    Kabuto(trim);
                    P(Meshes.Crescent(0.09f, 0.035f), head, new Vector3(0, 0.26f, 0.06f), trim, new Vector3(-10, 0, 0));
                    var plume = Ribbon.Create(head, Vector3.Scale(new Vector3(0, 0.22f, -0.04f), H), ribbon, 12, 0.1f * H.x, 0.09f * H.x);
                    plume.transform.SetParent(parent, false);
                    plume.taper = 0.5f; plume.gravity = 3f; plume.drag = 0.04f;
                    plume.wind = new Vector3(0.8f, 0.6f, -1.2f);
                    break;
                }
                case Helm.Horns:
                {
                    Kabuto(glow);
                    for (int sgn = -1; sgn <= 1; sgn += 2)
                        P(Meshes.Limb(0.5f, 0.045f, 0.01f), head, new Vector3(sgn * 0.08f, 0.13f, 0.1f), trim, new Vector3(-62, sgn * 26f, 0));
                    P(Meshes.Lathe(new[] { new Vector2(0.001f, 0f), new Vector2(0.05f, 0f), new Vector2(0.05f, 0.015f), new Vector2(0.001f, 0.015f) }, 16), head, new Vector3(0, 0.17f, 0.16f), glow, new Vector3(80, 0, 0));
                    break;
                }
                case Helm.Sun:
                {
                    Kabuto(trim);
                    P(Meshes.Lathe(new[] { new Vector2(0.001f, 0f), new Vector2(0.15f, 0f), new Vector2(0.15f, 0.014f), new Vector2(0.001f, 0.014f) }, 32), head, new Vector3(0, 0.33f, 0.0f), glow, new Vector3(90, 0, 0));
                    P(Meshes.Torus(0.17f, 0.012f, 32, 6), head, new Vector3(0, 0.33f, 0.0f), trim, new Vector3(90, 0, 0));
                    for (int k = 0; k < 12; k++)
                    {
                        float a = k * 30f;
                        var d = Quaternion.Euler(0, 0, a) * Vector3.up;
                        P(Meshes.Limb(0.08f, 0.012f, 0.002f), head, new Vector3(0, 0.33f, 0f) + d * 0.18f, trim, Quaternion.LookRotation(d, Vector3.forward).eulerAngles);
                    }
                    break;
                }
                case Helm.Antlers:
                {
                    Kabuto(glow);
                    for (int sgn = -1; sgn <= 1; sgn += 2)
                    {
                        var beam = P(Meshes.Limb(0.42f, 0.028f, 0.012f), head, new Vector3(sgn * 0.1f, 0.15f, -0.02f), plate2, new Vector3(-58, sgn * 34f, 0)).transform;
                        for (int t = 0; t < 3; t++)
                            M(Meshes.Limb(0.16f - t * 0.03f, 0.016f, 0.005f), beam, new Vector3(0, 0, 0.12f + t * 0.11f), t == 2 ? glow : plate2, new Vector3(-42, sgn * (t == 1 ? -26f : 18f), 0));
                    }
                    break;
                }
            }
        }

        // ============================================================================================== weapons

        static void Weapon(Boss b, Spec sp, Transform w, float s, Material trim, Material wood, Material dark, Material ribbon, Transform parent)
        {
            var S = Vector3.one * s;
            GameObject P(Mesh mesh, Vector3 pos, Material mat, Vector3 euler = default) => M(mesh, w, pos * s, mat, euler, S);
            var iron = Mat.Lit(new Color(0.14f, 0.14f, 0.15f), 0.5f, 0.85f, Surf.Metal, 1.5f);
            var wrap = Mat.Lit(new Color(0.12f, 0.1f, 0.12f), 0.15f, 0f, Surf.Rope, 6f);

            switch (sp.arm)
            {
                case Arm.Katana:
                case Arm.Nodachi:
                {
                    bool big = sp.arm == Arm.Nodachi;
                    float len = big ? 1.3f : 0.85f, grip = big ? 0.38f : 0.24f;
                    P(Meshes.Lathe(new[] { new Vector2(0.018f, -grip), new Vector2(0.02f, -0.05f), new Vector2(0.019f, 0.06f) }, 10, true), Vector3.zero, wrap);
                    P(Meshes.Lathe(new[] { new Vector2(0.001f, -grip - 0.025f), new Vector2(0.021f, -grip - 0.02f), new Vector2(0.022f, -grip + 0.005f) }, 10, true), Vector3.zero, trim);
                    P(Meshes.Lathe(new[] { new Vector2(0.001f, 0.06f), new Vector2(0.05f, 0.06f), new Vector2(0.053f, 0.067f), new Vector2(0.05f, 0.074f), new Vector2(0.001f, 0.074f) }, 20, true), Vector3.zero, trim, default);
                    P(Meshes.Blade(len, big ? 0.04f : 0.034f, 0.009f, len * 0.045f, 0.08f), new Vector3(0, 0, 0.075f), b.weaponMat);
                    b.weaponBase = Build.Empty("Base", w, new Vector3(0, 0, 0.25f * s));
                    b.weaponTip = Build.Empty("Tip", w, new Vector3(0, 0, (0.075f + len) * s));
                    break;
                }
                case Arm.Hammer:
                {
                    P(Meshes.Lathe(new[] { new Vector2(0.035f, -0.55f), new Vector2(0.04f, -0.5f), new Vector2(0.034f, 1.05f), new Vector2(0.045f, 1.1f) }, 12, true), Vector3.zero, wood);
                    P(Meshes.RoundedBox(new Vector3(0.56f, 0.3f, 0.3f), 0.05f), new Vector3(0, 0, 1.2f), b.weaponMat);
                    P(Meshes.RoundedBox(new Vector3(0.6f, 0.34f, 0.06f), 0.02f), new Vector3(0, 0, 1.06f), iron);
                    P(Meshes.RoundedBox(new Vector3(0.6f, 0.34f, 0.06f), 0.02f), new Vector3(0, 0, 1.34f), iron);
                    P(Meshes.Lathe(new[] { new Vector2(0.08f, 1.35f), new Vector2(0.001f, 1.52f) }, 8, true), Vector3.zero, iron);
                    P(Meshes.Torus(0.05f, 0.02f, 14, 6), new Vector3(0, 0, -0.56f), iron, new Vector3(90, 0, 0));
                    b.weaponBase = Build.Empty("Base", w, new Vector3(0, 0, 0.6f * s));
                    b.weaponTip = Build.Empty("Tip", w, new Vector3(0, 0, 1.42f * s));
                    break;
                }
                case Arm.Axe:
                {
                    P(Meshes.Lathe(new[] { new Vector2(0.034f, -0.55f), new Vector2(0.038f, -0.5f), new Vector2(0.033f, 1.25f), new Vector2(0.04f, 1.3f) }, 12, true), Vector3.zero, wood);
                    // a broad crescent bit on one side of the haft, a spike on the other
                    P(Meshes.Crescent(0.3f, 0.16f), new Vector3(0, -0.3f, 1.08f), b.weaponMat, new Vector3(0, 90, 0));
                    P(Meshes.RoundedBox(new Vector3(0.07f, 0.12f, 0.26f), 0.02f), new Vector3(0, -0.02f, 1.08f), iron);
                    P(Meshes.Lathe(new[] { new Vector2(0.04f, 0f), new Vector2(0.001f, 0.2f) }, 8), new Vector3(0, 0.04f, 1.08f), iron);
                    for (int k = 0; k < 3; k++)
                        P(Meshes.Torus(0.04f, 0.01f, 12, 4), new Vector3(0, 0, -0.3f + k * 0.08f), trim, new Vector3(90, 0, 0));
                    b.weaponBase = Build.Empty("Base", w, new Vector3(0, 0, 0.6f * s));
                    b.weaponTip = Build.Empty("Tip", w, new Vector3(0, -0.58f * s, 1.08f * s));
                    break;
                }
                default:
                {
                    // polearms: a long shaft with a head that depends on the arm
                    P(Meshes.Lathe(new[] { new Vector2(0.026f, -1.0f), new Vector2(0.024f, 1.36f) }, 10, true), Vector3.zero, wood);
                    P(Meshes.Lathe(new[] { new Vector2(0.001f, -1.08f), new Vector2(0.032f, -1.04f), new Vector2(0.03f, -0.94f) }, 10, true), Vector3.zero, trim);
                    for (int k = 0; k < 4; k++)
                        P(Meshes.Torus(0.028f, 0.006f, 12, 4), new Vector3(0, 0, -0.1f + k * 0.08f), trim, new Vector3(90, 0, 0));
                    float tip;
                    if (sp.arm == Arm.Staff)
                    {
                        P(Meshes.Lathe(new[] { new Vector2(0.03f, 1.22f), new Vector2(0.042f, 1.3f), new Vector2(0.036f, 1.4f), new Vector2(0.001f, 1.44f) }, 12, true), Vector3.zero, b.weaponMat);
                        P(Meshes.Torus(0.05f, 0.012f, 14, 5), new Vector3(0, 0, 1.32f), trim, new Vector3(0, 90, 0));
                        tip = 1.44f;
                    }
                    else if (sp.arm == Arm.Naginata)
                    {
                        P(Meshes.Lathe(new[] { new Vector2(0.03f, 1.3f), new Vector2(0.034f, 1.38f), new Vector2(0.022f, 1.41f) }, 12, true), Vector3.zero, trim);
                        P(Meshes.Blade(0.62f, 0.05f, 0.011f, 0.09f, 0.14f), new Vector3(0, 0, 1.38f), b.weaponMat);
                        var tassel = Ribbon.Create(w, new Vector3(0, 0, 1.3f * s), ribbon, 5, 0.06f * s, 0.06f * s);
                        tassel.transform.SetParent(parent, false);
                        tassel.taper = 0.3f;
                        tip = 2.0f;
                    }
                    else
                    {
                        P(Meshes.Lathe(new[] { new Vector2(0.03f, 1.3f), new Vector2(0.034f, 1.4f), new Vector2(0.022f, 1.44f) }, 12, true), Vector3.zero, trim);
                        P(Meshes.SpearHead(0.5f, 0.1f, 0.03f), new Vector3(0, 0, 1.44f), b.weaponMat);
                        P(Meshes.SpearHead(0.26f, 0.07f, 0.02f), new Vector3(0.02f, 0, 1.5f), b.weaponMat, new Vector3(0, 90, 0));
                        P(Meshes.SpearHead(0.26f, 0.07f, 0.02f), new Vector3(-0.02f, 0, 1.5f), b.weaponMat, new Vector3(0, -90, 0));
                        tip = 1.95f;
                    }
                    b.weaponBase = Build.Empty("Base", w, new Vector3(0, 0, 1.0f * s));
                    b.weaponTip = Build.Empty("Tip", w, new Vector3(0, 0, tip * s));
                    break;
                }
            }
        }

        // ============================================================================================== move sets

        /// <summary>Katana or field sword: fast cut strings, a held overhead, a thrust to sidestep, a head-high cut to duck.</summary>
        static void SwordSet(Boss b, Spec sp, float k, float extraReach)
        {
            b.ready = Sc(P(22, 0.4f, 1.15f, 28, -22, 0, twist: -14, lean: 6, crouch: 0.12f, stride: 0.4f), k);
            b.guard = Sc(P(10, 0.38f, 1.28f, 48, -14, 0, twist: -8, lean: 4, crouch: 0.15f, stride: 0.42f), k);
            b.kneel = Sc(P(30, 0.42f, 0.72f, -35, -10, 0, twist: 10, lean: 30, crouch: 0.42f, stride: 0.5f, release: 0.75f), k);
            b.rise = Sc(P(24, 0.42f, 0.95f, -10, -12, 0, twist: 6, lean: 16, crouch: 0.28f, stride: 0.42f, release: 0.4f), k);
            b.challenge = Sc(P(30, 0.3f, 1.75f, 95, 0, 0, twist: 18, lean: -8, crouch: 0.1f, stride: 0.32f, release: 0.9f), k);
            float r = 3.2f + extraReach, mr = 3.0f + extraReach;

            var cleave = new AttackDef
            {
                name = "Cleave", windup = 0.7f, active = 0.26f, impactAt = 0.5f, recovery = 0.8f,
                damage = 20, posture = 24, deflectPosture = 20, maxRange = mr, reach = r, arc = 40, lunge = 0.8f, sound = 0,
                anticip = P(8, 0.18f, 1.95f, 150, 0, 0, twist: 6, lean: -12, crouch: 0.05f, stride: 0.32f),
                contact = P(0, 0.6f, 1.3f, -12, 0, 0, lean: 18, crouch: 0.22f, stride: 0.58f),
                follow = P(-6, 0.55f, 0.9f, -48, 0, 0, lean: 24, crouch: 0.28f, stride: 0.58f),
            };
            var held = new AttackDef
            {
                name = "Held Cleave", windup = 0.6f, hold = 0.6f, active = 0.26f, impactAt = 0.5f, recovery = 0.85f, weight = 0.7f,
                damage = 22, posture = 26, deflectPosture = 22, maxRange = mr, reach = r, arc = 40, lunge = 0.8f, sound = 0,
                anticip = P(30, 0.22f, 1.9f, 160, 20, 0, twist: 22, lean: -10, side: -5, crouch: 0.08f, stride: 0.34f),
                contact = cleave.contact, follow = cleave.follow,
            };
            var cut = new AttackDef
            {
                name = "Cut", windup = 0.6f, active = 0.24f, impactAt = 0.5f, recovery = 0.7f,
                damage = 16, posture = 20, deflectPosture = 16, maxRange = mr, reach = r, arc = 80, lunge = 0.5f, sound = 0,
                anticip = P(115, 0.42f, 1.45f, 8, 48, -90, twist: 52, side: -8, crouch: 0.18f, stride: 0.36f),
                contact = P(5, 0.6f, 1.42f, 2, -4, -90, lean: 8, crouch: 0.2f, stride: 0.5f),
                follow = P(-100, 0.48f, 1.38f, -4, -46, -90, twist: -52, crouch: 0.2f, stride: 0.48f),
            };
            var back = new AttackDef
            {
                name = "Return Cut", windup = 0.38f, active = 0.24f, impactAt = 0.5f, recovery = 0.75f, weight = 0,
                damage = 15, posture = 18, deflectPosture = 16, maxRange = mr, reach = r, arc = 80, lunge = 0.4f, sound = 0,
                anticip = P(-110, 0.42f, 1.4f, 10, -40, 90, twist: -50, crouch: 0.18f, stride: 0.38f, release: 0.2f),
                contact = P(0, 0.6f, 1.45f, 4, 4, 90, lean: 8, crouch: 0.2f, stride: 0.5f),
                follow = P(100, 0.45f, 1.55f, 12, 44, 90, twist: 48, crouch: 0.18f, stride: 0.42f),
            };
            var thrust = new AttackDef
            {
                name = "Piercing Lunge", kind = AttackKind.PerilousThrust, windup = 0.9f, active = 0.2f, impactAt = 0.5f, recovery = 1.0f, weight = 0.7f,
                damage = 28, posture = 30, maxRange = 4.4f + extraReach, reach = 4.8f + extraReach, lunge = 2.2f, sound = 0,
                anticip = P(40, 0.12f, 1.3f, 4, -40, 0, twist: -40, lean: -6, crouch: 0.26f, stride: 0.26f),
                contact = P(4, 0.75f, 1.38f, 0, -4, 0, twist: 14, lean: 18, crouch: 0.3f, stride: 0.78f),
                follow = P(4, 0.72f, 1.36f, -2, -4, 0, twist: 12, lean: 16, crouch: 0.3f, stride: 0.74f),
            };
            var reap = new AttackDef
            {
                name = "Head Reaper", kind = AttackKind.PerilousSweep, windup = 1.0f, active = 0.32f, impactAt = 0.5f, recovery = 1.1f,
                damage = 28, posture = 38, maxRange = mr + 0.4f, reach = r + 0.4f, arc = 115, lunge = 0.5f, sound = 0, phase2Only = !sp.sweepEarly, weight = 0.8f,
                anticip = P(135, 0.42f, 1.68f, 4, 55, -90, twist: 64, lean: -6, side: -8, crouch: 0.22f, stride: 0.42f),
                contact = P(0, 0.62f, 1.62f, 0, -8, -90, crouch: 0.28f, stride: 0.56f),
                follow = P(-140, 0.42f, 1.62f, 0, -58, -90, twist: -68, crouch: 0.26f, stride: 0.5f),
            };
            var draw = new AttackDef
            {
                name = "Closing Draw", windup = 0.75f, active = 0.45f, impactAt = 0.62f, recovery = 0.9f,
                damage = 22, posture = 26, deflectPosture = 22, minRange = 4f, maxRange = 8.5f, reach = 2.9f + extraReach, arc = 60, lunge = 3.8f, hop = 0.35f, sound = 0,
                anticip = P(40, 0.2f, 1.0f, -20, -30, 0, twist: -30, lean: 20, crouch: 0.38f, stride: 0.3f),
                contact = P(5, 0.6f, 1.42f, 2, -4, -90, lean: 10, crouch: 0.24f, stride: 0.56f),
                follow = P(-100, 0.48f, 1.38f, -4, -46, -90, twist: -52, crouch: 0.22f, stride: 0.5f),
            };
            var riposte = new AttackDef
            {
                name = "Riposte", windup = 0.3f, active = 0.2f, impactAt = 0.5f, recovery = 0.6f,
                damage = 12, posture = 26, deflectPosture = 12, reach = r - 0.3f, arc = 70, lunge = 0.6f, sound = 0,
                anticip = P(-60, 0.35f, 1.3f, 10, -30, 90, twist: -30, crouch: 0.16f, stride: 0.36f),
                contact = P(0, 0.62f, 1.4f, 4, 4, 90, lean: 10, crouch: 0.2f, stride: 0.5f),
                follow = P(80, 0.45f, 1.5f, 10, 40, 90, twist: 40, crouch: 0.18f, stride: 0.42f),
            };
            cut.next = back; cut.nextChance = 0.6f;
            back.next = cleave; back.nextChance = 0.35f;
            cleave.next = cut; cleave.nextChance = 0.25f;
            foreach (var a in new[] { cleave, held, cut, back, thrust, reap, draw }) b.attacks.Add(Fit(a, sp, k));
            b.counter = Fit(riposte, sp, k);
        }

        /// <summary>Staff, naginata or cross-spear: the Lancer's footwork, with weights and reach per weapon.</summary>
        static void PoleSet(Boss b, Spec sp, float k)
        {
            b.ready = Sc(P(28, 0.36f, 1.2f, 8, -28, 0, twist: -18, lean: 6, crouch: 0.12f, stride: 0.38f), k);
            b.guard = Sc(P(18, 0.36f, 1.35f, 22, -18, 0, twist: -12, lean: 4, crouch: 0.16f, stride: 0.42f), k);
            b.kneel = Sc(P(32, 0.45f, 0.75f, -40, -10, 0, twist: 10, lean: 30, crouch: 0.42f, stride: 0.5f, release: 0.75f), k);
            b.rise = Sc(P(26, 0.45f, 0.95f, -15, -15, 0, twist: 6, lean: 16, crouch: 0.28f, stride: 0.42f, release: 0.4f), k);
            b.challenge = Sc(P(40, 0.38f, 1.4f, 75, 0, 0, twist: 22, lean: -8, crouch: 0.1f, stride: 0.32f, release: 0.95f), k);
            bool staff = sp.arm == Arm.Staff, blade = sp.arm == Arm.Naginata;
            int snd = staff ? 1 : 2;

            AttackDef Jab(string name, float windup, float lunge) => new AttackDef
            {
                name = name, windup = windup, active = 0.15f, impactAt = 0.5f, recovery = 0.55f,
                damage = staff ? 10 : 12, posture = staff ? 18 : 14, deflectPosture = 14, maxRange = 3.6f, reach = 3.9f, arc = 30, lunge = lunge, sound = snd,
                anticip = P(38, 0.2f, 1.32f, 4, -38, 0, twist: -32, lean: -4, crouch: 0.14f, stride: 0.3f),
                contact = P(8, 0.72f, 1.48f, 2, -8, 0, twist: 12, lean: 12, crouch: 0.18f, stride: 0.62f),
                follow = P(10, 0.64f, 1.46f, 2, -10, 0, twist: 10, lean: 10, crouch: 0.17f, stride: 0.6f),
            };
            var jab1 = Jab(staff ? "Strike" : "Jab", 0.5f, 0.7f);
            var jab2 = Jab(staff ? "Strike II" : "Jab II", 0.32f, 0.5f); jab2.weight = 0;
            var jab3 = Jab(staff ? "Strike III" : "Jab III", 0.3f, 0.5f); jab3.weight = 0;
            jab1.next = jab2; jab1.nextChance = 0.65f;
            jab2.next = jab3; jab2.nextChance = 0.5f;
            var sweep = new AttackDef
            {
                name = blade ? "Crimson Arc" : "Wheel Sweep", windup = 0.7f, active = 0.3f, impactAt = 0.5f, recovery = 0.8f, weight = blade ? 1.4f : 1f,
                damage = 18, posture = 22, deflectPosture = 18, maxRange = 3.6f, reach = 3.9f, arc = 80, lunge = 0.4f, sound = snd,
                anticip = P(122, 0.4f, 1.5f, 14, 52, -90, twist: 56, crouch: 0.18f, stride: 0.36f),
                contact = P(10, 0.55f, 1.48f, 0, 0, -90, twist: 0, lean: 8, crouch: 0.2f, stride: 0.5f),
                follow = P(-102, 0.45f, 1.42f, -5, -48, -90, twist: -52, crouch: 0.2f, stride: 0.46f),
            };
            var returnSweep = new AttackDef
            {
                name = "Return Arc", windup = 0.4f, active = 0.28f, impactAt = 0.5f, recovery = 0.8f, weight = 0,
                damage = 16, posture = 20, deflectPosture = 16, maxRange = 3.6f, reach = 3.9f, arc = 80, lunge = 0.3f, sound = snd,
                anticip = P(-110, 0.42f, 1.45f, 10, -46, 90, twist: -50, crouch: 0.18f, stride: 0.38f),
                contact = P(-5, 0.55f, 1.48f, 0, 0, 90, lean: 8, crouch: 0.2f, stride: 0.5f),
                follow = P(105, 0.45f, 1.5f, 6, 46, 90, twist: 50, crouch: 0.2f, stride: 0.44f),
            };
            sweep.next = blade ? returnSweep : jab1; sweep.nextChance = blade ? 0.55f : 0.3f;
            var overhead = new AttackDef
            {
                name = staff ? "Falling Staff" : "Overhead", windup = 0.6f, hold = 0.55f, active = 0.28f, impactAt = 0.5f, recovery = 0.85f,
                damage = 20, posture = 24, deflectPosture = 22, maxRange = 3.6f, reach = 3.9f, arc = 40, lunge = 0.6f, sound = snd, heavy = staff,
                anticip = P(14, 0.2f, 2.0f, 150, 0, 0, twist: 10, lean: -12, crouch: 0.05f, stride: 0.3f),
                contact = P(0, 0.62f, 1.42f, -20, 0, 0, lean: 20, crouch: 0.22f, stride: 0.56f),
                follow = P(-6, 0.56f, 1.0f, -46, 0, 0, lean: 25, crouch: 0.28f, stride: 0.56f),
            };
            var thrust = new AttackDef
            {
                name = "Piercing Thrust", kind = AttackKind.PerilousThrust, windup = 1.0f, active = 0.22f, impactAt = 0.5f, recovery = 1.1f, weight = blade ? 0.5f : 0.9f,
                damage = 30, posture = 30, maxRange = 5f, reach = 5.6f, lunge = 2.3f, sound = snd,
                anticip = P(52, 0.14f, 1.36f, 2, -52, 0, twist: -46, lean: -6, crouch: 0.26f, stride: 0.26f),
                contact = P(5, 0.78f, 1.42f, 0, -5, 0, twist: 16, lean: 18, crouch: 0.3f, stride: 0.78f),
                follow = P(5, 0.74f, 1.4f, -2, -5, 0, twist: 14, lean: 16, crouch: 0.3f, stride: 0.74f),
            };
            var leap = new AttackDef
            {
                name = "Descending Leap", windup = 0.85f, active = 0.5f, impactAt = 0.62f, recovery = 1.0f,
                damage = 24, posture = 30, deflectPosture = 24, minRange = 4f, maxRange = 9f, reach = 2.8f, arc = 60, lunge = 3.9f, hop = staff ? 1.1f : 1.4f, heavy = true, sound = snd,
                anticip = P(20, 0.22f, 1.05f, 62, 0, 0, twist: 6, lean: 12, crouch: 0.36f, stride: 0.3f),
                contact = P(0, 0.6f, 1.2f, -55, 0, 0, lean: 30, crouch: 0.36f, stride: 0.5f),
                follow = P(0, 0.6f, 0.8f, -72, 0, 0, lean: 32, crouch: 0.4f, stride: 0.5f),
            };
            var reaper = new AttackDef
            {
                name = staff ? "Mountain Sweep" : "Reaping Arc", kind = AttackKind.PerilousSweep, windup = 0.9f, active = 0.34f, impactAt = 0.5f, recovery = 1.1f,
                damage = 30, posture = 40, maxRange = 4f, reach = 4.3f, arc = 120, lunge = 0.6f, sound = snd, phase2Only = !sp.sweepEarly,
                anticip = P(140, 0.38f, 1.7f, 4, 60, -90, twist: 66, lean: -6, side: -8, crouch: 0.22f, stride: 0.42f),
                contact = P(0, 0.62f, 1.62f, 0, -8, -90, twist: 0, crouch: 0.28f, stride: 0.56f),
                follow = P(-145, 0.42f, 1.6f, 0, -60, -90, twist: -70, crouch: 0.26f, stride: 0.5f),
            };
            foreach (var a in new[] { jab1, jab2, jab3, sweep, returnSweep, overhead, thrust, leap, reaper }) b.attacks.Add(Fit(a, sp, k));
            b.counter = Fit(Jab("Counter", 0.28f, 0.8f), sp, k);
        }

        /// <summary>Hammer or great axe: the Warden's heavy rhythm (slams, delays, swing strings, a duckable sweep, a leap).</summary>
        static void HeavySet(Boss b, Spec sp, float k)
        {
            b.ready = Sc(P(18, 0.55f, 1.4f, 55, 0, 0, twist: -10, lean: 6, crouch: 0.1f, stride: 0.28f), k);
            b.guard = Sc(P(6, 0.6f, 1.55f, 72, 0, 0, twist: -4, lean: 9, crouch: 0.14f, stride: 0.32f), k);
            b.kneel = Sc(P(32, 0.62f, 0.95f, -62, 0, 0, twist: 10, lean: 38, side: 6, crouch: 0.48f, stride: 0.55f, release: 0.7f), k);
            b.rise = Sc(P(22, 0.6f, 1.15f, -35, 0, 0, twist: 4, lean: 20, crouch: 0.3f, stride: 0.42f, release: 0.4f), k);
            b.challenge = Sc(P(42, 0.45f, 2.45f, 100, 10, 0, twist: 18, lean: -16, crouch: 0.14f, stride: 0.42f, release: 0.95f), k);
            bool axe = sp.arm == Arm.Axe;

            var slam = new AttackDef
            {
                name = axe ? "Splitting Blow" : "Anvil Strike", windup = 1.0f, active = 0.34f, impactAt = 0.55f, recovery = 1.15f,
                damage = 26, posture = 30, deflectPosture = 22, maxRange = 3.6f, reach = 3.9f, arc = 40, lunge = 0.7f, heavy = true, sound = 1,
                anticip = P(4, 0.25f, 2.65f, 145, 0, 0, twist: 6, lean: -14, crouch: 0.05f, stride: 0.36f),
                contact = P(0, 0.88f, 0.95f, -35, 0, 0, twist: -2, lean: 30, crouch: 0.34f, stride: 0.58f),
                follow = P(-4, 0.88f, 0.55f, -58, 0, 0, twist: -4, lean: 34, crouch: 0.4f, stride: 0.58f),
            };
            var delayed = new AttackDef
            {
                name = "Held Blow", windup = 0.85f, hold = 0.7f, active = 0.32f, impactAt = 0.55f, recovery = 1.1f, weight = 0.7f,
                damage = 26, posture = 30, deflectPosture = 24, maxRange = 3.6f, reach = 3.9f, arc = 40, lunge = 0.7f, heavy = true, sound = 1,
                anticip = P(55, 0.3f, 2.45f, 160, 25, 0, twist: 32, lean: -10, side: -6, crouch: 0.1f, stride: 0.38f),
                contact = slam.contact, follow = slam.follow,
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
                name = "Backswing", windup = 0.42f, active = 0.28f, impactAt = 0.5f, recovery = 0.9f, weight = 0,
                damage = 18, posture = 22, deflectPosture = 16, maxRange = 3.4f, reach = 3.7f, arc = 75, lunge = 0.35f, sound = 1,
                anticip = P(-112, 0.5f, 1.6f, 14, -38, 90, twist: -52, crouch: 0.18f, stride: 0.36f, release: 0.25f),
                contact = P(0, 0.8f, 1.55f, 5, 5, 90, twist: 0, lean: 8, crouch: 0.2f, stride: 0.46f),
                follow = P(98, 0.55f, 1.65f, 10, 42, 90, twist: 46, crouch: 0.18f, stride: 0.4f),
            };
            var sweep = new AttackDef
            {
                name = axe ? "Storm Reap" : "Forge Sweep", kind = AttackKind.PerilousSweep, windup = 1.15f, active = 0.4f, impactAt = 0.5f, recovery = 1.3f, weight = 0.8f,
                damage = 32, posture = 40, maxRange = 3.8f, reach = 4.1f, arc = 110, lunge = 0.3f, sound = 1,
                anticip = P(135, 0.5f, 1.75f, 6, 45, -90, twist: 62, lean: -6, side: -10, crouch: 0.24f, stride: 0.46f),
                contact = P(0, 0.9f, 1.65f, 0, -10, -90, twist: 0, crouch: 0.3f, stride: 0.56f),
                follow = P(-140, 0.6f, 1.65f, 0, -48, -90, twist: -66, crouch: 0.28f, stride: 0.5f),
            };
            var leap = new AttackDef
            {
                name = axe ? "Thunderfall" : "Quake", windup = 0.9f, active = 0.55f, impactAt = 0.62f, recovery = 1.2f,
                damage = 24, posture = 30, deflectPosture = 24, minRange = 4.2f, maxRange = 8.5f, reach = 3.2f, arc = 60, lunge = 3.8f, hop = 1.0f, heavy = true, sound = 1,
                anticip = P(10, 0.3f, 2.2f, 130, 0, 0, twist: 4, lean: 18, crouch: 0.4f, stride: 0.3f),
                contact = slam.contact, follow = slam.follow,
            };
            var shove = new AttackDef
            {
                name = "Shove", windup = 0.35f, active = 0.2f, impactAt = 0.5f, recovery = 0.7f,
                damage = 12, posture = 30, deflectPosture = 12, reach = 2.8f, arc = 70, lunge = 0.6f, sound = 1,
                anticip = P(10, 0.3f, 1.7f, 80, 0, 0, twist: 12, lean: -6, crouch: 0.12f, stride: 0.3f),
                contact = P(0, 0.85f, 1.65f, 82, 0, 0, twist: -6, lean: 16, crouch: 0.16f, stride: 0.5f),
                follow = P(0, 0.8f, 1.6f, 80, 0, 0, twist: -4, lean: 14, crouch: 0.16f, stride: 0.5f),
            };
            swing.next = backswing; swing.nextChance = axe ? 0.65f : 0.5f;
            backswing.next = slam; backswing.nextChance = 0.35f;
            foreach (var a in new[] { slam, delayed, swing, backswing, sweep, leap }) b.attacks.Add(Fit(a, sp, k));
            b.counter = Fit(shove, sp, k);
        }
    }
}
