using UnityEngine;

namespace Fieldhouse
{
    /// <summary>
    /// The lobby: the academy's training hall on a bright morning. Polished concrete with a maple stage, a warm
    /// slatted feature wall with the backlit logo, block side walls with padding and graphics, a glass front onto
    /// the practice fields, a trophy case, benches, and the two stations (batting, shooting) that you walk onto.
    /// </summary>
    public static partial class World
    {
        static void LobbyRoom(Transform s)
        {
            var concD = Art.Concrete(out var concN);
            var floor = Mat.Textured(concD, concN, new Color(0.58f, 0.58f, 0.58f), 0.3f, 0f, new Vector2(0.35f, 0.35f), 0.25f);
            var mapleD = Art.Maple(out var mapleN);
            var maple = Mat.Textured(mapleD, mapleN, new Color(1f, 0.96f, 0.9f), 0.8f, 0f, new Vector2(1f / 2.4f, 1f / 2.4f), 0.3f);
            var blockD = Art.Block(out var blockN);
            var block = Mat.Textured(blockD, blockN, new Color(0.9f, 0.9f, 0.89f), 0.18f, 0f, new Vector2(1f / 1.6f, 1f / 1.6f), 0.6f);
            var slat = Mat.Lit(new Color(0.55f, 0.36f, 0.22f), 0.45f, 0f, Surf.Wood, 1f);
            var darkGap = Mat.Lit(new Color(0.05f, 0.05f, 0.06f), 0.1f);
            var padD = Art.Padding(out var padN);
            var pad = Mat.Textured(padD, padN, Navy, 0.4f, 0f, new Vector2(1f / 2.4f, 1f / 1.2f), 0.7f);
            var steel = Mat.Lit(new Color(0.16f, 0.17f, 0.19f), 0.55f, 0.7f, Surf.Metal);
            var ceiling = Mat.Lit(new Color(0.86f, 0.86f, 0.85f), 0.1f, 0f, Surf.Paper, 6f);
            var strip = Mat.Glow(new Color(1f, 0.97f, 0.9f), 2.6f);
            var gold = Mat.Glow(Gold, 1.4f);

            // floor: concrete everywhere, a maple stage in the middle where the stations are
            Build.Prim(PrimitiveType.Cube, s, new Vector3(0, -0.05f, 2f), new Vector3(22, 0.1f, 18), floor);
            Build.Mesh(Flat(new[] { new Vector3(-9, 0, 2.5f), new Vector3(9, 0, 2.5f), new Vector3(9, 0, 10.6f), new Vector3(-9, 0, 10.6f) }, p => new Vector2(p.x, p.z)),
                s, new Vector3(0, 0.004f, 0), maple, default, null, false);
            Build.Prim(PrimitiveType.Cube, s, new Vector3(0, 0.006f, 2.5f), new Vector3(18f, 0.012f, 0.06f), Mat.Lit(Gold, 0.6f, 0.8f), default, false);

            // back wall: warm vertical slats over a dark backing, the backlit title band on top
            Build.Prim(PrimitiveType.Cube, s, new Vector3(0, 3.1f, 11.1f), new Vector3(22.4f, 6.3f, 0.2f), darkGap);
            for (float x = -10.85f; x <= 10.9f; x += 0.14f)
                Build.Prim(PrimitiveType.Cube, s, new Vector3(x, 3f, 10.97f), new Vector3(0.09f, 6f, 0.06f), slat, default, false);
            Build.Prim(PrimitiveType.Cube, s, new Vector3(0, 3.9f, 10.9f), new Vector3(10f, 1.7f, 0.08f), Mat.Glow(new Color(0.05f, 0.08f, 0.16f), 1f), default, false);
            Build.Prim(PrimitiveType.Cube, s, new Vector3(0, 3.06f, 10.86f), new Vector3(10f, 0.03f, 0.02f), gold, default, false);
            Build.Prim(PrimitiveType.Cube, s, new Vector3(0, 4.74f, 10.86f), new Vector3(10f, 0.03f, 0.02f), gold, default, false);
            var title = Build.Text(s, "F I E L D H O U S E", new Vector3(0, 4.15f, 10.84f), 0.7f, new Color(1f, 0.85f, 0.5f), TextAnchor.MiddleCenter, true);
            title.transform.localRotation = Quaternion.identity;
            var sub = Build.Text(s, "S P O R T S   A C A D E M Y   -   T R A I N I N G   F L O O R", new Vector3(0, 3.42f, 10.84f), 0.16f, new Color(0.85f, 0.88f, 0.95f), TextAnchor.MiddleCenter, true);
            sub.transform.localRotation = Quaternion.identity;
            Art.Halo(s, new Vector3(0, 3.9f, 10.7f), Vector3.back, 13f, new Color(0.12f, 0.1f, 0.08f));

            // side walls: padding to 1.2 m, block above, a navy band with gold pinstripe, a big station graphic
            for (int side = -1; side <= 1; side += 2)
            {
                float x = side * 11.1f;
                Build.Prim(PrimitiveType.Cube, s, new Vector3(x, 3.1f, 2f), new Vector3(0.2f, 6.3f, 18.6f), block);
                Build.Mesh(Meshes.RoundedBox(new Vector3(0.12f, 1.2f, 17.6f), 0.04f), s, new Vector3(side * 10.95f, 0.6f, 2f), pad, default, null, true);
                Build.Prim(PrimitiveType.Cube, s, new Vector3(side * 10.99f, 2.2f, 2f), new Vector3(0.02f, 0.5f, 18f), Mat.Lit(Navy, 0.3f), default, false);
                Build.Prim(PrimitiveType.Cube, s, new Vector3(side * 10.985f, 2.5f, 2f), new Vector3(0.02f, 0.05f, 18f), Mat.Lit(Gold, 0.4f, 0.2f), default, false);
                var c = side < 0 ? new Color(0.35f, 0.85f, 0.45f) : new Color(1f, 0.55f, 0.2f);
                var at = new Vector3(side * 10.98f, 4.1f, 5.5f);
                Build.Prim(PrimitiveType.Cube, s, at, new Vector3(0.04f, 2.2f, 7f), Mat.Glow(c * 0.22f, 1f), default, false);
                var big = Build.Text(s, side < 0 ? "SWING" : "SHOOT", at - new Vector3(side * 0.03f, -0.15f, 0), 1.0f, Color.white, TextAnchor.MiddleCenter, true);
                big.transform.localRotation = Quaternion.Euler(0, side * 90f, 0);
                var tag = Build.Text(s, side < 0 ? "EVERY REP MEASURED" : "ARC  -  DEPTH  -  LINE", at - new Vector3(side * 0.03f, 0.75f, 0), 0.22f, c, TextAnchor.MiddleCenter, true);
                tag.transform.localRotation = Quaternion.Euler(0, side * 90f, 0);
            }

            // front: a glass wall onto the practice fields; a low sill, mullions, a header
            Build.Prim(PrimitiveType.Cube, s, new Vector3(0, 0.3f, -7.1f), new Vector3(22, 0.6f, 0.3f), block);
            Build.Prim(PrimitiveType.Cube, s, new Vector3(0, 5.75f, -7.1f), new Vector3(22.4f, 1.1f, 0.3f), block);
            Build.Prim(PrimitiveType.Cube, s, new Vector3(0, 0.62f, -7.1f), new Vector3(22, 0.05f, 0.34f), steel, default, false);
            for (float x = -10.5f; x <= 10.6f; x += 2.1f)
                Build.Prim(PrimitiveType.Cube, s, new Vector3(x, 2.95f, -7.1f), new Vector3(0.1f, 4.6f, 0.16f), steel, default, true);
            Build.Prim(PrimitiveType.Cube, s, new Vector3(0, 2.6f, -7.1f), new Vector3(22, 0.08f, 0.14f), steel, default, true);
            var glass = Mat.AlphaBlend(new Color(0.75f, 0.85f, 0.95f, 0.12f));
            glass.mainTexture = Texture2D.whiteTexture;
            Build.Prim(PrimitiveType.Quad, s, new Vector3(0, 2.95f, -7.1f), new Vector3(22, 4.6f, 1), glass, new Vector3(0, 180, 0), false);
            // outside: lawn, a practice diamond's backstop, a tree line
            var grassD = Art.GrassDetail(out var grassDN);
            var lawn = Mat.Detailed(Color.white, Art.Mow, null, grassD, grassDN, Vector2.one, Vector2.one * 15f, 0.1f, 1f, 0.5f);
            Build.Mesh(Flat(new[] { new Vector3(-90, 0, -7.25f), new Vector3(90, 0, -7.25f), new Vector3(90, 0, -120), new Vector3(-90, 0, -120) }, p => new Vector2(p.x, p.z) / 18f),
                s, new Vector3(0, -0.02f, 0), lawn, default, null, false);
            Build.Mesh(Flat(new[] { new Vector3(-12, 0, -7.25f), new Vector3(12, 0, -7.25f), new Vector3(12, 0, -10), new Vector3(-12, 0, -10) }, p => new Vector2(p.x, p.z) * 0.4f),
                s, new Vector3(0, -0.01f, 0), floor, default, null, false);
            var leaf = Mat.Lit(new Color(0.12f, 0.24f, 0.1f), 0.1f, 0f, Surf.Grass, 3f);
            var bark = Mat.Lit(new Color(0.25f, 0.18f, 0.12f), 0.2f, 0f, Surf.Bark);
            for (int k = 0; k < 24; k++)
            {
                float x = -60f + k * 5.2f + (Tex.Hash(k, 1, 3) - 0.5f) * 3f;
                Tree(s, new Vector3(x, 0, -48f - Tex.Hash(k, 2, 3) * 14f), 8f + Tex.Hash(k, 3, 3) * 6f, leaf, bark);
            }
            var fence = Mat.AlphaBlend(new Color(0.15f, 0.15f, 0.16f, 0.8f), Tex.Netting);
            fence.mainTextureScale = new Vector2(20, 4);
            for (int k = -1; k <= 1; k++)
            {
                var q = Quaternion.Euler(0, 180 + k * 40, 0);
                var p = new Vector3(14f, 0, -30f) + q * new Vector3(0, 0, -6f);
                var panel = Build.Prim(PrimitiveType.Quad, s, p + Vector3.up * 3f, new Vector3(8f, 6f, 1f), fence, default, false);
                panel.transform.rotation = q;
                Build.Prim(PrimitiveType.Cylinder, s, p + q * new Vector3(4f, 3f, 0), new Vector3(0.12f, 3f, 0.12f), steel, default, false);
            }

            // ceiling: acoustic panels, linear LED strips, a few real lights (no shadows)
            Build.Prim(PrimitiveType.Cube, s, new Vector3(0, 6.15f, 2f), new Vector3(22, 0.1f, 18.4f), ceiling, default, true);
            for (int i = -2; i <= 2; i++)
            {
                Build.Prim(PrimitiveType.Cube, s, new Vector3(i * 4.2f, 6.08f, 2f), new Vector3(0.12f, 0.04f, 16f), strip, default, false);
                Build.Prim(PrimitiveType.Cube, s, new Vector3(i * 4.2f, 6.09f, 2f), new Vector3(0.22f, 0.03f, 16.1f), steel, default, false);
            }
            for (int i = -1; i <= 1; i += 2)
            {
                var l = new GameObject("Light").AddComponent<Light>();
                l.transform.SetParent(s, false);
                l.transform.localPosition = new Vector3(i * 5f, 5.4f, 4f);
                l.type = LightType.Point;
                l.range = 13f;
                l.intensity = 1.4f;
                l.color = new Color(1f, 0.95f, 0.88f);
                l.shadows = LightShadows.None;
            }

            // a trophy case against the left wall, and benches
            TrophyCase(s, new Vector3(-10.5f, 0, -3.2f));
            foreach (var bz in new[] { -1.5f, 1.5f })
            {
                var at = new Vector3(10.3f, 0, bz);
                Build.Mesh(Meshes.RoundedBox(new Vector3(0.45f, 0.08f, 2.2f), 0.03f), s, at + Vector3.up * 0.45f, slat, default, null, true);
                foreach (var dz in new[] { -0.9f, 0.9f })
                    Build.Prim(PrimitiveType.Cube, s, at + new Vector3(0, 0.21f, dz), new Vector3(0.35f, 0.42f, 0.05f), steel, default, true);
                Art.Blob(s, at, new Vector2(0.9f, 2.6f), 0.4f);
            }

            // the stations: a hitting net behind the batting pad, a wall hoop behind the shooting pad
            {
                var c = new Vector3(-5.5f, 0, 9.3f);
                var net = Mat.AlphaBlend(new Color(0.08f, 0.08f, 0.09f, 0.85f), Tex.Netting);
                net.mainTextureScale = new Vector2(12, 12);
                Build.Prim(PrimitiveType.Quad, s, c + Vector3.up * 1.4f, new Vector3(2.6f, 2.6f, 1), net, new Vector3(0, 0, 0), false);
                foreach (var dx in new[] { -1.3f, 1.3f })
                    Build.Prim(PrimitiveType.Cylinder, s, c + new Vector3(dx, 1.4f, 0), new Vector3(0.05f, 1.4f, 0.05f), steel, default, true);
                Build.Prim(PrimitiveType.Cylinder, s, c + new Vector3(0, 2.7f, 0), new Vector3(0.05f, 1.3f, 0.05f), steel, new Vector3(0, 0, 90), true);
                Build.Mesh(Meshes.Lathe(new[] { new Vector2(0.001f, 0f), new Vector2(0.025f, 0f), new Vector2(0.025f, 0.6f), new Vector2(0.04f, 0.62f), new Vector2(0.001f, 0.62f) }, 16), s, c + new Vector3(0, 0, -0.8f), Mat.Lit(new Color(0.08f, 0.08f, 0.09f), 0.4f), default, null, true);
                Art.Blob(s, c, new Vector2(3f, 1f), 0.35f);
            }
            {
                var c = new Vector3(5.5f, 0, 10.85f);
                Build.Prim(PrimitiveType.Cube, s, c + new Vector3(0, 3.25f, -0.15f), new Vector3(1.4f, 0.85f, 0.04f), Mat.Lit(new Color(0.96f, 0.96f, 0.96f), 0.7f), default, true);
                Frame(s, c + new Vector3(0, 3.1f, -0.18f), 0.5f, 0.38f, 0.04f, Mat.Lit(new Color(0.95f, 0.33f, 0.06f), 0.5f), Quaternion.identity);
                Build.Mesh(Meshes.Torus(0.2f, 0.01f, 32, 8), s, c + new Vector3(0, 2.9f, -0.42f), Mat.Lit(new Color(0.95f, 0.33f, 0.06f), 0.6f, 0.8f), default, null, true);
                var netM = Mat.AlphaBlend(new Color(1f, 1f, 1f, 0.95f), Tex.Netting);
                netM.mainTextureScale = new Vector2(8, 3);
                Build.Mesh(Meshes.Lathe(new[] { new Vector2(0.12f, -0.38f), new Vector2(0.16f, -0.2f), new Vector2(0.2f, 0f) }, 24), s, c + new Vector3(0, 2.9f, -0.42f), netM, default, null, false);
                Build.Prim(PrimitiveType.Cube, s, c + new Vector3(0, 2.9f, -0.28f), new Vector3(0.08f, 0.06f, 0.26f), steel, default, true);
            }
        }

