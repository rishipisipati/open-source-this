using System.Collections.Generic;
using UnityEngine;

namespace Fieldhouse
{
    // ==================================================================================================================
    // Simulated multiplayer.
    //
    // The session is shaped like a host-authoritative VR game: every client streams its head and hand poses (unreliable,
    // 20 Hz) and sends game actions (a swing, a shot) as reliable events; the host owns the ball physics, turn order
    // and score, and tells clients what happened. Here the other players are bots running in-process, but they are
    // wired up as real clients: they live behind a Link with latency, jitter and packet loss, they only know what
    // they've been sent, and the host only sees them through the messages that arrive. Swapping the Link for Netcode
    // for GameObjects or Photon Fusion transport leaves the game code as it is.
    // ==================================================================================================================

    /// <summary>One frame of a player's tracked pose: what a VR client sends 20 times a second.</summary>
    public struct PoseSnap
    {
        public float t;
        public Vector3 head, handL, handR;
        public Quaternion headRot, handLRot, handRRot;
        public bool holding;

        public static PoseSnap Lerp(PoseSnap a, PoseSnap b, float u) => new PoseSnap
        {
            t = Mathf.Lerp(a.t, b.t, u),
            head = Vector3.Lerp(a.head, b.head, u),
            handL = Vector3.Lerp(a.handL, b.handL, u),
            handR = Vector3.Lerp(a.handR, b.handR, u),
            headRot = Quaternion.Slerp(a.headRot, b.headRot, u),
            handLRot = Quaternion.Slerp(a.handLRot, b.handLRot, u),
            handRRot = Quaternion.Slerp(a.handRRot, b.handRRot, u),
            holding = u < 0.5f ? a.holding : b.holding,
        };
    }

    public abstract class Msg
    {
        public int from;
        public float sentAt;
        /// <summary>Rough wire size in bytes, for the bandwidth readout.</summary>
        public virtual int Bytes => 16;
    }
    public class PoseMsg : Msg { public PoseSnap s; public override int Bytes => 4 + 3 * 12 + 3 * 8 + 1; } // positions + smallest-three quats
    public class PingMsg : Msg { public float t; public bool pong; }
    /// <summary>Host to all: whose turn it is in the match, and what they're doing.</summary>
    public class TurnMsg : Msg { public int peer, seq; public bool match; }
    /// <summary>Host to all: a pitch, fully described (so every client simulates the same flight).</summary>
    public class PitchMsg : Msg { public int seq, batter; public Pitch pitch; public float releaseAt; public override int Bytes => 64; }
    /// <summary>Batter to host: when the swing started and where it was aimed. Or a take.</summary>
    public class SwingMsg : Msg { public int seq; public bool take; public float start, speed, attack; public Vector3 aim; public override int Bytes => 36; }
    /// <summary>Shooter to host: the ball's release state.</summary>
    public class ShotMsg : Msg { public int seq, spot; public BallState launch; public override int Bytes => 48; }
    /// <summary>Host to all: a result for the scoreboard.</summary>
    public class ResultMsg : Msg { public int peer, points; public string text; public bool good; }
    /// <summary>Host to all: the session moved to another room.</summary>
    public class VenueMsg : Msg { public int venue; }

    public enum NetCondition { Normal, Congested, Terrible }

    /// <summary>
    /// A one-way pipe with latency, jitter and loss. Unreliable messages that are lost are gone; reliable ones are
    /// resent after a timeout (which shows up as extra latency) and are delivered in order.
    /// </summary>
    public class Link
    {
        public float latency, jitter, loss; // seconds, seconds, 0..1
        public int sent, lost, resent, bytes;
        float lastReliable;
        readonly List<(float at, Msg m)> inflight = new List<(float, Msg)>();
        static readonly System.Random rng = new System.Random(7);

