using System.Collections.Generic;
using UnityEngine;

namespace Fieldhouse
{
    /// <summary>
    /// The ballpark, at night. Regulation field (90 ft bases, 60 ft 6 in to the rubber, 325-400 ft fences), a two-deck
    /// seating bowl with a crowd, outfield bleachers, a batter's eye, a video board, and a downtown skyline beyond
    /// centre field. Built for VR: one shadow-casting light, light towers as emissive panels with halos and haze
    /// cones (no real spot lights), the crowd as one mesh of cards, and everything static merged into batches.
    /// </summary>
    public static partial class World
    {
        static readonly Color Navy = new Color(0.07f, 0.12f, 0.28f), Red = new Color(0.72f, 0.1f, 0.1f), Gold = new Color(1f, 0.78f, 0.3f);

        public static Area Diamond()
        {
            var a = NewArea("Diamond");
            a.room = Sfx.Room.Stadium;
            a.mood = new Mood
            {
                skyCube = Art.NightSky(8f), skyExposure = 1.15f,
                // the key light is the bank of lights behind and above home plate, slightly first-base side
                sun = new Color(0.97f, 0.97f, 1f), sunIntensity = 1.75f, sunEuler = new Vector3(52, 12, 0),
                ambientSky = new Color(0.2f, 0.24f, 0.36f), ambientEquator = new Color(0.2f, 0.21f, 0.24f), ambientGround = new Color(0.09f, 0.12f, 0.07f),
                fog = new Color(0.045f, 0.055f, 0.085f), fogStart = 90f, fogEnd = 480f,
                exposure = 0.15f, contrast = 16f, saturation = 6f, bloom = 0.85f, bloomThreshold = 1.05f, vignette = 0.22f,
                shadows = new Color(0.95f, 0.98f, 1.06f, 0f), highlights = new Color(1.04f, 1.01f, 0.96f, 0f),
            };
            var s = a.root;

            Field(s);
            Bowl(s);
            Outfield(s, a);
            Turtle(s);
            var machine = Machine(s);
            a.anchors["machine"] = machine;

            // collision: the ground (the fence is handled by the drill, which also scores home runs)
            a.shapes.Add(new PlaneShape { point = Vector3.zero, normal = Vector3.up, surface = Surface.Grass, restitution = 0.42f, friction = 0.55f });

            a.spawn = new Vector3(-0.97f, 0, -0.2f);
            a.spawnYaw = 90f;
            a.clamp = p => new Vector3(Mathf.Clamp(p.x, -14f, 14f), p.y, Mathf.Clamp(p.z, -6f, 10f));
            Art.Batch(s, a.dyn, machine);
            return a;
        }

        // ================================================================== the field

        static void Field(Transform s)
        {
            // grass everywhere, diamond-mowed: a 9 m checkerboard turned 45 degrees, with fine blades on top
            var grassD = Art.GrassDetail(out var grassDN);
            var grass = Mat.Detailed(Color.white, Art.Mow, null, grassD, grassDN, Vector2.one, Vector2.one * 15f, 0.12f, 1f, 0.6f);
            const float G = 260f;
            var corners = new[] { new Vector3(-G, 0, -G), new Vector3(G, 0, -G), new Vector3(G, 0, G), new Vector3(-G, 0, G) };
            var r45 = Quaternion.Euler(0, 45, 0);
            Build.Mesh(Flat(corners, p => { var q = r45 * p; return new Vector2(q.x, q.z) / 18f; }), s, Vector3.zero, grass, default, null, false);

            var clayD = Art.Clay(out var clayN);
            var dirt = Mat.Textured(clayD, clayN, new Color(0.5f, 0.35f, 0.26f), 0.08f, 0f, null, 0.9f);
            System.Func<Vector3, Vector2> dirtUv = p => new Vector2(p.x, p.z) / 1.6f;

            // the infield skin: inside the arc 95 ft from the rubber, a little wider than the foul lines
            var M = new Vector3(0, 0, MoundDist);
            const float R = 28.96f;
            var skin = new List<Vector3> { Vector3.zero };
            float phiL = ArcPhi(M, R, -48f), phiR = ArcPhi(M, R, 48f);
            for (int i = 0; i <= 48; i++)
            {
                float phi = Mathf.Lerp(phiL, phiR, i / 48f) * Mathf.Deg2Rad;
                skin.Add(M + new Vector3(Mathf.Sin(phi), 0, Mathf.Cos(phi)) * R);
            }
            Build.Mesh(Flat(skin.ToArray(), dirtUv), s, new Vector3(0, 0.012f, 0), dirt, default, null, false);

            // infield grass: the square inside the base paths
            var d = BaseDist / Mathf.Sqrt(2f);
            float inset = 1.35f;
            var sq = new[] { new Vector3(0, 0, inset + 1.2f), new Vector3(d - inset, 0, d), new Vector3(0, 0, 2 * d - inset), new Vector3(-d + inset, 0, d) };
            Build.Mesh(Flat(sq, p => { var q = r45 * p; return new Vector2(q.x, q.z) / 18f; }), s, new Vector3(0, 0.022f, 0), grass, default, null, false);
            // dirt circles: home plate (13 ft), the mound (9 ft), and cut-outs at the bases
            Build.Mesh(Flat(Circle(Vector3.zero, 3.96f, 48), dirtUv), s, new Vector3(0, 0.03f, 0), dirt, default, null, false);
            Build.Mesh(Flat(Circle(M, 2.74f, 40), dirtUv), s, new Vector3(0, 0.03f, 0), dirt, default, null, false);
            Build.Mesh(Meshes.Lathe(new[] { new Vector2(2.7f, 0f), new Vector2(2.0f, 0.1f), new Vector2(1.2f, 0.22f), new Vector2(0.6f, 0.25f), new Vector2(0.001f, 0.25f) }, 40), s, M + Vector3.up * 0.03f, dirt, default, null, false);
            foreach (var bp in new[] { new Vector3(d, 0, d), new Vector3(-d, 0, d) })
                Build.Mesh(Flat(Circle(bp, 2.0f, 32), dirtUv), s, new Vector3(0, 0.03f, 0), dirt, default, null, false);

            // home plate with its black bevel, bases, the rubber
            var white = Mat.Lit(new Color(0.97f, 0.97f, 0.95f), 0.45f);
            var black = Mat.Lit(new Color(0.05f, 0.05f, 0.05f), 0.3f);
            Build.Mesh(Flat(Pentagon(PlateHalf + 0.012f), null), s, new Vector3(0, 0.038f, -0.43f), black, default, null, false);
            Build.Mesh(Flat(Pentagon(PlateHalf), null), s, new Vector3(0, 0.045f, -0.43f), white, default, null, false);
            foreach (var bpos in new[] { new Vector3(d, 0, d), new Vector3(0, 0, 2 * d), new Vector3(-d, 0, d) })
            {
                Build.Mesh(Meshes.RoundedBox(new Vector3(0.38f, 0.09f, 0.38f), 0.025f), s, bpos + Vector3.up * 0.045f, white, new Vector3(0, 45, 0), null, true);
                Art.Blob(s, bpos, new Vector2(0.75f, 0.75f), 0.35f, 45f);
            }
            Build.Mesh(Meshes.RoundedBox(new Vector3(0.61f, 0.05f, 0.15f), 0.01f), s, new Vector3(0, 0.28f, MoundDist), white, default, null, true);

            // chalk: foul lines to the poles, batter's and catcher's boxes, coaches' boxes, on-deck circles
            var chalk = Mat.Lit(new Color(0.98f, 0.98f, 0.96f), 0.15f);
            Line(s, new Vector3(0, 0, -0.43f), Bearing(45) * FenceAt(45) + new Vector3(0, 0, -0.43f), 0.08f, chalk);
            Line(s, new Vector3(0, 0, -0.43f), Bearing(-45) * FenceAt(-45) + new Vector3(0, 0, -0.43f), 0.08f, chalk);
            for (int side = -1; side <= 1; side += 2)
                Rect(s, new Vector3(side * 0.97f, 0, -0.215f), 1.22f, 1.83f, 0.06f, chalk);
            Rect(s, new Vector3(0, 0, -2.0f), 1.09f, 2.4f, 0.06f, chalk);
            foreach (var cb in new[] { new Vector3(d + 4.6f, 0, d - 1.5f), new Vector3(-d - 4.6f, 0, d - 1.5f) })
                Rect(s, cb, 3.05f, 6.1f, 0.06f, chalk);
            var onDeck = Mat.Lit(Navy * 1.2f, 0.25f, 0f, Surf.Cloth, 3f);
            foreach (var od in new[] { new Vector3(-9.5f, 0, -3.2f), new Vector3(9.5f, 0, -3.2f) })
            {
                Build.Mesh(Flat(Circle(od, 0.76f, 32), null), s, new Vector3(0, 0.028f, 0), onDeck, default, null, false);
                Ring(s, od + Vector3.up * 0.032f, 0.76f, 0.05f, chalk);
                var t = Build.Text(s, "FH", od + Vector3.up * 0.036f, 0.5f, Gold, TextAnchor.MiddleCenter, true);
                t.transform.localRotation = Quaternion.Euler(90, 0, 0);
            }
        }

