using System.Collections.Generic;
using UnityEngine;

namespace Fieldhouse
{
    /// <summary>
    /// The gym: a college practice facility in the afternoon. A polished maple floor that reflects the room (one
    /// box-projected probe, rendered once), block walls with padding, steel trusses and high-bay lights, high
    /// windows that let real sun patches onto the floor (the sun is the one shadow-casting light; the roof and
    /// walls do the rest), dust in the beams, pulled-out bleachers, banners, a framed scoreboard and the sideline
    /// clutter of a real gym. Regulation court and hoop.
    /// </summary>
    public static partial class World
    {
        public static Area Gym()
        {
            var a = NewArea("Gym");
            a.room = Sfx.Room.Gym;
            a.mood = new Mood
            {
                skyTint = new Color(0.45f, 0.55f, 0.72f), ground = new Color(0.35f, 0.33f, 0.3f), atmosphere = 1.0f, skyExposure = 1.3f, sunSize = 0.03f,
                // low afternoon sun through the windows on the -x wall
                sun = new Color(1f, 0.9f, 0.76f), sunIntensity = 2.6f, sunEuler = new Vector3(34, 78, 0),
                ambientSky = new Color(0.6f, 0.62f, 0.66f), ambientEquator = new Color(0.52f, 0.47f, 0.42f), ambientGround = new Color(0.42f, 0.32f, 0.22f),
                fog = new Color(0.5f, 0.46f, 0.42f), fogStart = 60f, fogEnd = 220f,
                exposure = 0.05f, contrast = 14f, saturation = 6f, bloom = 0.7f, bloomThreshold = 1.0f, vignette = 0.22f,
                shadows = new Color(0.96f, 0.98f, 1.05f, 0f), highlights = new Color(1.05f, 1.0f, 0.94f, 0f),
            };
            var s = a.root;

            GymFloor(s);
            GymWalls(s);
            GymRoof(s);
            for (int side = -1; side <= 1; side += 2) Bleachers(s, side);
            GymProps(s);

            var live = Build.Empty("LiveHoop", s, Vector3.zero);
            Hoop(s, live, a, +1, true);
            Hoop(s, null, a, -1, false);
            a.anchors["board"] = Build.Empty("Scoreboard", s, new Vector3(0, 7.4f, 17.75f));
            Scoreboard(s);

            // collision: floor and walls (rim and board were added by Hoop)
            a.shapes.Add(new PlaneShape { point = Vector3.zero, normal = Vector3.up, surface = Surface.Floor, restitution = 0.8f, friction = 0.35f });
            a.shapes.Add(new PlaneShape { point = new Vector3(0, 0, 17.85f), normal = Vector3.back, surface = Surface.Wall, restitution = 0.5f });
            a.shapes.Add(new PlaneShape { point = new Vector3(0, 0, -17.85f), normal = Vector3.forward, surface = Surface.Wall, restitution = 0.5f });
            a.shapes.Add(new PlaneShape { point = new Vector3(11.85f, 0, 0), normal = Vector3.left, surface = Surface.Wall, restitution = 0.5f });
            a.shapes.Add(new PlaneShape { point = new Vector3(-11.85f, 0, 0), normal = Vector3.right, surface = Surface.Wall, restitution = 0.5f });

            a.spawn = new Vector3(0, 0, 8.2f);
            a.spawnYaw = 0f;
            a.clamp = p => new Vector3(Mathf.Clamp(p.x, -8.6f, 8.6f), p.y, Mathf.Clamp(p.z, -14f, 13.6f));

            Art.Batch(s, a.dyn, live);
            // the floor's reflections: the whole room, captured once
            var probe = Art.Probe(s, new Vector3(0, 6.1f, 0), new Vector3(24.2f, 12.4f, 36.2f), true, 1f, 256);
            probe.RenderProbe();
            return a;
        }

        // ================================================================== floor