        static float Gauss()
        {
            double u1 = 1.0 - rng.NextDouble(), u2 = rng.NextDouble();
            return (float)(System.Math.Sqrt(-2.0 * System.Math.Log(u1)) * System.Math.Cos(2.0 * System.Math.PI * u2));
        }

        public void Send(Msg m, bool reliable, float now)
        {
            m.sentAt = now;
            sent++;
            bytes += m.Bytes + 28; // + UDP/IP headers
            float d = Mathf.Max(0.002f, latency + Gauss() * jitter);
            if (!reliable)
            {
                if (rng.NextDouble() < loss) { lost++; return; }
            }
            else
            {
                // a lost reliable packet is resent after a retransmit timeout
                while (rng.NextDouble() < loss) { d += 2f * latency + 0.03f; resent++; }
                d = Mathf.Max(d, lastReliable - now + 0.001f);
                lastReliable = now + d;
            }
            inflight.Add((now + d, m));
        }

        public void Pump(float now, System.Action<Msg> deliver)
        {
            inflight.Sort((a, b) => a.at.CompareTo(b.at));
            int n = 0;
            while (n < inflight.Count && inflight[n].at <= now) n++;
            if (n == 0) return;
            var due = inflight.GetRange(0, n);
            inflight.RemoveRange(0, n);
            foreach (var d in due) deliver(d.m);
        }

        public void Clear() => inflight.Clear();
    }

    /// <summary>A player in the session: you (the host) or a remote client.</summary>
    public class Peer
    {
        public int id;
        public string name;
        public Color color;
        public int number;
        public bool local;
        public float baseLatency, baseJitter, baseLoss;
        public Link up = new Link(), down = new Link(); // up: client -> host, down: host -> client
        public Bot bot;
        public Avatar avatar;
        // host-side view of this client
        public readonly List<PoseSnap> buffer = new List<PoseSnap>();
        public float rtt = 0.05f, rttJitter;
        public float lastPose;
        public PoseSnap shown;
        public bool hasPose;
        public float InterpDelay => Mathf.Clamp(rtt * 0.5f + rttJitter * 2f + 0.06f, 0.08f, 0.6f);
        public int score;
        public string stat = "";
    }

    /// <summary>The session: peers, links, pose streaming, interpolation and message routing.</summary>
    public class Session
    {
        public readonly List<Peer> peers = new List<Peer>();
        public Peer Local => peers[0];
        public NetCondition condition;
        public System.Action<Msg> OnHost;      // game code on the host
        public System.Action<Bot, Msg> OnClient; // game code on each remote client
        public Vector3 focus;                  // what spectators look at (the batter, the ball)
        float nextPing, bwWindow;
        int bwBytes;
        public float Kbps { get; private set; }
        Player player;

        public Session(Player p)
        {
            player = p;
            peers.Add(new Peer { id = 0, name = "You", color = new Color(0.15f, 0.35f, 0.85f), number = 7, local = true });
            Add("Maya", new Color(0.85f, 0.2f, 0.18f), 23, 0.018f, 0.004f, 0.005f, 0.82f);
            Add("Jalen", new Color(0.12f, 0.6f, 0.3f), 4, 0.072f, 0.018f, 0.02f, 0.6f);
            Add("Sofia", new Color(0.9f, 0.6f, 0.1f), 11, 0.041f, 0.009f, 0.01f, 0.72f);
            SetCondition(NetCondition.Normal);
        }

        void Add(string name, Color c, int number, float lat, float jit, float loss, float skill)
        {
            var p = new Peer { id = peers.Count, name = name, color = c, number = number, baseLatency = lat, baseJitter = jit, baseLoss = loss };
            p.bot = new Bot(this, p, skill);
            peers.Add(p);
        }