        static float ArcPhi(Vector3 M, float R, float bearing)
        {
            var dir = Bearing(bearing);
            float b = Vector3.Dot(dir, M), c = M.sqrMagnitude - R * R;
            float t = b + Mathf.Sqrt(b * b - c);
            var p = dir * t - M;
            return Mathf.Atan2(p.x, p.z) * Mathf.Rad2Deg;
        }

        static Vector3[] Circle(Vector3 c, float r, int seg)
        {
            var p = new Vector3[seg];
            for (int i = 0; i < seg; i++) p[i] = c + Bearing(i * 360f / seg) * r;
            return p;
        }

        static Vector3[] Pentagon(float half) => new[]
        {
            new Vector3(-half, 0, 0.43f), new Vector3(half, 0, 0.43f), new Vector3(half, 0, 0.215f), new Vector3(0, 0, 0f), new Vector3(-half, 0, 0.215f),
        };

        /// <summary>A flat convex polygon (fan from the first point) with UVs from a function of position.</summary>
        static Mesh Flat(Vector3[] pts, System.Func<Vector3, Vector2> uvOf)
        {
            var v = new List<Vector3>(pts);
            var uv = new List<Vector2>();
            foreach (var p in pts) uv.Add(uvOf != null ? uvOf(p) : new Vector2(p.x, p.z));
            var t = new List<int>();
            for (int i = 1; i < pts.Length - 1; i++) { t.Add(0); t.Add(i); t.Add(i + 1); }
            return FlatMesh(v, uv, t);
        }

        // ================================================================== the seating bowl

        /// <summary>
        /// The bowl follows the foul lines: a path down the left-field line to home, around behind the plate, and out
        /// the right-field line, with outward normals. Offsets from it are distances into foul territory.
        /// </summary>
        static void BowlPath(float tMax, float step, out List<Vector3> path, out List<Vector3> outward)
        {
            path = new List<Vector3>();
            outward = new List<Vector3>();
            var dL = Bearing(-45f); var nL = Bearing(-135f);
            var dR = Bearing(45f); var nR = Bearing(135f);
            for (float t = tMax; t > 0.01f; t -= step) { path.Add(dL * t); outward.Add(nL); }
            for (float b = -135f; b >= -225f; b -= 4f) { path.Add(Vector3.zero); outward.Add(Bearing(b)); }
            for (float t = step; t <= tMax + 0.01f; t += step) { path.Add(dR * t); outward.Add(nR); }
        }