        static void GymFloor(Transform s)
        {
            var mapleD = Art.Maple(out var mapleN);
            System.Func<Vector3, Vector2> uv = p => new Vector2(p.x, p.z) / 2.4f;
            var maple = Mat.Textured(mapleD, mapleN, new Color(1f, 0.97f, 0.92f), 0.78f, 0f, null, 0.35f);
            var paint = Mat.Textured(mapleD, mapleN, new Color(0.16f, 0.25f, 0.55f), 0.88f, 0f, null, 0.25f);
            var apron = Mat.Textured(mapleD, mapleN, new Color(0.13f, 0.2f, 0.45f), 0.88f, 0f, null, 0.25f);
            var line = Mat.Lit(new Color(0.97f, 0.97f, 0.96f), 0.88f);
            var gold = Mat.Lit(Gold, 0.85f, 0.2f);

            Build.Mesh(Flat(new[] { new Vector3(-12, 0, -18), new Vector3(12, 0, -18), new Vector3(12, 0, 18), new Vector3(-12, 0, 18) }, uv), s, Vector3.zero, maple, default, null, false);
            // painted out-of-bounds apron around the court, team colour
            void Strip(float x0, float x1, float z0, float z1) =>
                Build.Mesh(Flat(new[] { new Vector3(x0, 0, z0), new Vector3(x1, 0, z0), new Vector3(x1, 0, z1), new Vector3(x0, 0, z1) }, uv), s, new Vector3(0, 0.002f, 0), apron, default, null, false);
            Strip(-12f, 12f, 14f, 18f);
            Strip(-12f, 12f, -18f, -14f);
            Strip(-12f, -7.5f, -14f, 14f);
            Strip(7.5f, 12f, -14f, 14f);
            for (int end = -1; end <= 1; end += 2)
            {
                var t = Build.Text(s, "F I E L D H O U S E", new Vector3(0, 0.006f, end * 15.6f), 0.95f, new Color(1f, 1f, 1f, 0.92f), TextAnchor.MiddleCenter, true);
                t.transform.localRotation = Quaternion.Euler(90, end > 0 ? 0 : 180, 0);
            }
            var side1 = Build.Text(s, "SPORTS ACADEMY", new Vector3(9.4f, 0.006f, 0), 0.7f, Gold, TextAnchor.MiddleCenter, true);
            side1.transform.localRotation = Quaternion.Euler(90, 90, 0);

            // keys, lines, circles
            for (int end = -1; end <= 1; end += 2)
            {
                float bz = end * 14f;
                Build.Mesh(Flat(new[] { new Vector3(-2.45f, 0, bz), new Vector3(2.45f, 0, bz), new Vector3(2.45f, 0, bz - end * 5.8f), new Vector3(-2.45f, 0, bz - end * 5.8f) }, uv), s, new Vector3(0, 0.003f, 0), paint, default, null, false);
                Rect(s, new Vector3(0, 0, bz - end * 2.9f), 4.9f, 5.8f, 0.05f, line);
                Ring(s, new Vector3(0, 0.006f, bz - end * 5.8f), 1.8f, 0.05f, line);
                var hoop = new Vector3(0, 0, bz - end * 1.575f);
                float cornerX = 6.6f;
                float startAng = Mathf.Asin(cornerX / 6.75f) * Mathf.Rad2Deg;
                Arc(s, hoop + Vector3.up * 0.006f, 6.75f, end > 0 ? 180f - startAng : -startAng, end > 0 ? 180f + startAng : startAng, 0.05f, line);
                float cz = hoop.z - end * Mathf.Cos(startAng * Mathf.Deg2Rad) * 6.75f;
                Line(s, new Vector3(-cornerX, 0, bz), new Vector3(-cornerX, 0, cz), 0.05f, line);
                Line(s, new Vector3(cornerX, 0, bz), new Vector3(cornerX, 0, cz), 0.05f, line);
                // restricted-area arc and lane hash marks
                Arc(s, hoop + Vector3.up * 0.006f, 1.25f, end > 0 ? 90f : -90f, end > 0 ? 270f : 90f, 0.05f, line);
                for (int k = 0; k < 3; k++)
                    for (int sd = -1; sd <= 1; sd += 2)
                        Line(s, new Vector3(sd * 2.45f, 0, bz - end * (2.1f + k * 0.95f)), new Vector3(sd * 2.6f, 0, bz - end * (2.1f + k * 0.95f)), 0.05f, line);
            }
            Rect(s, Vector3.zero, 15f, 28f, 0.06f, line);
            Line(s, new Vector3(-7.5f, 0, 0), new Vector3(7.5f, 0, 0), 0.05f, line);
            // centre: a navy disc with a gold ring and the monogram
            Build.Mesh(Flat(Circle(Vector3.zero, 1.8f, 48), uv), s, new Vector3(0, 0.004f, 0), paint, default, null, false);
            Ring(s, new Vector3(0, 0.007f, 0), 1.8f, 0.06f, line);
            Ring(s, new Vector3(0, 0.007f, 0), 1.45f, 0.08f, gold);
            var logo = Build.Text(s, "FH", new Vector3(0, 0.009f, 0), 1.5f, Gold, TextAnchor.MiddleCenter, true);
            logo.transform.localRotation = Quaternion.Euler(90, 0, 0);
        }

        // ================================================================== walls