        public void SetCondition(NetCondition c)
        {
            condition = c;
            float lm = c == NetCondition.Normal ? 1f : c == NetCondition.Congested ? 2.5f : 5f;
            float extraLoss = c == NetCondition.Normal ? 0f : c == NetCondition.Congested ? 0.03f : 0.08f;
            foreach (var p in peers)
            {
                if (p.local) continue;
                foreach (var l in new[] { p.up, p.down })
                {
                    l.latency = p.baseLatency * lm;
                    l.jitter = p.baseJitter * lm;
                    l.loss = Mathf.Clamp01(p.baseLoss + extraLoss);
                }
            }
        }

        public void CycleCondition() => SetCondition((NetCondition)(((int)condition + 1) % 3));

        // ------------------------------------------------------------------ host -> clients

        public void Send(Peer to, Msg m, bool reliable = true)
        {
            m.from = 0;
            if (to.local) { OnHost?.Invoke(m); return; }
            to.down.Send(m, reliable, Time.time);
        }

        /// <summary>Messages are immutable once sent, so one instance can go to every client.</summary>
        public void Broadcast(Msg m, bool includeLocal = false)
        {
            foreach (var p in peers)
                if (!p.local) Send(p, m);
            if (includeLocal) OnHost?.Invoke(m);
        }

        /// <summary>Client side: a bot sends to the host.</summary>
        public void SendUp(Peer from, Msg m, bool reliable = true)
        {
            m.from = from.id;
            from.up.Send(m, reliable, Time.time);
        }

        // ------------------------------------------------------------------ tick

        public void Tick(float dt)
        {
            float now = Time.time;
            // the local player's pose goes out to everyone (we only count it: nobody renders it here)
            if (now - Local.lastPose >= 0.05f)
            {
                Local.lastPose = now;
                foreach (var p in peers) if (!p.local) p.down.Send(new PoseMsg(), false, now);
            }
            if (now >= nextPing)
            {
                nextPing = now + 1f;
                foreach (var p in peers) if (!p.local) p.down.Send(new PingMsg { t = now }, false, now);
            }

            foreach (var p in peers)
            {
                if (p.local) continue;
                p.bot.Tick(dt, now);
                var peer = p;
                p.down.Pump(now, m => peer.bot.Receive(m));
                p.up.Pump(now, m => HostReceive(peer, m));
                Interpolate(p, now);
            }

            bwWindow += dt;
            if (bwWindow >= 1f)
            {
                int total = 0;
                foreach (var p in peers) if (!p.local) total += p.up.bytes + p.down.bytes;
                Kbps = (total - bwBytes) * 8f / 1000f / bwWindow;
                bwBytes = total;
                bwWindow = 0f;
            }
        }

        void HostReceive(Peer p, Msg m)
        {
            switch (m)
            {
                case PoseMsg pm:
                    p.buffer.Add(pm.s);
                    if (p.buffer.Count > 40) p.buffer.RemoveAt(0);
                    p.buffer.Sort((a, b) => a.t.CompareTo(b.t));
                    break;
                case PingMsg ping when ping.pong:
                    float sample = Time.time - ping.t;
                    p.rttJitter = Mathf.Lerp(p.rttJitter, Mathf.Abs(sample - p.rtt), 0.2f);
                    p.rtt = Mathf.Lerp(p.rtt, sample, 0.25f);
                    break;
                default:
                    OnHost?.Invoke(m);
                    break;
            }
        }