        static void Bowl(Transform s)
        {
            var concD = Art.Concrete(out var concN);
            var concrete = Mat.Textured(concD, concN, new Color(0.62f, 0.62f, 0.64f), 0.12f, 0f, new Vector2(0.25f, 0.25f), 0.6f);
            var padD = Art.Padding(out var padN);
            var wallPad = Mat.Textured(padD, padN, Navy, 0.35f, 0f, new Vector2(1f / 2.4f, 1f / 1.3f), 0.8f);
            var darkSteel = Mat.Lit(new Color(0.09f, 0.1f, 0.12f), 0.45f, 0.6f, Surf.Metal, 2f);
            var seatsList = new List<(List<Vector3> path, List<Vector3> outw, float fill)>();

            // ---- lower bowl: padded front wall, 24 rows, the concourse wall at the back
            BowlPath(96f, 4f, out var p1, out var n1);
            Build.Mesh(Art.Sweep("bowlFront", p1, n1, new[] { new Vector2(16f, 0f), new Vector2(16f, 1.3f) }), s, Vector3.zero, wallPad, default, null, true);
            var stairsL = Art.Stairs(16f, 1.3f, 24, 0.85f, 0.4f, out var vL);
            Build.Mesh(Art.Sweep("bowlLower", p1, n1, stairsL, vL), s, Vector3.zero, concrete, default, null, true);
            float topL = 1.3f + 24 * 0.4f;
            Build.Mesh(Art.Sweep("bowlLowerBack", p1, n1, new[] { new Vector2(16f + 24 * 0.85f, topL), new Vector2(16f + 24 * 0.85f, topL + 1.1f) }), s, Vector3.zero, concrete, default, null, true);
            Build.Mesh(Art.ProfileCap(p1[0], n1[0], Append(stairsL, new Vector2(16f + 24 * 0.85f, topL + 1.1f)), false), s, Vector3.zero, concrete, default, null, true);
            Build.Mesh(Art.ProfileCap(p1[p1.Count - 1], n1[n1.Count - 1], Append(stairsL, new Vector2(16f + 24 * 0.85f, topL + 1.1f)), true), s, Vector3.zero, concrete, default, null, true);
            for (int r = 0; r < 24; r++)
            {
                float fill = r < 3 ? 0.92f : 0.82f - r * 0.012f;
                seatsList.Add((Art.Offset(p1, n1, 16f + r * 0.85f + 0.42f, 1.3f + r * 0.4f), n1, fill));
            }
            // rail on the front wall
            Build.Mesh(Art.Sweep("bowlRail", p1, n1, new[] { new Vector2(15.98f, 1.3f), new Vector2(15.98f, 1.36f), new Vector2(16.25f, 1.36f) }), s, Vector3.zero, darkSteel, default, null, false);

            // ---- upper deck: fascia with a ribbon board, 20 steeper rows, the soffit underneath, a roof with lights
            BowlPath(74f, 4f, out var p2, out var n2);
            float uo = 36.6f, uh = 15.6f;
            Build.Mesh(Art.Sweep("deckFascia", p2, n2, new[] { new Vector2(uo, 12.6f), new Vector2(uo, uh) }), s, Vector3.zero, Mat.Lit(new Color(0.1f, 0.11f, 0.14f), 0.3f, 0.2f, Surf.Metal, 1f), default, null, true);
            var ribbon = Mat.Glow(Navy * 1.6f, 1.2f);
            Build.Mesh(Art.Sweep("ribbon", p2, n2, new[] { new Vector2(uo - 0.05f, 13.3f), new Vector2(uo - 0.05f, 14.6f) }), s, Vector3.zero, ribbon, default, null, false);
            var stairsU = Art.Stairs(uo, uh, 20, 0.85f, 0.55f, out var vU);
            Build.Mesh(Art.Sweep("deckUpper", p2, n2, stairsU, vU), s, Vector3.zero, concrete, default, null, true);
            float uTopO = uo + 20 * 0.85f, uTopH = uh + 20 * 0.55f;
            Build.Mesh(Art.Sweep("deckBack", p2, n2, new[] { new Vector2(uTopO, uTopH), new Vector2(uTopO, uTopH + 3.5f) }), s, Vector3.zero, concrete, default, null, true);
            Build.Mesh(Art.Sweep("deckSoffit", p2, n2, new[] { new Vector2(uTopO, 12.4f), new Vector2(uo, 12.6f) }), s, Vector3.zero, Mat.Lit(new Color(0.16f, 0.16f, 0.18f), 0.1f), default, null, true);
            var capU = Append(new[] { new Vector2(uo, 12.6f) }, stairsU);
            capU = Append(capU, new Vector2(uTopO, uTopH + 3.5f));
            Build.Mesh(Art.ProfileCap(p2[0], n2[0], capU, false, 12.4f), s, Vector3.zero, concrete, default, null, true);
            Build.Mesh(Art.ProfileCap(p2[p2.Count - 1], n2[n2.Count - 1], capU, true, 12.4f), s, Vector3.zero, concrete, default, null, true);
            for (int r = 0; r < 20; r++)
                seatsList.Add((Art.Offset(p2, n2, uo + r * 0.85f + 0.42f, uh + r * 0.55f), n2, 0.74f - r * 0.01f));
            // ribbon-board text, glowing, every ~22 m
            var ribbonPath = Art.Offset(p2, n2, uo - 0.6f, 13.95f);
            float accR = 0f;
            int msg = 0;
            string[] ribbonText = { "F I E L D H O U S E", "BATTING PRACTICE", "F I E L D H O U S E", "SPORTS ACADEMY" };
            for (int i = 1; i < ribbonPath.Count; i++)
            {
                accR += (ribbonPath[i] - ribbonPath[i - 1]).magnitude;
                if (accR < 22f) continue;
                accR = 0f;
                var t = Build.Text(s, ribbonText[msg++ % ribbonText.Length], ribbonPath[i], 0.75f, new Color(1f, 0.9f, 0.6f), TextAnchor.MiddleCenter, true);
                t.transform.rotation = Quaternion.LookRotation(n2[i]);
            }

            // roof canopy over the upper deck, columns at the back, and light banks along its front edge
            var roofM = Mat.Lit(new Color(0.12f, 0.13f, 0.15f), 0.3f, 0.5f, Surf.Metal, 1f);
            BowlPath(70f, 5f, out var p3, out var n3);
            float ro = 43.5f, rh = 33.5f, ro2 = uTopO + 2f;
            Build.Mesh(Art.Sweep("roofUnder", p3, n3, new[] { new Vector2(ro2, rh + 1.3f), new Vector2(ro, rh) }), s, Vector3.zero, Mat.Lit(new Color(0.08f, 0.085f, 0.1f), 0.2f), default, null, true);
            Build.Mesh(Art.Sweep("roofEdge", p3, n3, new[] { new Vector2(ro, rh), new Vector2(ro, rh + 1.2f) }), s, Vector3.zero, roofM, default, null, true);
            Build.Mesh(Art.Sweep("roofTop", p3, n3, new[] { new Vector2(ro, rh + 1.2f), new Vector2(ro2, rh + 2.4f) }), s, Vector3.zero, roofM, default, null, true);
            var columnPath = Art.Offset(p3, n3, uTopO + 1.2f, 0f);
            for (int i = 0; i < columnPath.Count; i += 3)
                Build.Prim(PrimitiveType.Cube, s, columnPath[i] + Vector3.up * (uTopH + (rh + 1.3f - uTopH) / 2f), new Vector3(0.6f, rh + 1.3f - uTopH, 0.6f), darkSteel, default, false);
            // the lights: banks of lamps on the roof edge, aimed at the infield, with glow and a faint beam
            var lampsPath = Art.Offset(p3, n3, ro + 0.6f, rh + 2.4f);
            for (int i = 2; i < lampsPath.Count - 1; i += 4)
                LightBank(s, lampsPath[i], new Vector3(0, 0, 25f), 9f, 3.2f, i % 8 == 2);

            // ---- backstop net behind home and along the lines to the dugouts, on thin cables
            BowlPath(34f, 2f, out var p4, out var n4);
            var netM = Mat.AlphaBlend(new Color(0.08f, 0.08f, 0.09f, 0.75f), Tex.Netting);
            netM.mainTextureScale = new Vector2(7f, 7f);
            Build.Mesh(Art.Sweep("backstop", p4, n4, new[] { new Vector2(15.9f, 1.3f), new Vector2(15.9f, 10.5f) }), s, Vector3.zero, netM, default, null, false);
            Build.Mesh(Art.Sweep("backstopTop", p4, n4, new[] { new Vector2(15.88f, 10.45f), new Vector2(15.88f, 10.55f) }), s, Vector3.zero, darkSteel, default, null, false);
            var postPath = Art.Offset(p4, n4, 15.9f, 0f);
            for (int i = 0; i < postPath.Count; i += 4)
                Build.Prim(PrimitiveType.Cylinder, s, postPath[i] + Vector3.up * 5.9f, new Vector3(0.06f, 4.6f, 0.06f), darkSteel, default, false);

            // ---- ads on the front wall behind home (where the camera sees them every pitch)
            string[] ads = { "FIELDHOUSE ACADEMY", "SUMMIT ATHLETIC CLUB", "RIVERSIDE BANK", "CITY TRANSIT  -  RIDE TO THE GAME" };
            Color[] adCol = { Navy, new Color(0.12f, 0.35f, 0.2f), new Color(0.5f, 0.08f, 0.1f), new Color(0.15f, 0.15f, 0.17f) };
            for (int k = 0; k < 6; k++)
            {
                float b = -144f - k * 14.4f;
                var dir = Bearing(b);
                var at = dir * 15.93f + Vector3.up * 0.68f;
                var q = Quaternion.LookRotation(dir);
                var panel = Build.Prim(PrimitiveType.Quad, s, at, new Vector3(3.2f, 0.95f, 1f), Mat.Glow(adCol[k % 4] * 1.3f, 0.9f), default, false);
                panel.transform.rotation = q;
                var t = Build.Text(s, ads[k % 4], at - dir * 0.01f, 0.3f, Color.white, TextAnchor.MiddleCenter, true);
                t.transform.rotation = q;
            }

            // ---- dugouts along both lines
            for (int side = -1; side <= 1; side += 2) Dugout(s, side);

            // ---- the crowd: one mesh for all of it
            var cv = new List<Vector3>(); var cn = new List<Vector3>(); var cuv = new List<Vector2>(); var ct = new List<int>();
            int seed = 0;
            foreach (var row in seatsList) Art.CrowdRow(cv, cn, cuv, ct, row.path, row.outw, 0.55f, row.fill, seed++, 18);
            var crowdM = Mat.Cutout(Art.CrowdAtlas, new Color(0.85f, 0.85f, 0.85f), 0.1f);
            crowdM.SetFloat("_Cutoff", 0.4f);
            crowdM.SetFloat("_AlphaToMask", 1f);
            Build.Mesh(Art.MakeMesh("crowd", cv, cn, cuv, ct), s, Vector3.zero, crowdM, default, null, false);
        }