        static void GymWalls(Transform s)
        {
            var blockD = Art.Block(out var blockN);
            var block = Mat.Textured(blockD, blockN, new Color(0.86f, 0.86f, 0.85f), 0.18f, 0f, null, 0.7f);
            var padD = Art.Padding(out var padN);
            var pad = Mat.Textured(padD, padN, Navy, 0.4f, 0f, null, 0.8f);
            var stripe = Mat.Lit(Navy * 1.1f, 0.3f);
            var gold = Mat.Lit(Gold, 0.4f, 0.1f);
            var frame = Mat.Lit(new Color(0.18f, 0.19f, 0.21f), 0.5f, 0.6f, Surf.Metal);

            // a wall box with UVs in metres: built as a quad-faced mesh so the block courses line up everywhere
            void Wall(Vector3 c, Vector3 size, Material m, float uvScale)
            {
                var g = Build.Prim(PrimitiveType.Cube, s, c, size, m);
                var mesh = Object.Instantiate(g.GetComponent<MeshFilter>().sharedMesh);
                var vs = mesh.vertices; var ns = mesh.normals; var uvs = new Vector2[vs.Length];
                for (int i = 0; i < vs.Length; i++)
                {
                    var w = Vector3.Scale(vs[i], size) + c;
                    var nn = ns[i];
                    uvs[i] = Mathf.Abs(nn.x) > 0.5f ? new Vector2(w.z, w.y) / uvScale : Mathf.Abs(nn.z) > 0.5f ? new Vector2(w.x, w.y) / uvScale : new Vector2(w.x, w.z) / uvScale;
                }
                mesh.uv = uvs;
                mesh.RecalculateTangents();
                g.GetComponent<MeshFilter>().sharedMesh = mesh;
            }

            // end walls (z = +-18): padding below, block above, a navy and gold stripe
            for (int end = -1; end <= 1; end += 2)
            {
                float z = end * 18.15f;
                Wall(new Vector3(0, 6.2f, z), new Vector3(24.6f, 12.4f, 0.3f), block, 1.6f);
                Wall(new Vector3(0, 1.2f, end * 17.94f), new Vector3(23.9f, 2.4f, 0.12f), pad, 2.4f);
                Build.Prim(PrimitiveType.Cube, s, new Vector3(0, 3.5f, end * 17.99f), new Vector3(23.9f, 0.6f, 0.02f), stripe, default, false);
                Build.Prim(PrimitiveType.Cube, s, new Vector3(0, 3.88f, end * 17.99f), new Vector3(23.9f, 0.08f, 0.02f), gold, default, false);
                var t = Build.Text(s, end > 0 ? "F I E L D H O U S E" : "D E F E N D   T H E   H O U S E", new Vector3(0, 1.2f, end * 17.87f), 0.85f, Color.white, TextAnchor.MiddleCenter, true);
                t.transform.localRotation = Quaternion.Euler(0, end > 0 ? 0 : 180, 0);
            }

            // side walls (x = +-12): solid to 8.6 m, a band of high windows to 10.6 m, solid above
            const float wy0 = 8.6f, wy1 = 10.6f, ww = 3.0f, pitch = 4.5f;
            for (int side = -1; side <= 1; side += 2)
            {
                float x = side * 12.15f;
                Wall(new Vector3(x, wy0 / 2f, 0), new Vector3(0.3f, wy0, 36.6f), block, 1.6f);
                Wall(new Vector3(x, (wy1 + 12.4f) / 2f, 0), new Vector3(0.3f, 12.4f - wy1, 36.6f), block, 1.6f);
                for (int k = -4; k <= 4; k++)
                {
                    float zc = k * pitch + pitch / 2f; // mullions between the windows
                    if (Mathf.Abs(zc) > 18.3f) continue;
                    Wall(new Vector3(x, (wy0 + wy1) / 2f, zc), new Vector3(0.3f, wy1 - wy0, pitch - ww), block, 1.6f);
                }
                for (int k = -3; k <= 3; k++)
                {
                    float zc = k * pitch;
                    // window frame and a mullion bar
                    Build.Prim(PrimitiveType.Cube, s, new Vector3(x - side * 0.1f, wy0 + 0.04f, zc), new Vector3(0.18f, 0.08f, ww), frame, default, false);
                    Build.Prim(PrimitiveType.Cube, s, new Vector3(x - side * 0.1f, wy1 - 0.04f, zc), new Vector3(0.18f, 0.08f, ww), frame, default, false);
                    Build.Prim(PrimitiveType.Cube, s, new Vector3(x - side * 0.05f, (wy0 + wy1) / 2f, zc), new Vector3(0.06f, wy1 - wy0, 0.06f), frame, default, true);
                    // sun shafts through the windows on the sunny side, onto the court
                    if (side < 0)
                    {
                        var sunDir = Quaternion.Euler(34, 78, 0) * Vector3.forward;
                        var from = new Vector3(x + 0.2f, (wy0 + wy1) / 2f, zc);
                        float tHit = from.y / -sunDir.y;
                        Art.Beam(s, from, from + sunDir * tHit, Vector3.forward, ww * 0.95f, (wy1 - wy0) * 0.9f, new Color(0.09f, 0.075f, 0.055f));
                    }
                }
            }
            // a lit EXIT over each door at the -z end
            for (int sd = -1; sd <= 1; sd += 2)
            {
                var door = new Vector3(sd * 10.2f, 1.1f, -17.85f);
                Build.Prim(PrimitiveType.Cube, s, door, new Vector3(1.9f, 2.2f, 0.1f), Mat.Lit(new Color(0.3f, 0.32f, 0.35f), 0.5f, 0.6f, Surf.Metal), default, false);
                Build.Prim(PrimitiveType.Cube, s, door + new Vector3(0, 1.45f, 0.02f), new Vector3(0.7f, 0.28f, 0.1f), Mat.Glow(new Color(0.9f, 0.1f, 0.08f), 2.2f), default, false);
                var t = Build.Text(s, "EXIT", door + new Vector3(0, 1.45f, 0.09f), 0.16f, Color.white, TextAnchor.MiddleCenter, true);
                t.transform.localRotation = Quaternion.Euler(0, 180, 0);
            }
            // championship banners on the +z wall, either side of the scoreboard
            string[][] banners =
            {
                new[] { "STATE", "CHAMPIONS", "2019" }, new[] { "CONFERENCE", "CHAMPIONS", "2021" }, new[] { "FINAL FOUR", "", "2022" },
                new[] { "STATE", "CHAMPIONS", "2023" }, new[] { "CONFERENCE", "CHAMPIONS", "2024" }, new[] { "1,000", "WINS", "" },
            };
            float[] bx = { -10.6f, -8.6f, -6.6f, 6.6f, 8.6f, 10.6f };
            for (int i = 0; i < 6; i++)
            {
                var c = i % 2 == 0 ? Navy : new Color(0.62f, 0.1f, 0.1f);
                var at = new Vector3(bx[i], 7.9f, 17.95f);
                Build.Prim(PrimitiveType.Quad, s, at, new Vector3(1.6f, 3.0f, 1f), Mat.Cloth(c, Surf.Cloth, 2f), new Vector3(0, 0, 0), false);
                Build.Prim(PrimitiveType.Quad, s, at + new Vector3(0, -1.62f, 0), new Vector3(1.6f, 0.24f, 1f), Mat.Cloth(Gold, Surf.Cloth, 2f), default, false);
                Build.Prim(PrimitiveType.Cylinder, s, at + new Vector3(0, 1.55f, -0.03f), new Vector3(0.03f, 0.9f, 0.03f), frame, new Vector3(0, 0, 90), false);
                for (int l = 0; l < 3; l++)
                {
                    if (banners[i][l] == "") continue;
                    var t = Build.Text(s, banners[i][l], at + new Vector3(0, 0.9f - l * (l == 2 ? 0.75f : 0.5f), -0.01f), l == 2 ? 0.45f : 0.2f, l == 2 ? Gold : Color.white, TextAnchor.MiddleCenter, true);
                    t.transform.localRotation = Quaternion.identity;
                }
            }
        }