        static void TrophyCase(Transform s, Vector3 at)
        {
            var wood = Mat.Lit(new Color(0.3f, 0.19f, 0.12f), 0.5f, 0f, Surf.Wood);
            var glass = Mat.AlphaBlend(new Color(0.8f, 0.9f, 1f, 0.1f));
            glass.mainTexture = Texture2D.whiteTexture;
            var goldM = Mat.Lit(new Color(1f, 0.78f, 0.35f), 0.85f, 1f);
            var silver = Mat.Lit(new Color(0.85f, 0.86f, 0.88f), 0.85f, 1f);
            Build.Mesh(Meshes.RoundedBox(new Vector3(0.6f, 0.9f, 3.2f), 0.03f), s, at + Vector3.up * 0.45f, wood, default, null, true);
            Build.Mesh(Meshes.RoundedBox(new Vector3(0.6f, 0.12f, 3.2f), 0.03f), s, at + Vector3.up * 2.56f, wood, default, null, true);
            Build.Prim(PrimitiveType.Cube, s, at + Vector3.up * 2.48f, new Vector3(0.5f, 0.02f, 3.1f), Mat.Glow(new Color(1f, 0.95f, 0.85f), 1.5f), default, false);
            Build.Prim(PrimitiveType.Cube, s, at + new Vector3(0, 1.7f, 0), new Vector3(0.5f, 0.02f, 3.1f), glass, default, false);
            Build.Prim(PrimitiveType.Quad, s, at + new Vector3(0.3f, 1.7f, 0), new Vector3(3.2f, 1.6f, 1), glass, new Vector3(0, -90, 0), false);
            for (int k = 0; k < 5; k++)
            {
                var p = at + new Vector3(0, 0.9f, -1.2f + k * 0.6f);
                float h = 0.35f + (k % 3) * 0.12f;
                var m = k % 2 == 0 ? goldM : silver;
                Build.Mesh(Meshes.Lathe(new[] { new Vector2(0.001f, 0f), new Vector2(0.09f, 0f), new Vector2(0.08f, 0.05f), new Vector2(0.025f, 0.08f), new Vector2(0.02f, h * 0.45f), new Vector2(0.09f, h * 0.6f), new Vector2(0.11f, h), new Vector2(0.001f, h * 0.9f) }, 20), s, p, m, default, null, false);
                var q = at + new Vector3(0, 1.72f, -1.2f + k * 0.6f);
                if (k % 2 == 1) Build.Prim(PrimitiveType.Sphere, s, q + Vector3.up * 0.12f, Vector3.one * 0.22f, Mat.Lit(new Color(0.95f, 0.45f, 0.12f), 0.4f), default, false);
                else Build.Mesh(Meshes.Lathe(new[] { new Vector2(0.001f, 0f), new Vector2(0.06f, 0f), new Vector2(0.05f, 0.3f), new Vector2(0.001f, 0.32f) }, 16), s, q, m, default, null, false);
            }
            Art.Blob(s, at, new Vector2(1f, 3.6f), 0.45f);
        }
    }
}