        static Vector2[] Append(Vector2[] a, params Vector2[] b)
        {
            var r = new Vector2[a.Length + b.Length];
            a.CopyTo(r, 0);
            b.CopyTo(r, a.Length);
            return r;
        }

        static void Dugout(Transform s, int side)
        {
            var d = Bearing(45f * side);
            var n = Bearing(side > 0 ? 135f : -135f);
            var q = Quaternion.LookRotation(d, Vector3.up);
            var c = d * 22f + n * 12.5f;
            var dark = Mat.Lit(new Color(0.03f, 0.035f, 0.045f), 0.1f);
            var roofM = Mat.Lit(Navy, 0.4f, 0.1f, Surf.Metal, 1f);
            var padM = Mat.Lit(Navy * 1.1f, 0.35f, 0f, Surf.Cloth, 2f);
            var e = q.eulerAngles;
            // the shaded inside: back wall, ends and floor (the roof's shadow does the rest)
            Build.Prim(PrimitiveType.Cube, s, c + Vector3.up * 1.15f + n * 3.4f, new Vector3(0.2f, 2.3f, 15f), dark, e, true);
            Build.Prim(PrimitiveType.Cube, s, c + Vector3.up * 1.15f + d * 7.5f, new Vector3(7.2f, 2.3f, 0.2f), dark, e, true);
            Build.Prim(PrimitiveType.Cube, s, c + Vector3.up * 1.15f - d * 7.5f, new Vector3(7.2f, 2.3f, 0.2f), dark, e, true);
            Build.Prim(PrimitiveType.Cube, s, c + Vector3.up * 0.02f, new Vector3(7.2f, 0.02f, 15f), dark, e, false);
            Build.Prim(PrimitiveType.Cube, s, c + Vector3.up * 2.3f - n * 0.3f, new Vector3(8.2f, 0.25f, 15.6f), roofM, e, true);   // roof
            Build.Prim(PrimitiveType.Cube, s, c + Vector3.up * 2.15f - n * 4.15f, new Vector3(0.2f, 0.4f, 15.6f), padM, e, false);   // roof lip
            Build.Prim(PrimitiveType.Cube, s, c + Vector3.up * 0.55f - n * 3.75f, new Vector3(0.25f, 1.1f, 15f), padM, e, true);      // padded front wall
            Build.Prim(PrimitiveType.Cylinder, s, c + Vector3.up * 1.15f - n * 3.75f, new Vector3(0.06f, 7.5f, 0.06f), Mat.Lit(new Color(0.1f, 0.1f, 0.12f), 0.5f, 0.6f), e + new Vector3(90, 0, 0), false);
            var t = Build.Text(s, side > 0 ? "HOME" : "VISITORS", c + Vector3.up * 2.15f - n * 4.27f, 0.28f, Color.white, TextAnchor.MiddleCenter, true);
            t.transform.rotation = Quaternion.LookRotation(n);
            // a few players on the bench rail
            for (int k = 0; k < 4; k++)
            {
                var at = c - n * 3.4f + d * (-5f + k * 3.1f + (k % 2) * 0.6f);
                Silhouette(s, at, Quaternion.LookRotation(-n), side > 0 ? Navy : new Color(0.55f, 0.55f, 0.58f), k);
            }
        }