        // ================================================================== roof

        static void GymRoof(Transform s)
        {
            var deck = Mat.Lit(new Color(0.24f, 0.25f, 0.27f), 0.3f, 0.5f, Surf.Metal, 12f);
            var steel = Mat.Lit(new Color(0.3f, 0.31f, 0.34f), 0.45f, 0.6f, Surf.Metal);
            var housing = Mat.Lit(new Color(0.16f, 0.16f, 0.18f), 0.5f, 0.7f, Surf.Metal);
            var lamp = Mat.Glow(new Color(1f, 0.97f, 0.9f), 5f);
            Build.Prim(PrimitiveType.Cube, s, new Vector3(0, 12.5f, 0), new Vector3(24.6f, 0.2f, 36.6f), deck, default, true);
            // purlins along the length
            for (float x = -10.5f; x <= 10.6f; x += 3f)
                Build.Prim(PrimitiveType.Cube, s, new Vector3(x, 12.32f, 0), new Vector3(0.1f, 0.16f, 36f), steel, default, false);
            const float top = 12.15f, bot = 11.0f;
            for (float z = -15f; z <= 15.1f; z += 5f)
            {
                Build.Prim(PrimitiveType.Cube, s, new Vector3(0, top, z), new Vector3(24f, 0.14f, 0.14f), steel, default, true);
                Build.Prim(PrimitiveType.Cube, s, new Vector3(0, bot, z), new Vector3(24f, 0.12f, 0.12f), steel, default, true);
                const int panels = 16;
                for (int i = 0; i < panels; i++)
                {
                    float x0 = -12f + i * 1.5f, x1 = x0 + 1.5f;
                    Build.Prim(PrimitiveType.Cube, s, new Vector3(x0, (top + bot) / 2f, z), new Vector3(0.07f, top - bot, 0.07f), steel, default, false);
                    var a = new Vector3(i % 2 == 0 ? x0 : x1, bot, z);
                    var b = new Vector3(i % 2 == 0 ? x1 : x0, top, z);
                    var diag = Build.Prim(PrimitiveType.Cube, s, (a + b) / 2f, new Vector3(0.06f, 0.06f, (b - a).magnitude), steel, default, false);
                    diag.transform.rotation = Quaternion.LookRotation(b - a);
                }
                // high-bay lights hanging under each truss
                foreach (float x in new[] { -8.5f, -3f, 3f, 8.5f })
                {
                    var at = new Vector3(x, 10.35f, z + 2.5f);
                    if (Mathf.Abs(at.z) > 17f) continue;
                    Build.Prim(PrimitiveType.Cylinder, s, at + Vector3.up * 0.38f, new Vector3(0.02f, 0.3f, 0.02f), steel, default, false);
                    Build.Mesh(Meshes.Lathe(new[] { new Vector2(0.001f, 0.12f), new Vector2(0.18f, 0.1f), new Vector2(0.32f, -0.02f) }, 20), s, at, housing, default, null, false);
                    Build.Mesh(World.Disc(0.3f, 20), s, at + Vector3.down * 0.01f, lamp, new Vector3(180, 0, 0), null, false);
                }
            }
            // a little real light from above for the walls and bleachers (no shadows; the sun has the shadows)
            foreach (var p in new[] { new Vector3(-5, 9.5f, 9), new Vector3(5, 9.5f, 9), new Vector3(-5, 9.5f, -6), new Vector3(5, 9.5f, -6) })
            {
                var l = new GameObject("Fill").AddComponent<Light>();
                l.transform.SetParent(s, false);
                l.transform.localPosition = p;
                l.type = LightType.Point;
                l.range = 17f;
                l.intensity = 1.1f;
                l.color = new Color(1f, 0.96f, 0.9f);
                l.shadows = LightShadows.None;
            }
        }