        /// <summary>Snapshot interpolation: render each remote player a little in the past, between two received poses.</summary>
        void Interpolate(Peer p, float now)
        {
            if (p.buffer.Count == 0 || p.avatar == null) return;
            float rt = now - p.InterpDelay;
            int i = p.buffer.Count - 1;
            while (i > 0 && p.buffer[i - 1].t > rt) i--;
            PoseSnap s;
            if (rt <= p.buffer[0].t) s = p.buffer[0];
            else if (i == p.buffer.Count - 1 && rt >= p.buffer[i].t)
            {
                // nothing newer yet: hold the last pose (a short extrapolation would overshoot hands on a stall)
                s = p.buffer[i];
            }
            else
            {
                var a = p.buffer[i - 1 < 0 ? 0 : i - 1];
                var b = p.buffer[i];
                float u = b.t > a.t ? Mathf.Clamp01((rt - a.t) / (b.t - a.t)) : 1f;
                s = PoseSnap.Lerp(a, b, u);
            }
            // drop snapshots we'll never need again
            while (p.buffer.Count > 2 && p.buffer[1].t < rt - 0.5f) p.buffer.RemoveAt(0);
            p.shown = s;
            p.hasPose = true;
            var av = p.avatar;
            av.headPos = s.head; av.headRot = s.headRot;
            av.handLPos = s.handL; av.handLRot = s.handLRot;
            av.handRPos = s.handR; av.handRRot = s.handRRot;
        }

        // ------------------------------------------------------------------ avatars

        public void SpawnAvatars(Transform parent, Avatar.Kit kit, System.Func<int, (Vector3 pos, float yaw)> spot)
        {
            foreach (var p in peers)
            {
                if (p.local) continue;
                var skin = p.id == 1 ? new Color(0.55f, 0.38f, 0.28f) : p.id == 2 ? new Color(0.36f, 0.24f, 0.17f) : new Color(0.75f, 0.58f, 0.45f);
                p.avatar = Avatar.Create(parent, p.name, p.color, p.number, kit, skin);
                var (pos, yaw) = spot(p.id);
                p.avatar.Place(pos, yaw);
                p.buffer.Clear();
                p.bot.Teleport(pos, yaw);
            }
        }

        public string Status(Peer p)
        {
            if (p.local) return "host";
            return $"{Mathf.RoundToInt(p.rtt * 1000f)} ms";
        }

        public string[] PanelLines()
        {
            var lines = new List<string>
            {
                $"Network: {condition}   ({(condition == NetCondition.Normal ? "N to stress it" : "N to cycle")})",
                $"Traffic  {Kbps:0.0} kbit/s   poses 20 Hz, events reliable",
            };
            foreach (var p in peers)
            {
                if (p.local) { lines.Add($"{p.name,-6}  host (authoritative)"); continue; }
                float lossPct = p.up.sent > 0 ? 100f * p.up.lost / p.up.sent : 0f;
                lines.Add($"{p.name,-6}  ping {Mathf.RoundToInt(p.rtt * 1000),4} ms  jitter {Mathf.RoundToInt(p.rttJitter * 1000),3}  loss {lossPct:0.0}%  buffer {Mathf.RoundToInt(p.InterpDelay * 1000)} ms");
            }
            return lines.ToArray();
        }
    }

    /// <summary>
    /// A remote player, played by the computer. It runs on "its own client": it moves its puppet (head and hands),
    /// streams those poses to the host, and acts only on messages it has received. Skill sets how consistent it is.
    /// </summary>
    public class Bot
    {
        public readonly Session session;
        public readonly Peer peer;
        public readonly float skill;
        public readonly System.Random rng;

        // the puppet: what this client's headset and controllers would report
        public Vector3 feet, head, handL, handR;
        public Quaternion headRot = Quaternion.identity, handLRot = Quaternion.identity, handRRot = Quaternion.identity;
        public float yaw;
        public bool holding;
        public Vector3 goal;
        public float goalYaw;
        public bool walking;
        /// <summary>The current activity animates the hands. Null = idle (relaxed, watching the action).</summary>
        public System.Action<Bot, float> Animate;
        public object state; // the venue's per-bot client state
        float nextPose, clapUntil, phase;

        public Bot(Session s, Peer p, float skill)
        {
            session = s;
            peer = p;
            this.skill = skill;
            rng = new System.Random(100 + p.id * 17);
            phase = p.id * 1.7f;
        }