        /// <summary>A simple standing figure leaning on a rail, for background life (dugouts, bullpens).</summary>
        static void Silhouette(Transform s, Vector3 feet, Quaternion facing, Color kit, int seed)
        {
            var shirt = Mat.Cloth(kit);
            var pants = Mat.Cloth(new Color(0.88f, 0.88f, 0.85f));
            var skin = Mat.Lit(seed % 2 == 0 ? new Color(0.78f, 0.57f, 0.42f) : new Color(0.45f, 0.31f, 0.22f), 0.35f);
            var cap = Mat.Lit(kit * 0.8f, 0.3f);
            var root = Build.Empty("Player", s, feet);
            root.rotation = facing * Quaternion.Euler(0, (seed * 37) % 30 - 15, 0);
            Build.Mesh(Meshes.RoundedBox(new Vector3(0.36f, 0.55f, 0.22f), 0.09f), root, new Vector3(0, 1.32f, 0), shirt, new Vector3(8, 0, 0), null, true);
            Build.Mesh(Meshes.RoundedBox(new Vector3(0.32f, 0.85f, 0.2f), 0.08f), root, new Vector3(0, 0.55f, 0), pants, default, null, true);
            Build.Prim(PrimitiveType.Sphere, root, new Vector3(0, 1.72f, 0.04f), new Vector3(0.19f, 0.22f, 0.2f), skin, default, true);
            Build.Prim(PrimitiveType.Sphere, root, new Vector3(0, 1.78f, 0.03f), new Vector3(0.21f, 0.13f, 0.22f), cap, default, false);
            Build.Mesh(Meshes.RoundedBox(new Vector3(0.18f, 0.015f, 0.1f), 0.005f), root, new Vector3(0, 1.76f, 0.14f), cap, new Vector3(-5, 0, 0), null, false);
            for (int k = -1; k <= 1; k += 2)
                Build.Mesh(Meshes.Limb(0.55f, 0.05f, 0.04f), root, new Vector3(k * 0.22f, 1.55f, 0.02f), shirt, new Vector3(150, k * 10, 0), null, false);
        }

        // ================================================================== beyond the infield