        // ================================================================== bleachers and props

        static void Bleachers(Transform s, int side)
        {
            var wood = Mat.Lit(new Color(0.78f, 0.6f, 0.4f), 0.55f, 0f, Surf.Planks, 1.5f, 0.5f);
            var riser = Mat.Lit(new Color(0.12f, 0.13f, 0.15f), 0.3f, 0.3f, Surf.Metal);
            var rail = Mat.Lit(new Color(0.6f, 0.62f, 0.65f), 0.6f, 0.9f);
            // walk so the treads face up: +z on the +x side, -z on the -x side
            var path = new List<Vector3>(); var outw = new List<Vector3>();
            for (int i = 0; i <= 24; i++)
            {
                float z = side > 0 ? -12f + i : 12f - i;
                path.Add(new Vector3(side * 8.8f, 0, z)); outw.Add(new Vector3(side, 0, 0));
            }
            const int rows = 8; const float tread = 0.42f, rise = 0.36f;
            Build.Mesh(Art.Sweep("bleachFront", path, outw, new[] { new Vector2(0f, 0f), new Vector2(0f, 0.42f) }), s, Vector3.zero, riser, default, null, true);
            for (int r = 0; r < rows; r++)
            {
                float o = r * tread, h = 0.42f + r * rise;
                Build.Mesh(Art.Sweep("tread", path, outw, new[] { new Vector2(o, h), new Vector2(o + tread, h) }), s, Vector3.zero, wood, default, null, true);
                Build.Mesh(Art.Sweep("riser", path, outw, new[] { new Vector2(o + tread, h), new Vector2(o + tread, h + rise) }), s, Vector3.zero, riser, default, null, true);
            }
            float topO = rows * tread, topH = 0.42f + rows * rise;
            // back rail and end rails
            Build.Prim(PrimitiveType.Cube, s, new Vector3(side * (8.8f + topO - 0.05f), topH + 0.5f, 0), new Vector3(0.05f, 0.05f, 24f), rail, default, false);
            for (int e = -1; e <= 1; e += 2)
            {
                Build.Mesh(Art.ProfileCap(new Vector3(side * 8.8f, 0, e * 12f), outw[0], Art.Stairs(0f, 0.42f, rows, tread, rise, out _), (e > 0) == (side > 0)), s, Vector3.zero, riser, default, null, true);
                var mid = new Vector3(side * (8.8f + topO / 2f), (0.42f + topH) / 2f + 0.55f, e * 12.05f);
                var g = Build.Prim(PrimitiveType.Cube, s, mid, new Vector3(0.05f, 0.05f, 0.05f), rail, default, false);
                var from = new Vector3(side * 8.85f, 1.0f, e * 12.05f); var to = new Vector3(side * (8.8f + topO), topH + 0.6f, e * 12.05f);
                g.transform.position = (from + to) / 2f;
                g.transform.rotation = Quaternion.LookRotation(to - from);
                g.transform.localScale = new Vector3(0.05f, 0.05f, (to - from).magnitude);
            }
            // a handful of people watching practice
            var cv = new List<Vector3>(); var cn = new List<Vector3>(); var cuv = new List<Vector2>(); var ct = new List<int>();
            for (int r = 1; r < rows; r += 2)
                Art.CrowdRow(cv, cn, cuv, ct, Art.Offset(path, outw, r * tread + 0.2f, 0.42f + r * rise), outw, 0.55f, 0.09f, 300 + r + side * 10, 0);
            // only the taken seats here: drop the empty-seat cards (cells 14 and 15)
            FilterEmptySeats(cv, cn, cuv, ct);
            var crowdM = Mat.Cutout(Art.CrowdAtlas, new Color(0.95f, 0.95f, 0.95f), 0.1f);
            crowdM.SetFloat("_Cutoff", 0.4f);
            crowdM.SetFloat("_AlphaToMask", 1f);
            if (ct.Count > 0) Build.Mesh(Art.MakeMesh("fans", cv, cn, cuv, ct), s, Vector3.zero, crowdM, default, null, false);
        }

