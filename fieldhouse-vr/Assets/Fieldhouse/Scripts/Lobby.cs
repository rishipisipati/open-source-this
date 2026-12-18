using UnityEngine;

namespace Fieldhouse
{
    /// <summary>The lobby: the session roster, how-to boards, and two pads to the drills. The other players mill about.</summary>
    public class Lobby : Venue
    {
        Panel roster, howto;
        float nextWander;

        public override void Begin(Game g, Area a)
        {
            base.Begin(g, a);
            var at = a.anchors["roster"].position;
            hud.card?.Show(false);
            roster = new Panel(a.root, at + new Vector3(-2.7f, 0.75f, 0), Vector3.zero, 5.0f, 7, 0.24f, new Color(0.02f, 0.04f, 0.09f, 0.94f), new Color(0.5f, 0.85f, 1f));
            howto = new Panel(a.root, at + new Vector3(2.7f, 0.75f, 0), Vector3.zero, 5.0f, 7, 0.24f, new Color(0.02f, 0.04f, 0.09f, 0.94f), new Color(1f, 0.8f, 0.4f));
            howto.Set("HOW IT WORKS",
                player.Vr ? "Walk onto a pad, or pick a drill from the menu." : "WASD to walk, mouse to look. Walk onto a pad.",
                "Every rep is measured, and the coach tells you",
                "the one thing to fix next.",
                "Practice solo, or press " + (player.Vr ? "X" : "M") + " for a match",
                "against the other players in this session.",
                player.Vr ? "Menu button: your height, bat / shoot sides" : "Esc: menu (bat / shoot left or right)",
                player.Vr ? "B: network   Y: lobby   stick click: assist" : "Tab: network   N: stress it   Backspace: lobby");
            net.SpawnAvatars(a.dyn, Avatar.Kit.Coach, id => (Spot(id), 180f + id * 40f));
            Sfx.SetMusic(Sfx.Music.Calm);
            hud.Big("FIELDHOUSE", "Batting and shooting practice, together.", 3.5f, new Color(1f, 0.82f, 0.45f));
        }

        static Vector3 Spot(int id) => new Vector3(-2.5f + id * 1.6f, 0, 3.2f + (id % 2) * 0.8f);

        public override void Tick(float dt)
        {
            float now = Time.time;
            foreach (var p in area.pads)
            {
                p.ring.localScale = Vector3.one * (2.2f + Mathf.Sin(now * 2.4f + p.target) * 0.08f);
                p.mat.SetColor("_TintColor", p.color * (0.42f + Mathf.Sin(now * 2.3f + p.target) * 0.08f));
                if (Geo.Flat(player.HeadPos - p.pos).magnitude < 0.95f) { game.Go(p.target); return; }
            }
            var lines = new System.Collections.Generic.List<string> { "Room FH-4821   (host: you)", "" };
            foreach (var p in net.peers)
            {
                lines.Add($"{p.name,-7}  {(p.local ? "host" : net.Status(p)),-8}  {(p.local ? "" : SkillWord(p.bot.skill))}");
                if (p.avatar != null) p.avatar.SetTag(net.Status(p), new Color(0.75f, 0.85f, 1f));
            }
            roster.Set("SESSION", lines.ToArray());
            net.focus = player.HeadPos;

            // the others wander a little between the pads, like people waiting for a court
            if (now >= nextWander)
            {
                nextWander = now + 3f;
                foreach (var p in net.peers)
                {
                    if (p.local || p.bot.walking || p.bot.rng.NextDouble() > 0.35) continue;
                    var to = Spot(p.id) + new Vector3((float)p.bot.rng.NextDouble() * 3f - 1.5f, 0, (float)p.bot.rng.NextDouble() * 2f - 1f);
                    p.bot.WalkTo(to, 180f + (float)p.bot.rng.NextDouble() * 60f - 30f);
                }
            }
        }

        static string SkillWord(float s) => s > 0.78f ? "varsity" : s > 0.66f ? "JV" : "freshman";
    }
}