        static void Outfield(Transform s, Area a)
        {
            var clayD = Art.Clay(out var clayN);
            var track = Mat.Textured(clayD, clayN, new Color(0.5f, 0.33f, 0.24f), 0.08f, 0f, null, 0.8f);
            // warning track: 15 ft of dirt inside the wall
            {
                var v = new List<Vector3>(); var uv = new List<Vector2>(); var t = new List<int>();
                const int seg = 90;
                for (int i = 0; i <= seg; i++)
                {
                    float b = Mathf.Lerp(-47f, 47f, i / (float)seg);
                    var dir = Bearing(b);
                    var pIn = dir * (FenceAt(b) - 4.6f); var pOut = dir * (FenceAt(b) + 0.3f);
                    v.Add(pIn); v.Add(pOut);
                    uv.Add(new Vector2(pIn.x, pIn.z) / 1.6f); uv.Add(new Vector2(pOut.x, pOut.z) / 1.6f);
                    if (i < seg) { int k = i * 2; t.AddRange(new[] { k, k + 1, k + 2, k + 1, k + 3, k + 2 }); }
                }
                Build.Mesh(FlatMesh(v, uv, t), s, new Vector3(0, 0.05f, 0), track, default, null, false);
            }

            // the wall: padded, dark green, yellow home-run line, distance numbers, a few ad panels
            var padD = Art.Padding(out var padN);
            var wallM = Mat.Textured(padD, padN, new Color(0.07f, 0.2f, 0.13f), 0.3f, 0f, new Vector2(1.5f, 1f), 0.8f);
            var yellow = Mat.Glow(new Color(1f, 0.82f, 0.15f), 0.5f);
            const int segs = 64;
            for (int i = 0; i < segs; i++)
            {
                float b0 = Mathf.Lerp(-46f, 46f, i / (float)segs), b1 = Mathf.Lerp(-46f, 46f, (i + 1) / (float)segs);
                var p0 = Bearing(b0) * FenceAt(b0);
                var p1 = Bearing(b1) * FenceAt(b1);
                var mid = (p0 + p1) / 2f;
                float len = (p1 - p0).magnitude + 0.05f;
                var rot = Quaternion.LookRotation(p1 - p0).eulerAngles;
                Build.Prim(PrimitiveType.Cube, s, mid + Vector3.up * FenceHeight / 2f, new Vector3(0.35f, FenceHeight, len), wallM, rot);
                Build.Prim(PrimitiveType.Cube, s, mid + Vector3.up * (FenceHeight + 0.04f), new Vector3(0.4f, 0.08f, len), yellow, rot, false);
            }
            foreach (float bm in new[] { -45f, -23f, 0f, 23f, 45f })
            {
                int feet = Mathf.RoundToInt(FenceAt(bm) * 3.281f);
                var t = Build.Text(s, feet.ToString(), Bearing(bm) * (FenceAt(bm) - 0.19f) + Vector3.up * 1.35f, 1.25f, new Color(1f, 0.97f, 0.9f), TextAnchor.MiddleCenter, true);
                t.transform.rotation = Quaternion.LookRotation(Bearing(bm));
            }
            string[] ads = { "RIVERSIDE BANK", "SUMMIT ATHLETIC", "FIELDHOUSE ACADEMY", "NORTH END PIZZA" };
            Color[] adCol = { new Color(0.5f, 0.08f, 0.1f), new Color(0.1f, 0.3f, 0.5f), Navy, new Color(0.9f, 0.55f, 0.1f) };
            float[] adB = { -36f, -28f, 28f, 36f };
            for (int k = 0; k < 4; k++)
            {
                var dir = Bearing(adB[k]);
                var at = dir * (FenceAt(adB[k]) - 0.19f) + Vector3.up * 1.4f;
                var q = Quaternion.LookRotation(dir);
                var panel = Build.Prim(PrimitiveType.Quad, s, at, new Vector3(6.5f, 1.6f, 1f), Mat.Lit(adCol[k], 0.4f), default, false);
                panel.transform.rotation = q;
                var t = Build.Text(s, ads[k], at - dir * 0.01f, 0.6f, Color.white, TextAnchor.MiddleCenter, true);
                t.transform.rotation = q;
            }

            // foul poles with their screens
            var pole = Mat.Glow(new Color(1f, 0.8f, 0.1f), 0.7f);
            foreach (float b in new[] { -45f, 45f })
            {
                var p = Bearing(b) * FenceAt(b);
                Build.Prim(PrimitiveType.Cylinder, s, p + Vector3.up * 14f, new Vector3(0.3f, 14f, 0.3f), pole);
                var wing = Build.Prim(PrimitiveType.Quad, s, p + Vector3.up * 12f + Bearing(b - Mathf.Sign(b) * 90f) * 0.45f, new Vector3(0.8f, 20f, 1f), Mat.AlphaBlend(new Color(1f, 0.85f, 0.2f, 0.6f), Tex.Netting), default, false);
                wing.transform.rotation = Quaternion.LookRotation(Bearing(b));
            }

            // outfield bleachers in left and right, the batter's eye in centre
            var concD = Art.Concrete(out var concN);
            var concrete = Mat.Textured(concD, concN, new Color(0.6f, 0.6f, 0.62f), 0.12f, 0f, new Vector2(0.25f, 0.25f), 0.6f);
            var cv = new List<Vector3>(); var cn = new List<Vector3>(); var cuv = new List<Vector2>(); var ct = new List<int>();
            int seed = 100;
            foreach (var range in new[] { new Vector2(-14f, -44.5f), new Vector2(44.5f, 14f) })
            {
                // walk right to left (decreasing bearing) so the treads face up
                var path = new List<Vector3>(); var outw = new List<Vector3>();
                for (float b = range.x; b >= range.y - 0.01f; b -= 1.5f) { path.Add(Bearing(b) * FenceAt(b)); outw.Add(Bearing(b)); }
                var front = new[] { new Vector2(0.35f, 0f), new Vector2(0.35f, 3.3f) };
                Build.Mesh(Art.Sweep("bleachFront", path, outw, front), s, Vector3.zero, concrete, default, null, true);
                var st = Art.Stairs(0.35f, 3.3f, 16, 0.85f, 0.5f, out var vv);
                Build.Mesh(Art.Sweep("bleachers", path, outw, st, vv), s, Vector3.zero, concrete, default, null, true);
                float to = 0.35f + 16 * 0.85f, th = 3.3f + 16 * 0.5f;
                Build.Mesh(Art.Sweep("bleachBack", path, outw, new[] { new Vector2(to, th), new Vector2(to, th + 2.2f) }), s, Vector3.zero, concrete, default, null, true);
                var cap = Append(st, new Vector2(to, th + 2.2f));
                Build.Mesh(Art.ProfileCap(path[0], outw[0], cap, false), s, Vector3.zero, concrete, default, null, true);
                Build.Mesh(Art.ProfileCap(path[path.Count - 1], outw[outw.Count - 1], cap, true), s, Vector3.zero, concrete, default, null, true);
                for (int r = 0; r < 16; r++)
                    Art.CrowdRow(cv, cn, cuv, ct, Art.Offset(path, outw, 0.35f + r * 0.85f + 0.42f, 3.3f + r * 0.5f), outw, 0.55f, 0.6f - r * 0.015f, seed++, 20);
            }
            var crowdM = Mat.Cutout(Art.CrowdAtlas, new Color(0.8f, 0.8f, 0.8f), 0.1f);
            crowdM.SetFloat("_Cutoff", 0.4f);
            crowdM.SetFloat("_AlphaToMask", 1f);
            Build.Mesh(Art.MakeMesh("bleacherCrowd", cv, cn, cuv, ct), s, Vector3.zero, crowdM, default, null, false);

            // batter's eye: a dark, matte wall straight behind the pitcher, so the ball stands out; trees on top
            {
                var path = new List<Vector3>(); var outw = new List<Vector3>();
                for (float b = 13f; b >= -13.01f; b -= 1f) { path.Add(Bearing(b) * FenceAt(b)); outw.Add(Bearing(b)); }
                var eye = Mat.Lit(new Color(0.025f, 0.06f, 0.04f), 0.04f, 0f, Surf.Cloth, 6f);
                Build.Mesh(Art.Sweep("battersEye", path, outw, new[] { new Vector2(1.2f, 0f), new Vector2(1.2f, 11f), new Vector2(3.5f, 11f) }), s, Vector3.zero, eye, default, null, true);
                var leaf = Mat.Lit(new Color(0.05f, 0.13f, 0.07f), 0.1f, 0f, Surf.Grass, 3f);
                var bark = Mat.Lit(new Color(0.2f, 0.14f, 0.1f), 0.2f, 0f, Surf.Bark);
                for (int k = 0; k < 13; k++)
                {
                    float b = -12f + k * 2f + (Tex.Hash(k, 1, 7) - 0.5f) * 1.2f;
                    var at = Bearing(b) * (FenceAt(b) + 3.6f + Tex.Hash(k, 2, 7) * 4f) + Vector3.up * 11f;
                    Tree(s, at, 5f + Tex.Hash(k, 3, 7) * 4f, leaf, bark);
                }
            }

            // the video board in right-centre, above the bleachers
            float vb = 27f;
            var vdir = Bearing(vb);
            var boardAt = Build.Empty("Scoreboard", s, vdir * (FenceAt(vb) + 19f) + Vector3.up * 20f);
            boardAt.rotation = Quaternion.LookRotation(vdir);
            a.anchors["board"] = boardAt;
            var frame = Mat.Lit(new Color(0.06f, 0.065f, 0.08f), 0.4f, 0.5f, Surf.Metal, 1f);
            void BoardPart(Vector3 local, Vector3 size, Material m, bool sh = true) =>
                Build.Prim(PrimitiveType.Cube, s, boardAt.TransformPoint(local), size, m, boardAt.eulerAngles, sh);
            BoardPart(new Vector3(0, 0.4f, 0.55f), new Vector3(27.6f, 12.4f, 0.9f), frame);
            BoardPart(new Vector3(0, 7.8f, 0.45f), new Vector3(20f, 2.2f, 0.7f), frame);
            BoardPart(new Vector3(-8f, -12.5f, 1f), new Vector3(1.2f, 14f, 1.2f), frame);
            BoardPart(new Vector3(8f, -12.5f, 1f), new Vector3(1.2f, 14f, 1.2f), frame);
            var header = Build.Text(s, "F I E L D H O U S E   P A R K", boardAt.TransformPoint(new Vector3(0, 7.8f, -0.4f)), 1.3f, Gold, TextAnchor.MiddleCenter, true);
            header.transform.rotation = boardAt.rotation;
            Art.Halo(s, boardAt.TransformPoint(new Vector3(0, 0.5f, -0.4f)), -vdir, 40f, new Color(0.15f, 0.2f, 0.35f));

            // light towers beyond the bleachers
            foreach (var tb in new[] { -34f, 34f, -58f, 58f })
            {
                var basePos = Bearing(tb) * (FenceAt(Mathf.Clamp(tb, -45f, 45f)) + 24f);
                LightTower(s, basePos, tb);
            }
        }