        static void FilterEmptySeats(List<Vector3> v, List<Vector3> n, List<Vector2> uv, List<int> t)
        {
            var keep = new List<int>();
            for (int q = 0; q < t.Count; q += 6)
            {
                var u0 = uv[t[q]];
                int cell = Mathf.FloorToInt(u0.x * 4f) + Mathf.FloorToInt(u0.y * 4f) * 4;
                if (cell >= 14) continue;
                for (int k = 0; k < 6; k++) keep.Add(t[q + k]);
            }
            t.Clear();
            t.AddRange(keep);
        }

        static void GymProps(Transform s)
        {
            var navyPad = Mat.Lit(Navy, 0.4f, 0f, Surf.Cloth, 2f);
            var chairM = Mat.Lit(new Color(0.08f, 0.09f, 0.11f), 0.5f, 0.3f);
            var legM = Mat.Lit(new Color(0.6f, 0.62f, 0.65f), 0.6f, 0.9f);
            // scorer's table at half court, padded front
            var table = new Vector3(-8.15f, 0, 0);
            Build.Mesh(Meshes.RoundedBox(new Vector3(0.7f, 0.8f, 4.2f), 0.04f), s, table + Vector3.up * 0.4f, navyPad, default, null, true);
            Build.Prim(PrimitiveType.Cube, s, table + Vector3.up * 0.82f, new Vector3(0.8f, 0.04f, 4.3f), Mat.Lit(new Color(0.85f, 0.85f, 0.83f), 0.5f), default, true);
            var tt = Build.Text(s, "F I E L D H O U S E", table + new Vector3(0.36f, 0.42f, 0), 0.22f, Color.white, TextAnchor.MiddleCenter, true);
            tt.transform.localRotation = Quaternion.Euler(0, -90, 0);
            Art.Blob(s, table, new Vector2(1.6f, 5f), 0.45f);
            // team chairs along the +x sideline, a cooler and a ball rack
            for (int k = 0; k < 8; k++)
            {
                var at = new Vector3(8.25f, 0, -9f + k * 0.75f);
                Build.Mesh(Meshes.RoundedBox(new Vector3(0.45f, 0.05f, 0.45f), 0.02f), s, at + Vector3.up * 0.46f, chairM, default, null, true);
                Build.Mesh(Meshes.RoundedBox(new Vector3(0.05f, 0.4f, 0.45f), 0.02f), s, at + new Vector3(0.22f, 0.7f, 0), chairM, new Vector3(0, 0, -8), null, true);
                foreach (var lx in new[] { -0.18f, 0.18f })
                    foreach (var lz in new[] { -0.18f, 0.18f })
                        Build.Prim(PrimitiveType.Cylinder, s, at + new Vector3(lx, 0.23f, lz), new Vector3(0.025f, 0.23f, 0.025f), legM, default, false);
                Art.Blob(s, at, new Vector2(0.7f, 0.7f), 0.4f);
            }
            var cooler = new Vector3(8.3f, 0, -10.3f);
            Build.Mesh(Meshes.Lathe(new[] { new Vector2(0.001f, 0f), new Vector2(0.22f, 0f), new Vector2(0.23f, 0.5f), new Vector2(0.2f, 0.56f), new Vector2(0.001f, 0.58f) }, 24), s, cooler + Vector3.up * 0.4f, Mat.Lit(new Color(0.95f, 0.45f, 0.08f), 0.55f), default, null, true);
            Build.Mesh(Meshes.RoundedBox(new Vector3(0.5f, 0.4f, 0.5f), 0.03f), s, cooler + Vector3.up * 0.2f, chairM, default, null, true);
            Art.Blob(s, cooler, new Vector2(0.9f, 0.9f), 0.45f);
            var rack = new Vector3(6.9f, 0, 15.4f);
            Build.Mesh(Meshes.RoundedBox(new Vector3(1.4f, 0.05f, 0.45f), 0.02f), s, rack + Vector3.up * 0.55f, legM, default, null, true);
            Build.Mesh(Meshes.RoundedBox(new Vector3(1.4f, 0.05f, 0.45f), 0.02f), s, rack + Vector3.up * 0.15f, legM, default, null, true);
            foreach (var lx in new[] { -0.68f, 0.68f })
                Build.Prim(PrimitiveType.Cube, s, rack + new Vector3(lx, 0.45f, 0), new Vector3(0.04f, 0.9f, 0.45f), legM, default, false);
            for (int k = 0; k < 6; k++)
            {
                var ball = BallView.Basketball(s);
                ball.transform.localPosition = rack + new Vector3(-0.5f + (k % 3) * 0.5f, k < 3 ? 0.3f : 0.7f, 0);
                ball.transform.localRotation = Quaternion.Euler(k * 50, k * 80, 0);
                Object.Destroy(ball);
            }
            Art.Blob(s, rack, new Vector2(2f, 1f), 0.45f);
        }