        public float Noise() // ~N(0,1)
        {
            double u1 = 1.0 - rng.NextDouble(), u2 = rng.NextDouble();
            return (float)(System.Math.Sqrt(-2.0 * System.Math.Log(u1)) * System.Math.Cos(2.0 * System.Math.PI * u2));
        }

        public void Teleport(Vector3 pos, float yawDeg)
        {
            feet = Geo.Flat(pos);
            goal = feet;
            yaw = goalYaw = yawDeg;
            walking = false;
            Animate = null;
            holding = false;
            state = null;
        }

        public void WalkTo(Vector3 pos, float yawDeg)
        {
            goal = Geo.Flat(pos);
            goalYaw = yawDeg;
            walking = true;
        }

        public bool Arrived => !walking;
        public void Clap() => clapUntil = Time.time + 1.3f;

        public void Receive(Msg m)
        {
            if (m is PingMsg ping && !ping.pong)
            {
                session.SendUp(peer, new PingMsg { t = ping.t, pong = true }, false);
                return;
            }
            if (m is ResultMsg r && r.good && r.peer != peer.id && rng.NextDouble() < 0.7) Clap();
            session.OnClient?.Invoke(this, m);
        }

        public void Tick(float dt, float now)
        {
            phase += dt;
            if (walking)
            {
                var d = goal - feet;
                float step = 1.5f * dt;
                if (d.magnitude <= step) { feet = goal; walking = false; }
                else
                {
                    feet += d.normalized * step;
                    yaw = Mathf.LerpAngle(yaw, Mathf.Atan2(d.x, d.z) * Mathf.Rad2Deg, 1f - Mathf.Exp(-dt * 8f));
                }
            }
            if (!walking) yaw = Mathf.LerpAngle(yaw, goalYaw, 1f - Mathf.Exp(-dt * 4f));

            var body = Quaternion.Euler(0, yaw, 0);
            float h = 1.62f + (peer.id % 2) * 0.08f;
            float bob = walking ? Mathf.Abs(Mathf.Sin(phase * 7f)) * 0.03f : Mathf.Sin(phase * 1.3f) * 0.006f;
            head = feet + Vector3.up * (h + bob) + body * new Vector3(Mathf.Sin(phase * 0.7f) * 0.015f, 0, 0);
            // look at the action, within what a neck can do
            var toFocus = session.focus - head;
            var look = toFocus.sqrMagnitude > 0.01f ? Quaternion.LookRotation(toFocus) : body;
            if (Quaternion.Angle(body, look) > 100f) look = Quaternion.RotateTowards(body, look, 100f);
            headRot = Quaternion.Slerp(headRot, look, 1f - Mathf.Exp(-dt * 5f));

            if (Animate != null) Animate(this, now);
            else if (now < clapUntil)
            {
                float c = Mathf.Abs(Mathf.Sin((clapUntil - now) * 14f)) * 0.09f;
                var mid = head + body * new Vector3(0, -0.45f, 0.32f);
                handL = mid + body * new Vector3(-0.015f - c, 0, 0);
                handR = mid + body * new Vector3(0.015f + c, 0, 0);
                handLRot = body * Quaternion.Euler(0, 90, 0);
                handRRot = body * Quaternion.Euler(0, -90, 0);
            }
            else
            {
                float swing = walking ? Mathf.Sin(phase * 7f) * 0.18f : 0f;
                handL = feet + body * new Vector3(-0.24f, 0.86f, 0.05f + swing);
                handR = feet + body * new Vector3(0.24f, 0.86f, 0.05f - swing);
                handLRot = handRRot = body * Quaternion.Euler(70, 0, 0);
            }

            if (now >= nextPose)
            {
                nextPose = now + 0.05f;
                session.SendUp(peer, new PoseMsg
                {
                    s = new PoseSnap { t = now, head = head, headRot = headRot, handL = handL, handLRot = handLRot, handR = handR, handRRot = handRRot, holding = holding },
                }, false);
            }
        }
    }
}