        static void Tree(Transform s, Vector3 at, float h, Material leaf, Material bark)
        {
            Build.Prim(PrimitiveType.Cylinder, s, at + Vector3.up * h * 0.15f, new Vector3(0.25f, h * 0.15f, 0.25f), bark, default, false);
            for (int k = 0; k < 3; k++)
            {
                float y = h * (0.2f + k * 0.24f), r = h * (0.32f - k * 0.08f);
                Build.Mesh(Meshes.Lathe(new[] { new Vector2(r, 0f), new Vector2(r * 0.55f, h * 0.22f), new Vector2(0.001f, h * 0.38f) }, 10), s, at + Vector3.up * y, leaf, new Vector3(0, k * 17, 0), null, false);
            }
        }

        static void LightTower(Transform s, Vector3 p, float bearing)
        {
            var steel = Mat.Lit(new Color(0.26f, 0.28f, 0.31f), 0.45f, 0.7f, Surf.Metal);
            const float H = 46f;
            Build.Mesh(Meshes.Lathe(new[] { new Vector2(0.9f, 0f), new Vector2(0.55f, H * 0.6f), new Vector2(0.4f, H) }, 12), s, p, steel, default, null, false);
            var headPos = p + Vector3.up * H;
            LightBank(s, headPos, new Vector3(0, 0, 30f), 12f, 7f, true);
        }

        /// <summary>
        /// A bank of stadium lamps facing a target: a dark frame, a grid of emissive lamp faces, a big glow, and
        /// (optionally) a faint beam of haze toward the field. No real light: the key light does the lighting.
        /// </summary>
        static void LightBank(Transform s, Vector3 at, Vector3 target, float w, float h, bool beam)
        {
            var steel = Mat.Lit(new Color(0.12f, 0.13f, 0.15f), 0.4f, 0.6f, Surf.Metal);
            var lamp = Mat.Glow(new Color(1f, 0.97f, 0.9f), 7f);
            var dir = (target - at).normalized;
            var head = Build.Empty("LightBank", s, at);
            head.rotation = Quaternion.LookRotation(dir);
            Build.Prim(PrimitiveType.Cube, head, new Vector3(0, 0, -0.25f), new Vector3(w, h, 0.4f), steel, default, false);
            int cols = Mathf.Max(2, Mathf.RoundToInt(w / 1.1f)), rows = Mathf.Max(1, Mathf.RoundToInt(h / 1.1f));
            for (int r = 0; r < rows; r++)
                for (int c = 0; c < cols; c++)
                {
                    var lp = new Vector3((c - (cols - 1) / 2f) * (w / cols), (r - (rows - 1) / 2f) * (h / rows), 0.0f);
                    Build.Prim(PrimitiveType.Quad, head, lp, Vector3.one * Mathf.Min(w / cols, h / rows) * 0.78f, lamp, new Vector3(0, 180, 0), false);
                }
            // the glare, facing home plate where the player is
            Art.Halo(s, at + dir * 0.6f, (Vector3.up * 1.5f - at).normalized, Mathf.Max(w, h) * 2.6f, new Color(0.9f, 0.85f, 0.75f));
            Art.Halo(s, at + dir * 0.7f, (Vector3.up * 1.5f - at).normalized, Mathf.Max(w, h) * 0.9f, new Color(1f, 1f, 0.95f));
            if (beam) Art.Cone(s, at + dir * 0.5f, dir, (target - at).magnitude * 1.05f, (target - at).magnitude * 0.42f, new Color(0.05f, 0.05f, 0.045f));
        }

        // ================================================================== at the plate

        static void Turtle(Transform s)
        {
            // a portable BP cage: open toward the pitcher, netted on the back and both sides
            var frame = Mat.Lit(new Color(0.08f, 0.22f, 0.14f), 0.45f, 0.5f, Surf.Metal);
            var net = Mat.AlphaBlend(new Color(0.1f, 0.1f, 0.1f, 0.9f), Tex.Netting);
            net.mainTextureScale = new Vector2(30, 12);
            float w = 3.6f, depth = 3.2f, h = 3f, zBack = -2.6f;
            var corners = new[] { new Vector3(-w / 2, 0, zBack), new Vector3(w / 2, 0, zBack), new Vector3(-w / 2, 0, zBack + depth), new Vector3(w / 2, 0, zBack + depth) };
            foreach (var c in corners)
            {
                Build.Prim(PrimitiveType.Cylinder, s, c + Vector3.up * h / 2, new Vector3(0.06f, h / 2, 0.06f), frame);
                Build.Mesh(Meshes.RoundedBox(new Vector3(0.5f, 0.1f, 0.5f), 0.03f), s, c + Vector3.up * 0.05f, frame, default, null, true);
            }
            Build.Prim(PrimitiveType.Cube, s, new Vector3(-w / 2, h, zBack + depth / 2), new Vector3(0.06f, 0.06f, depth), frame);
            Build.Prim(PrimitiveType.Cube, s, new Vector3(w / 2, h, zBack + depth / 2), new Vector3(0.06f, 0.06f, depth), frame);
            Build.Prim(PrimitiveType.Cube, s, new Vector3(0, h, zBack), new Vector3(w, 0.06f, 0.06f), frame);
            Build.Prim(PrimitiveType.Cube, s, new Vector3(0, h, zBack + depth), new Vector3(w, 0.06f, 0.06f), frame);
            Build.Prim(PrimitiveType.Quad, s, new Vector3(0, h / 2, zBack), new Vector3(w, h, 1), net, new Vector3(0, 180, 0), false);
            Build.Prim(PrimitiveType.Quad, s, new Vector3(-w / 2, h / 2, zBack + depth / 2), new Vector3(depth, h, 1), net, new Vector3(0, -90, 0), false);
            Build.Prim(PrimitiveType.Quad, s, new Vector3(w / 2, h / 2, zBack + depth / 2), new Vector3(depth, h, 1), net, new Vector3(0, 90, 0), false);
            Build.Prim(PrimitiveType.Quad, s, new Vector3(0, h, zBack + depth / 2), new Vector3(w, depth, 1), net, new Vector3(-90, 0, 0), false);
            // a bucket of balls by the cage
            var bucket = Mat.Lit(new Color(0.9f, 0.45f, 0.1f), 0.5f);
            Build.Mesh(Meshes.Lathe(new[] { new Vector2(0.001f, 0f), new Vector2(0.15f, 0f), new Vector2(0.17f, 0.4f) }, 18), s, new Vector3(2.4f, 0, -1.6f), bucket, default, null, true);
            Art.Blob(s, new Vector3(2.4f, 0, -1.6f), new Vector2(0.6f, 0.6f), 0.5f);
        }