        // ================================================================== scoreboard

        static void Scoreboard(Transform s)
        {
            // a framed LED board on the end wall; the drill writes its lines onto the panel in front
            var frame = Mat.Lit(new Color(0.07f, 0.075f, 0.09f), 0.5f, 0.5f, Surf.Metal);
            Build.Mesh(Meshes.RoundedBox(new Vector3(10.2f, 4.95f, 0.35f), 0.08f), s, new Vector3(0, 7.82f, 17.83f), frame, default, null, true);
            Build.Mesh(Meshes.RoundedBox(new Vector3(6.4f, 0.75f, 0.3f), 0.06f), s, new Vector3(0, 10.75f, 17.83f), Mat.Lit(Navy, 0.5f, 0.2f), default, null, true);
            var t = Build.Text(s, "F I E L D H O U S E", new Vector3(0, 10.75f, 17.66f), 0.42f, Gold, TextAnchor.MiddleCenter, true);
            t.transform.localRotation = Quaternion.identity;
        }

        // ================================================================== hoops

        static void Hoop(Transform s, Transform liveParent, Area a, int end, bool live)
        {
            var steel = Mat.Lit(new Color(0.15f, 0.16f, 0.18f), 0.5f, 0.6f, Surf.Metal);
            var orange = Mat.Lit(new Color(0.95f, 0.33f, 0.06f), 0.6f, 0.8f, Surf.Metal);
            var padD = Art.Padding(out var padN);
            var padM = Mat.Textured(padD, padN, Navy, 0.4f, 0f, Vector2.one, 0.6f);
            var glass = Mat.AlphaBlend(new Color(0.85f, 0.92f, 1f, 0.22f));
            glass.mainTexture = Texture2D.whiteTexture;
            var white = Mat.Lit(new Color(0.97f, 0.97f, 0.97f), 0.7f);
            var rim = new Vector3(0, RimHeight, end * 12.425f);
            float boardZ = end * BoardFront;
            var q = Quaternion.Euler(0, end > 0 ? 0 : 180, 0);

            // stanchion: padded base behind the baseline, padded post, a truss arm out to the board
            Build.Mesh(Meshes.RoundedBox(new Vector3(1.5f, 1.05f, 2.0f), 0.18f), s, new Vector3(0, 0.525f, end * 16.4f), padM, default, null, true);
            Build.Mesh(Meshes.RoundedBox(new Vector3(0.5f, 2.6f, 0.5f), 0.12f), s, new Vector3(0, 2.3f, end * 16.6f), padM, default, null, true);
            Build.Prim(PrimitiveType.Cube, s, new Vector3(0, 3.95f, end * 15.0f), new Vector3(0.16f, 0.16f, 3.3f), steel, default, true);
            Build.Prim(PrimitiveType.Cube, s, new Vector3(0, 3.35f, end * 15.25f), new Vector3(0.1f, 0.1f, 2.9f), steel, new Vector3(end * -12f, 0, 0), true);
            Build.Mesh(Meshes.RoundedBox(new Vector3(1.2f, 0.25f, 0.1f), 0.04f), s, new Vector3(0, 0.6f, end * (16.4f - 1.02f)), Mat.Lit(Gold, 0.4f), default, null, false);
            Art.Blob(s, new Vector3(0, 0, end * 16.4f), new Vector2(2.4f, 3f), 0.55f);

            // backboard: 1.83 x 1.07 glass, bottom 0.15 below the rim; border, shooter's square, edge padding
            var boardC = new Vector3(0, RimHeight - 0.15f + 0.535f, boardZ + end * 0.025f);
            Build.Prim(PrimitiveType.Cube, s, boardC, new Vector3(1.83f, 1.07f, 0.04f), glass, default, false);
            Frame(s, boardC - Vector3.forward * end * 0.025f, 1.79f, 1.03f, 0.05f, white, q);
            Frame(s, new Vector3(0, RimHeight + 0.225f, boardZ - end * 0.004f), 0.59f, 0.45f, 0.05f, white, q);
            Build.Mesh(Meshes.RoundedBox(new Vector3(1.9f, 0.08f, 0.1f), 0.035f), s, boardC + new Vector3(0, -0.56f, 0), padM, default, null, true);
            foreach (var sx in new[] { -0.93f, 0.93f })
                Build.Mesh(Meshes.RoundedBox(new Vector3(0.07f, 0.35f, 0.1f), 0.03f), s, boardC + new Vector3(sx, -0.38f, 0), padM, default, null, true);
            Build.Prim(PrimitiveType.Cube, s, boardC + new Vector3(0, 0, end * 0.12f), new Vector3(1.0f, 0.6f, 0.12f), steel, default, true); // mounting frame
            // shot clock on top
            Build.Mesh(Meshes.RoundedBox(new Vector3(0.6f, 0.32f, 0.18f), 0.03f), s, boardC + new Vector3(0, 0.72f, 0), Mat.Lit(new Color(0.05f, 0.05f, 0.06f), 0.5f), default, null, true);
            var clock = Build.Text(s, "24", boardC + new Vector3(0, 0.72f, -end * 0.1f), 0.22f, new Color(1f, 0.15f, 0.08f), TextAnchor.MiddleCenter, true);
            clock.transform.localRotation = q;

            // rim with its flange and spring housing, and a nylon net
            var parent = live && liveParent != null ? liveParent : s;
            Build.Mesh(Meshes.Torus(RimRadius + 0.01f, 0.01f, 48, 10), s, rim, orange, default, null, true);
            Build.Mesh(Meshes.RoundedBox(new Vector3(0.14f, 0.04f, 0.22f), 0.01f), s, new Vector3(0, RimHeight - 0.03f, end * (12.425f + 0.29f)), orange, default, null, true);
            Build.Mesh(Meshes.RoundedBox(new Vector3(0.2f, 0.16f, 0.04f), 0.015f), s, new Vector3(0, RimHeight - 0.05f, end * (BoardFront - 0.02f)), orange, default, null, true);
            var netM = Mat.AlphaBlend(new Color(1f, 1f, 1f, 0.95f), Tex.Netting);
            netM.mainTextureScale = new Vector2(8, 3);
            var netT = Build.Mesh(Meshes.Lathe(new[] { new Vector2(0.14f, -0.44f), new Vector2(0.155f, -0.34f), new Vector2(0.185f, -0.2f), new Vector2(0.215f, -0.06f), new Vector2(RimRadius + 0.005f, 0f) }, 28), parent, rim, netM, default, null, false);
            if (!live) return;
            a.anchors["net"] = netT.transform;

            a.shapes.Add(new RingShape { center = rim, ringRadius = RimRadius + 0.01f, tube = 0.01f, surface = Surface.Rim, restitution = 0.55f, friction = 0.2f });
            a.shapes.Add(new BoxShape { center = boardC, half = new Vector3(0.915f, 0.535f, 0.025f), surface = Surface.Board, restitution = 0.62f, friction = 0.25f });
            a.shapes.Add(new CapsuleShape { a = new Vector3(0, RimHeight - 0.02f, end * (12.425f + RimRadius + 0.02f)), b = new Vector3(0, RimHeight - 0.02f, end * (BoardFront - 0.01f)), radius = 0.02f, surface = Surface.Rim, restitution = 0.4f });

            // the rebounder: a net funnel under the hoop that catches every shot and passes it back (like a shooting machine)
            var funnel = Mat.AlphaBlend(new Color(0.06f, 0.06f, 0.08f, 0.8f), Tex.Netting);
            funnel.mainTextureScale = new Vector2(16, 6);
            var fc = new Vector3(0, 0, end * 12.6f);
            Build.Mesh(Meshes.Lathe(new[] { new Vector2(0.35f, 0.9f), new Vector2(1.0f, 1.6f), new Vector2(1.65f, 2.35f) }, 28), s, fc, funnel, default, null, false);
            var baseM = Mat.Lit(new Color(0.1f, 0.18f, 0.42f), 0.6f, 0.4f, Surf.Lacquer);
            Build.Mesh(Meshes.RoundedBox(new Vector3(0.7f, 0.9f, 0.7f), 0.1f), s, fc + Vector3.up * 0.45f, baseM, default, null, true);
            var brand = Build.Text(s, "FIELDHOUSE", fc + new Vector3(0, 0.55f, -end * 0.36f), 0.07f, Color.white, TextAnchor.MiddleCenter, true);
            brand.transform.localRotation = q;
            Build.Prim(PrimitiveType.Cylinder, s, fc + new Vector3(0, 0.95f, -end * 0.35f), new Vector3(0.28f, 0.12f, 0.28f), steel, new Vector3(end * 70f, 0, 0));
            a.anchors["rebounder"] = Build.Empty("Rebounder", s, fc + new Vector3(0, 1.0f, -end * 0.45f));
            for (int i = 0; i < 4; i++)
            {
                float ang = i * 90f + 45f;
                var dir = Quaternion.Euler(0, ang, 0) * Vector3.forward;
                Build.Prim(PrimitiveType.Cylinder, s, fc + dir * 1.0f + Vector3.up * 1.62f, new Vector3(0.03f, 0.98f, 0.03f), steel, Quaternion.LookRotation(dir).eulerAngles + new Vector3(45, 0, 0));
            }
            Art.Blob(s, fc, new Vector2(1.6f, 1.6f), 0.5f);
        }
    }
}