        static Transform Machine(Transform s)
        {
            // an arm-style pitching machine on the mound, behind an L-screen: you can time its arm like a pitcher's
            var root = Build.Empty("Machine", s, new Vector3(0, 0.25f, MoundDist - 0.3f));
            var body = Mat.Lit(new Color(0.12f, 0.13f, 0.15f), 0.6f, 0.5f, Surf.Metal);
            var accent = Mat.Lit(new Color(0.12f, 0.28f, 0.7f), 0.7f, 0.3f, Surf.Lacquer);
            var chrome = Mat.Lit(new Color(0.75f, 0.76f, 0.78f), 0.85f, 1f);
            var dark = Mat.Lit(new Color(0.05f, 0.05f, 0.06f), 0.4f, 0.3f);
            // tripod base with wheels
            for (int k = 0; k < 3; k++)
            {
                float ang = k * 120f + 60f;
                Build.Mesh(Meshes.Limb(0.6f, 0.03f, 0.025f), root, new Vector3(0, 0.6f, 0), body, new Vector3(60, ang, 0), null, true);
                var foot = Quaternion.Euler(0, ang, 0) * new Vector3(0, 0, 0.3f);
                Build.Prim(PrimitiveType.Cylinder, root, foot + new Vector3(0, 0.06f, 0), new Vector3(0.12f, 0.02f, 0.12f), dark, new Vector3(0, ang, 90));
            }
            Build.Mesh(Meshes.RoundedBox(new Vector3(0.6f, 0.42f, 0.75f), 0.08f), root, new Vector3(0, 0.75f, 0), accent, default, null, true);
            Build.Mesh(Meshes.RoundedBox(new Vector3(0.62f, 0.08f, 0.77f), 0.03f), root, new Vector3(0, 0.98f, 0), body, default, null, true);
            Build.Prim(PrimitiveType.Cylinder, root, new Vector3(0, 1.1f, 0), new Vector3(0.12f, 0.12f, 0.12f), chrome);
            var hub = Build.Empty("ArmHub", root, new Vector3(0, 1.25f, 0));
            Build.Prim(PrimitiveType.Cylinder, hub, Vector3.zero, new Vector3(0.24f, 0.07f, 0.24f), dark, new Vector3(0, 0, 90));
            Build.Prim(PrimitiveType.Cylinder, hub, new Vector3(0.08f, 0, 0), new Vector3(0.12f, 0.02f, 0.12f), chrome, new Vector3(0, 0, 90));
            var arm = Build.Empty("Arm", hub, Vector3.zero);
            Build.Mesh(Meshes.Limb(0.65f, 0.045f, 0.032f), arm, Vector3.zero, chrome, new Vector3(-90, 0, 0), null, true);
            Build.Mesh(Meshes.Lathe(new[] { new Vector2(0.03f, 0f), new Vector2(0.065f, 0.05f), new Vector2(0.07f, 0.085f) }, 16), arm, new Vector3(0, 0.65f, 0), dark, new Vector3(90, 0, 0), null, false);
            var label = Build.Text(root, "FIELDHOUSE", new Vector3(0, 0.75f, -0.38f), 0.09f, Color.white, TextAnchor.MiddleCenter, true);
            label.transform.localRotation = Quaternion.identity;
            // ready light: amber while loading, green on the release
            var lamp = Build.Prim(PrimitiveType.Sphere, root, new Vector3(0.24f, 1.02f, -0.3f), Vector3.one * 0.1f, Mat.Glow(new Color(1f, 0.6f, 0.1f), 2f, false), default, false);
            lamp.name = "Lamp";
            Art.Blob(s, new Vector3(0, 0.26f, MoundDist - 0.3f), new Vector2(1.6f, 1.6f), 0.5f);

            // the L-screen: padded frame, netting, leaves the arm's release visible over the short side
            var net = Mat.AlphaBlend(new Color(0.08f, 0.08f, 0.08f, 0.9f), Tex.Netting);
            net.mainTextureScale = new Vector2(10, 10);
            var pad = Mat.Lit(Navy, 0.35f, 0f, Surf.Cloth, 2f);
            var sc = Build.Empty("Screen", s, new Vector3(0, 0.25f, MoundDist - 1.4f));
            Build.Prim(PrimitiveType.Quad, sc, new Vector3(-0.35f, 0.65f, 0), new Vector3(1.6f, 1.3f, 1), net, new Vector3(0, 180, 0), false);
            Build.Prim(PrimitiveType.Quad, sc, new Vector3(-0.75f, 1.75f, 0), new Vector3(0.8f, 0.9f, 1), net, new Vector3(0, 180, 0), false);
            foreach (var x in new[] { -1.15f, 0.45f })
                Build.Prim(PrimitiveType.Cylinder, sc, new Vector3(x, 0.65f, 0), new Vector3(0.06f, 0.65f, 0.06f), pad);
            Build.Prim(PrimitiveType.Cylinder, sc, new Vector3(-1.15f, 1.75f, 0), new Vector3(0.06f, 0.45f, 0.06f), pad);
            Build.Prim(PrimitiveType.Cylinder, sc, new Vector3(-0.35f, 1.3f, 0), new Vector3(0.06f, 0.8f, 0.06f), pad, new Vector3(0, 0, 90));
            Build.Prim(PrimitiveType.Cylinder, sc, new Vector3(-0.75f, 2.2f, 0), new Vector3(0.05f, 0.4f, 0.05f), pad, new Vector3(0, 0, 90));
            Build.Prim(PrimitiveType.Cylinder, sc, new Vector3(-0.35f, 0.02f, 0), new Vector3(0.06f, 0.8f, 0.06f), pad, new Vector3(0, 0, 90));
            return root;
        }
    }
}
