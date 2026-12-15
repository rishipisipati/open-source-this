using System.Collections.Generic;
using UnityEngine;

namespace Fieldhouse
{
    /// <summary>
    /// Every sound is synthesized at startup (the same approach as Breakpoint VR): wood cracks, leather pops, rim clanks,
    /// net swishes, crowd beds. Ball sounds play in 3D so a VR player hears where the ball is.
    /// </summary>
    public static class Sfx
    {
        const int SR = 44100;
        static bool ready;
        static AudioSource[] pool3d, pool2d;
        static int next3d, next2d;
        static AudioSource music, musicB, ambience;
        static GameObject host;

        static AudioClip[] crack, thud, bounce, dribble, rim, step, swing;
        static AudioClip jam, foul, mitt, machine, swish, board, whistle, buzzer, ding, cheer, groan, chime, horn, clap;
        static AudioClip ambLobby, ambStadium, ambGym, musicCalm, musicMatch;

        static System.Random rng = new System.Random(1234);
        static float N() => (float)(rng.NextDouble() * 2 - 1);

        // ------------------------------------------------------------------ setup

        public static void Init()
        {
            if (ready) return;
            ready = true;
            host = new GameObject("Audio");
            Object.DontDestroyOnLoad(host);
            pool3d = new AudioSource[24];
            for (int i = 0; i < pool3d.Length; i++)
            {
                var go = new GameObject("src3d");
                go.transform.SetParent(host.transform);
                var s = go.AddComponent<AudioSource>();
                s.playOnAwake = false;
                s.spatialBlend = 1f;
                s.rolloffMode = AudioRolloffMode.Logarithmic;
                s.minDistance = 3f;
                s.maxDistance = 120f;
                s.dopplerLevel = 0f;
                pool3d[i] = s;
            }
            pool2d = new AudioSource[10];
            for (int i = 0; i < pool2d.Length; i++)
            {
                pool2d[i] = host.AddComponent<AudioSource>();
                pool2d[i].playOnAwake = false;
            }
            music = host.AddComponent<AudioSource>();
            music.loop = true;
            musicB = host.AddComponent<AudioSource>();
            musicB.loop = true;
            ambience = host.AddComponent<AudioSource>();
            ambience.loop = true;

            // wood on leather: a sharp broadband snap with a short ringing body (the "crack" of a barrel hit)
            crack = Variants(3, i => Reverb(Mix(Metal($"crackA{i}", 0.35f, 1900 + i * 220, new[] { 1f, 1.83f, 2.61f, 3.9f }, 22f, 1.2f, 0.7f),
                Impact($"crackB{i}", 0.3f, 180 + i * 20, 1f, 6000f)), 0.25f, 0.4f));
            // off the end or the handle: dull, low, no ring
            thud = Variants(2, i => Mix(Knock($"thudA{i}", 0.25f, 210 + i * 30, 0.9f, 900), Impact($"thudB{i}", 0.25f, 95, 0.4f, 700f)));
            jam = Make("jam", 0.5f, t => (Mathf.Sin(2 * Mathf.PI * 140 * t) * 0.5f + Mathf.Sin(2 * Mathf.PI * 213 * t) * 0.3f) * Mathf.Exp(-t * 9f) * Mathf.Min(1f, t * 3000f));
            foul = Variants(1, i => Mix(Knock("foulA", 0.15f, 900, 0.9f, 5000), Metal("foulB", 0.2f, 2400, new[] { 1f, 2.2f }, 30f, 0.8f, 0.4f)))[0];
            swing = Variants(3, i => Swoosh($"swing{i}", 0.32f, 380 + i * 70, 1800 + i * 200, 0.7f));
            mitt = Mix(Impact("mittA", 0.3f, 150, 1f, 3500f), Knock("mittB", 0.12f, 420, 1f, 4000));
            machine = Mix(Impact("machA", 0.4f, 70, 0.6f, 900f), Swoosh("machB", 0.25f, 600, 3000, 0.5f));
            bounce = Variants(3, i => Mix(Knock($"bounceA{i}", 0.35f, 118 + i * 9, 0.5f, 1800), Impact($"bounceB{i}", 0.3f, 70 + i * 5, 0.3f, 400f)));
            dribble = Variants(2, i => Knock($"dribble{i}", 0.25f, 130 + i * 12, 0.45f, 1500));
            rim = Variants(3, i => Metal($"rim{i}", 0.9f, 520 + i * 70, new[] { 1f, 2.32f, 4.25f, 6.63f }, 7f, 0.6f, 0.75f));
            board = Mix(Knock("boardA", 0.3f, 160, 0.8f, 2500), Metal("boardB", 0.4f, 900, new[] { 1f, 1.7f }, 18f, 0.4f, 0.3f));
            swish = Make("swish", 0.45f, t =>
            {
                float env = Mathf.Sin(Mathf.PI * Mathf.Clamp01(t / 0.45f)) * Mathf.Exp(-t * 3f);
                return N() * 0.35f * env;
            });
            swish = Lowpass(swish, 5000f);
            step = Variants(4, i => Knock($"step{i}", 0.14f, 300 + i * 40, 0.7f, 4000));
            whistle = Make("whistle", 0.9f, t =>
            {
                float trill = 1f + 0.03f * Mathf.Sin(2 * Mathf.PI * 32 * t);
                return Mathf.Sin(2 * Mathf.PI * 2850 * trill * t) * 0.25f * Env(t, 0.02f, 0.9f) + N() * 0.03f * Env(t, 0.02f, 0.9f);
            });
            buzzer = Make("buzzer", 1.2f, t => (Mathf.Repeat(t * 220f, 1f) * 2f - 1f + Mathf.Repeat(t * 331f, 1f) - 0.5f) * 0.25f * Env(t, 0.01f, 1.2f));
            ding = Metal("ding", 1.2f, 1320, new[] { 1f, 2.01f, 3f }, 3f, 0f, 0.45f);
            chime = Mix(Metal("chimeA", 1.5f, 880, new[] { 1f, 2f, 3f }, 2.5f, 0f, 0.35f), Metal("chimeB", 1.5f, 1318, new[] { 1f, 2f }, 2.5f, 0f, 0.3f));
            horn = Reverb(Make("horn", 1.6f, t => (Mathf.Repeat(t * 233f, 1f) * 2f - 1f + Mathf.Repeat(t * 293.7f, 1f) * 2f - 1f + Mathf.Repeat(t * 349.2f, 1f) * 2f - 1f) * 0.12f * Env(t, 0.05f, 1.6f)), 0.4f, 0.8f);
            horn = Lowpass(horn, 2200f);
            cheer = Reverb(Crowd("cheer", 2.6f, 1f), 0.4f, 0.7f);
            groan = Lowpass(Crowd("groan", 1.6f, 0.45f), 900f);
            clap = Variants(1, i => Make("clap", 1.4f, t =>
            {
                float s = 0f;
                for (int k = 0; k < 8; k++)
                {
                    float at = k * 0.17f + (k % 3) * 0.013f;
                    float u = t - at;
                    if (u > 0f) s += N() * Mathf.Exp(-u * 70f) * 0.5f;
                }
                return s;
            }))[0];

            ambStadium = Ambient("stadium", 14f, (t, s) =>
            {
                // distant crowd murmur and a summer-night hum from the light towers
                float murmur = s.Lowpass(s.White(), 0.04f) * (0.7f + 0.3f * Mathf.Sin(t * 0.31f));
                float hum = Mathf.Sin(2 * Mathf.PI * 120 * t) * 0.012f + Mathf.Sin(2 * Mathf.PI * 240 * t) * 0.005f;
                float pulse = Mathf.Repeat(t * 2.7f, 1f);
                float crickets = pulse < 0.3f ? Mathf.Sin(2 * Mathf.PI * 4300 * t) * Mathf.Sin(2 * Mathf.PI * 45 * t) * 0.025f * Mathf.Sin(pulse / 0.3f * Mathf.PI) : 0f;
                return murmur * 0.9f + hum + crickets;
            });
            ambGym = Ambient("gym", 14f, (t, s) =>
            {
                // big empty gym: HVAC rumble plus the odd far-off sneaker squeak
                float hvac = s.Brown() * 0.16f + Mathf.Sin(2 * Mathf.PI * 60 * t) * 0.01f;
                float sq = 0f;
                float ph = Mathf.Repeat(t / 3.7f, 1f);
                if (ph < 0.025f) sq = Mathf.Sin(2 * Mathf.PI * (2100 + 900 * ph / 0.025f) * t) * 0.04f * Mathf.Sin(ph / 0.025f * Mathf.PI);
                return hvac + sq;
            });
            ambLobby = Ambient("lobby", 12f, (t, s) => s.Brown() * 0.12f + Mathf.Sin(2 * Mathf.PI * 60 * t) * 0.006f);
            musicCalm = Ambient("calm", 16f, (t, s) =>
            {
                // warm suspended chord that breathes: Dsus2 over a low D
                float chord = Mathf.Sin(2 * Mathf.PI * 73.4f * t) * 0.07f + Mathf.Sin(2 * Mathf.PI * 110f * t) * 0.05f
                              + Mathf.Sin(2 * Mathf.PI * 164.8f * t) * 0.035f + Mathf.Sin(2 * Mathf.PI * 220f * t) * 0.02f;
                float swell = 0.55f + 0.45f * Mathf.Sin(t * 2 * Mathf.PI / 16f);
                return chord * swell;
            });
            musicMatch = Groove("match", 96f, 4);
        }

        // ------------------------------------------------------------------ playback

        public static void At(AudioClip c, Vector3 pos, float vol = 1f, float pitch = 1f)
        {
            Init();
            if (c == null) return;
            var s = pool3d[next3d];
            next3d = (next3d + 1) % pool3d.Length;
            s.transform.position = pos;
            s.pitch = pitch;
            s.volume = vol;
            s.clip = c;
            s.Play();
        }

        public static void Ui(AudioClip c, float vol = 1f, float pitch = 1f)
        {
            Init();
            if (c == null) return;
            var s = pool2d[next2d];
            next2d = (next2d + 1) % pool2d.Length;
            s.pitch = pitch;
            s.PlayOneShot(c, vol);
        }

        static AudioClip Pick(AudioClip[] set) => set[Random.Range(0, set.Length)];
        static float Vary => Random.Range(0.94f, 1.06f);

        /// <summary>Bat meets ball. quality 1 = sweet spot, 0 = off the end or the handle.</summary>
        public static void Contact(Vector3 p, float quality, float power)
        {
            Init();
            float vol = Mathf.Clamp(0.5f + power * 0.6f, 0.4f, 1f);
            if (quality > 0.7f) At(Pick(crack), p, vol, Vary * Mathf.Lerp(0.95f, 1.08f, quality));
            else if (quality > 0.3f) { At(Pick(crack), p, vol * 0.6f, 0.85f); At(Pick(thud), p, vol * 0.7f, Vary); }
            else { At(Pick(thud), p, vol, Vary); At(jam, p, 0.5f, Vary); }
        }
        public static void FoulTip(Vector3 p) { Init(); At(foul, p, 0.8f, Vary); }
        public static void Swing(Vector3 p, float speed) { Init(); At(Pick(swing), p, Mathf.Clamp01(speed / 30f) * 0.9f, Mathf.Lerp(0.85f, 1.15f, Mathf.Clamp01(speed / 35f))); }
        public static void Mitt(Vector3 p) { Init(); At(mitt, p, 1f, Vary); }
        public static void Machine(Vector3 p) { Init(); At(machine, p, 0.9f, Vary); }
        public static void Bounce(Vector3 p, float speed) { Init(); At(Pick(bounce), p, Mathf.Clamp01(speed / 6f), Vary); }
        public static void Dribble(Vector3 p) { Init(); At(Pick(dribble), p, 0.6f, Vary); }
        public static void Rim(Vector3 p, float speed) { Init(); At(Pick(rim), p, Mathf.Clamp(speed / 5f, 0.25f, 1f), Vary); }
        public static void Board(Vector3 p, float speed) { Init(); At(board, p, Mathf.Clamp(speed / 6f, 0.3f, 1f), Vary); }
        public static void Swish(Vector3 p) { Init(); At(swish, p, 0.9f, Vary); }
        public static void Step(Vector3 p, float vol = 0.4f) { Init(); At(Pick(step), p, vol, Vary); }
        public static void Whistle() { Init(); Ui(whistle, 0.5f); }
        public static void Buzzer() { Init(); Ui(buzzer, 0.5f); }
        public static void Ding(float pitch = 1f) { Init(); Ui(ding, 0.6f, pitch); }
        public static void Chime() { Init(); Ui(chime, 0.6f); }
        public static void Horn() { Init(); Ui(horn, 0.6f); }
        public static void Cheer(float vol = 1f) { Init(); Ui(cheer, 0.55f * vol); }
        public static void Groan() { Init(); Ui(groan, 0.4f); }
        public static void Clap(Vector3 p) { Init(); At(clap, p, 0.6f, Vary); }

        public enum Room { Lobby, Stadium, Gym }

        public static void SetAmbience(Room r)
        {
            Init();
            ambience.clip = r == Room.Stadium ? ambStadium : r == Room.Gym ? ambGym : ambLobby;
            ambience.volume = r == Room.Lobby ? 0.4f : 0.6f;
            ambience.Play();
        }

        public enum Music { None, Calm, Match }
        static Music current;
        static float musicTarget;

        public static void SetMusic(Music m)
        {
            Init();
            if (m == current) return;
            current = m;
            var clip = m == Music.Calm ? musicCalm : m == Music.Match ? musicMatch : null;
            (music, musicB) = (musicB, music);
            music.clip = clip;
            music.volume = 0f;
            musicTarget = m == Music.Calm ? 0.45f : 0.3f;
            if (clip != null) music.Play();
            var old = host.GetComponent<Fader>();
            if (old != null) Object.Destroy(old);
            host.AddComponent<Fader>().Init(music, musicB, musicTarget);
        }

        class Fader : MonoBehaviour
        {
            AudioSource inS, outS;
            float target, outStart;
            public void Init(AudioSource i, AudioSource o, float t) { inS = i; outS = o; target = t; outStart = o.volume; }
            void Update()
            {
                float k = Time.unscaledDeltaTime / 1.5f;
                inS.volume = Mathf.MoveTowards(inS.volume, inS.clip != null ? target : 0f, k * target);
                outS.volume = Mathf.MoveTowards(outS.volume, 0f, k * Mathf.Max(0.1f, outStart));
                if (outS.volume <= 0f) outS.Stop();
                if (Mathf.Approximately(inS.volume, target) && outS.volume <= 0f) Object.Destroy(this);
            }
        }

        /// <summary>A crowd: many band-limited voices with a swell. excite 1 = cheer, lower = murmur or groan.</summary>
        static AudioClip Crowd(string name, float dur, float excite)
        {
            int n = (int)(SR * dur);
            var d = new float[n];
            float lp1 = 0, lp2 = 0, lp3 = 0;
            for (int i = 0; i < n; i++)
            {
                float t = i / (float)SR, u = t / dur;
                float env = Mathf.Sin(Mathf.PI * Mathf.Pow(u, 0.5f)) * (0.8f + 0.2f * Mathf.Sin(t * 13f));
                float w = N();
                lp1 += (w - lp1) * 0.12f * excite + (w - lp1) * 0.02f;
                lp2 += (lp1 - lp2) * 0.3f;
                lp3 += (w - lp3) * 0.6f;
                float voices = (lp1 - lp2) * 2.5f + (lp3 - lp1) * 0.25f * excite;
                d[i] = voices * env * 0.9f;
            }
            return Clip(name, d);
        }

        static AudioClip Lowpass(AudioClip c, float cutoff)
        {
            var d = Data(c);
            float a = 1f - Mathf.Exp(-2 * Mathf.PI * cutoff / SR), lp = 0f;
            for (int i = 0; i < d.Length; i++) { lp += (d[i] - lp) * a; d[i] = lp * 1.4f; }
            return Clip(c.name + "_lp", d);
        }

        /// <summary>A light practice groove: kick, clap, hats and a bass line. Plays during matches.</summary>
        static AudioClip Groove(string name, float bpm, int bars)
        {
            float beat = 60f / bpm, stepDur = beat / 4f;
            int steps = bars * 16;
            int n = (int)(SR * stepDur * steps);
            var d = new float[n];
            var kick = Data(Impact("gkick", 0.4f, 52, 0.2f, 300f));
            var clapD = Data(Make("gclap", 0.2f, t => N() * Mathf.Exp(-t * 35f) * 0.5f));
            var hat = Data(Make("ghat", 0.05f, t => N() * Mathf.Exp(-t * 120f) * 0.25f));
            string kp = "x...x...x...x..x", cp = "....x.......x...", hp = "..x...x...x...xx";
            float[] bassNotes = { 55f, 55f, 65.4f, 49f };
            for (int s = 0; s < steps; s++)
            {
                int start = (int)(s * stepDur * SR);
                int k = s % 16;
                if (kp[k] == 'x') Add(d, kick, start, 0.8f);
                if (cp[k] == 'x') Add(d, clapD, start, 0.5f);
                if (hp[k] == 'x') Add(d, hat, start, 0.6f);
            }
            for (int i = 0; i < n; i++)
            {
                float t = i / (float)SR;
                int bar = (int)(t / (beat * 4)) % bassNotes.Length;
                float inBeat = Mathf.Repeat(t, beat / 2f) / (beat / 2f);
                d[i] += Mathf.Sin(2 * Mathf.PI * bassNotes[bar] * t) * 0.16f * Mathf.Exp(-inBeat * 3f);
            }
            return Clip(name, d);
        }

        // ------------------------------------------------------------------ synthesis

        class State
        {
            float lp, b;
            readonly System.Random r = new System.Random(77);
            public float White() => (float)(r.NextDouble() * 2 - 1);
            public float Brown() { b = Mathf.Clamp(b + White() * 0.04f, -1f, 1f); b *= 0.998f; return b * 2f; }
            public float Lowpass(float x, float a) { lp += (x - lp) * a; return lp; }
        }

        static AudioClip[] Variants(int n, System.Func<int, AudioClip> make)
        {
            var a = new AudioClip[n];
            for (int i = 0; i < n; i++) a[i] = make(i);
            return a;
        }

        static float Env(float t, float attack, float dur) => t < attack ? t / attack : Mathf.Clamp01(1f - (t - attack) / (dur - attack));

        static AudioClip Make(string name, float dur, System.Func<float, float> f)
        {
            int n = (int)(SR * dur);
            var d = new float[n];
            for (int i = 0; i < n; i++) d[i] = f(i / (float)SR);
            return Clip(name, d);
        }

        static AudioClip Clip(string name, float[] d)
        {
            float peak = 0f;
            foreach (var x in d) peak = Mathf.Max(peak, Mathf.Abs(x));
            if (peak > 0.98f) for (int i = 0; i < d.Length; i++) d[i] *= 0.98f / peak;
            var c = AudioClip.Create(name, d.Length, 1, SR, false);
            c.SetData(d, 0);
            return c;
        }

        static float[] Data(AudioClip c)
        {
            var d = new float[c.samples];
            c.GetData(d, 0);
            return d;
        }

        /// <summary>Inharmonic struck metal: each partial with its own decay, a noisy transient and a slight pitch fall.</summary>
        static AudioClip Metal(string name, float dur, float f0, float[] ratios, float decay, float noise, float gain)
        {
            int n = (int)(SR * dur);
            var d = new float[n];
            var amps = new float[ratios.Length];
            var phases = new float[ratios.Length];
            for (int k = 0; k < ratios.Length; k++) { amps[k] = 1f / (1f + k * 0.7f); phases[k] = (float)rng.NextDouble() * 6.28f; }
            float lp = 0f;
            for (int i = 0; i < n; i++)
            {
                float t = i / (float)SR;
                float s = 0f;
                float bend = 1f + 0.012f * Mathf.Exp(-t * 30f);
                for (int k = 0; k < ratios.Length; k++)
                    s += Mathf.Sin(2 * Mathf.PI * f0 * ratios[k] * bend * t + phases[k]) * amps[k] * Mathf.Exp(-t * decay * (1f + k * 0.35f));
                float w = N();
                lp += (w - lp) * 0.5f;
                s += (w - lp) * noise * Mathf.Exp(-t * 60f);
                d[i] = s * gain * 0.5f * Mathf.Min(1f, t * 2000f);
            }
            return Clip(name, d);
        }

        /// <summary>A thump: pitched sine drop plus filtered noise. Hits, heavy steps, slams.</summary>
        static AudioClip Impact(string name, float dur, float f0, float noise, float cutoff)
        {
            int n = (int)(SR * dur);
            var d = new float[n];
            float lp = 0f, a = 1f - Mathf.Exp(-2 * Mathf.PI * cutoff / SR), ph = 0f;
            for (int i = 0; i < n; i++)
            {
                float t = i / (float)SR;
                float f = f0 * (1f + 1.8f * Mathf.Exp(-t * 25f));
                ph += 2 * Mathf.PI * f / SR;
                float body = Mathf.Sin(ph) * Mathf.Exp(-t * 7f / dur);
                lp += (N() - lp) * a;
                float crunch = lp * noise * Mathf.Exp(-t * 18f) * 2f;
                d[i] = (body * 0.9f + crunch) * Mathf.Min(1f, t * 3000f);
            }
            return Clip(name, d);
        }

        static AudioClip Knock(string name, float dur, float f0, float noise, float cutoff)
        {
            int n = (int)(SR * dur);
            var d = new float[n];
            float lp = 0f, a = 1f - Mathf.Exp(-2 * Mathf.PI * cutoff / SR);
            for (int i = 0; i < n; i++)
            {
                float t = i / (float)SR;
                lp += (N() - lp) * a;
                d[i] = (Mathf.Sin(2 * Mathf.PI * f0 * t) * Mathf.Exp(-t * 40f) + lp * noise * Mathf.Exp(-t * 50f) * 2f) * 0.6f;
            }
            return Clip(name, d);
        }

        /// <summary>Band-limited noise with a filter sweep and swell: blade and club whooshes.</summary>
        static AudioClip Swoosh(string name, float dur, float fLow, float fHigh, float gain)
        {
            int n = (int)(SR * dur);
            var d = new float[n];
            float lp1 = 0f, lp2 = 0f;
            for (int i = 0; i < n; i++)
            {
                float t = i / (float)SR, u = t / dur;
                float env = Mathf.Sin(Mathf.PI * Mathf.Pow(u, 0.7f));
                float fc = Mathf.Lerp(fLow, fHigh, Mathf.Sin(Mathf.PI * u));
                float a = 1f - Mathf.Exp(-2 * Mathf.PI * fc / SR);
                float w = N();
                lp1 += (w - lp1) * a;
                lp2 += (lp1 - lp2) * a;
                d[i] = (lp1 - lp2) * env * gain * 4f;
            }
            return Clip(name, d);
        }

        static AudioClip Crumble(string name, float dur)
        {
            int n = (int)(SR * dur);
            var d = new float[n];
            float lp = 0f;
            for (int i = 0; i < n; i++)
            {
                float t = i / (float)SR;
                lp += (N() - lp) * 0.05f;
                float grit = rng.NextDouble() < 0.002 * Mathf.Exp(-t * 2f) ? N() * 0.8f : 0f;
                d[i] = (lp * 2.5f + grit) * Mathf.Exp(-t * 2.2f / dur * 2f);
            }
            return Clip(name, d);
        }

        /// <summary>A growl: detuned saws through two moving formants, with breath noise.</summary>
        static AudioClip Roar(string name, float dur)
        {
            int n = (int)(SR * dur);
            var d = new float[n];
            float p1 = 0, p2 = 0, b1 = 0, b2 = 0, c1 = 0, c2 = 0;
            for (int i = 0; i < n; i++)
            {
                float t = i / (float)SR, u = t / dur;
                float f = 62f + 18f * Mathf.Sin(u * Mathf.PI) + 4f * Mathf.Sin(t * 37f) + N() * 3f;
                p1 = Mathf.Repeat(p1 + f / SR, 1f);
                p2 = Mathf.Repeat(p2 + f * 1.01f / SR, 1f);
                float src = (p1 * 2 - 1) + (p2 * 2 - 1) + N() * 0.6f;
                float fA = Mathf.Lerp(400, 700, Mathf.Sin(u * Mathf.PI)), fB = Mathf.Lerp(900, 1300, u);
                float aA = 1f - Mathf.Exp(-2 * Mathf.PI * fA / SR), aB = 1f - Mathf.Exp(-2 * Mathf.PI * fB / SR);
                b1 += (src - b1) * aA; c1 += (b1 - c1) * aA;
                b2 += (src - b2) * aB; c2 += (b2 - c2) * aB;
                float env = Mathf.Min(1f, t * 4f) * Mathf.Clamp01((dur - t) * 1.5f);
                d[i] = (c1 * 0.9f + (b2 - c2) * 0.5f) * env * 0.6f;
            }
            return Clip(name, d);
        }

        static AudioClip Taiko(string name, float dur, float f0, float gain)
        {
            int n = (int)(SR * dur);
            var d = new float[n];
            float ph = 0, lp = 0;
            for (int i = 0; i < n; i++)
            {
                float t = i / (float)SR;
                float f = f0 * (1f + 0.6f * Mathf.Exp(-t * 18f));
                ph += 2 * Mathf.PI * f / SR;
                lp += (N() - lp) * 0.2f;
                d[i] = (Mathf.Sin(ph) * Mathf.Exp(-t * 4.5f) + lp * Mathf.Exp(-t * 60f) * 1.5f) * gain;
            }
            return Clip(name, d);
        }

        static AudioClip Mix(AudioClip a, AudioClip b)
        {
            var da = Data(a);
            var db = Data(b);
            var d = new float[Mathf.Max(da.Length, db.Length)];
            for (int i = 0; i < d.Length; i++) d[i] = (i < da.Length ? da[i] : 0) + (i < db.Length ? db[i] : 0);
            return Clip(a.name + "+", d);
        }

        /// <summary>Schroeder reverb baked into the clip tail.</summary>
        static AudioClip Reverb(AudioClip c, float wet, float tail)
        {
            var dry = Data(c);
            int extra = (int)(SR * tail * 2f);
            var o = new float[dry.Length + extra];
            int[] combs = { 1557, 1617, 1491, 1422 };
            float fb = Mathf.Lerp(0.7f, 0.86f, tail);
            var bufs = new float[combs.Length][];
            var idx = new int[combs.Length];
            for (int k = 0; k < combs.Length; k++) bufs[k] = new float[combs[k]];
            int[] aps = { 225, 556 };
            var abuf = new float[aps.Length][];
            var aidx = new int[aps.Length];
            for (int k = 0; k < aps.Length; k++) abuf[k] = new float[aps[k]];
            for (int i = 0; i < o.Length; i++)
            {
                float x = i < dry.Length ? dry[i] : 0f;
                float y = 0f;
                for (int k = 0; k < combs.Length; k++)
                {
                    float b = bufs[k][idx[k]];
                    y += b;
                    bufs[k][idx[k]] = x + b * fb;
                    idx[k] = (idx[k] + 1) % combs[k];
                }
                for (int k = 0; k < aps.Length; k++)
                {
                    float b = abuf[k][aidx[k]];
                    float v = -y + b;
                    abuf[k][aidx[k]] = y + b * 0.5f;
                    aidx[k] = (aidx[k] + 1) % aps[k];
                    y = v;
                }
                o[i] = x + y * wet * 0.25f;
            }
            return Clip(c.name + "_rv", o);
        }

        static AudioClip Ambient(string name, float dur, System.Func<float, State, float> f)
        {
            int n = (int)(SR * dur);
            var d = new float[n];
            var s = new State();
            for (int i = 0; i < n; i++) d[i] = f(i / (float)SR, s);
            // crossfade the loop seam
            int fade = SR / 2;
            for (int i = 0; i < fade; i++)
            {
                float k = i / (float)fade;
                d[i] = d[i] * k + d[n - fade + i] * (1f - k);
            }
            var trimmed = new float[n - fade];
            System.Array.Copy(d, 0, trimmed, 0, trimmed.Length);
            return Clip(name, trimmed);
        }

        /// <summary>Procedural taiko loop with a low drone: the boss fight's pulse.</summary>
        static AudioClip Drums(string name, float bpm, int bars, bool intense)
        {
            float beat = 60f / bpm;
            int steps = bars * 16;
            float stepDur = beat / 4f;
            int n = (int)(SR * stepDur * steps);
            var d = new float[n];
            var big = Data(Taiko("odaiko", 1.6f, 48, 1f));
            var mid = Data(Taiko("shime", 0.5f, 150, 0.45f));
            var rim = Data(Knock("kachi", 0.12f, 900, 0.8f, 5000));
            // kick on 1 and the "and" of 3; shime fills; rim clicks keep time
            string bigP = intense ? "x..x..x.x...x.x." : "x.......x..x....";
            string midP = intense ? "..x.x...x.x.x.xx" : "....x.......x.x.";
            string rimP = "x.x.x.x.x.x.x.x.";
            var r = new System.Random(5);
            for (int s = 0; s < steps; s++)
            {
                int start = (int)(s * stepDur * SR);
                int k = s % 16;
                float accent = k == 0 ? 1f : 0.8f;
                if (bigP[k] == 'x') Add(d, big, start, 0.9f * accent);
                if (midP[k] == 'x') Add(d, mid, start, 0.6f + (float)r.NextDouble() * 0.2f);
                if (rimP[k] == 'x') Add(d, rim, start, 0.12f);
            }
            // drone: low fifth with slow beating
            for (int i = 0; i < n; i++)
            {
                float t = i / (float)SR;
                d[i] += (Mathf.Sin(2 * Mathf.PI * 41.2f * t) * 0.18f + Mathf.Sin(2 * Mathf.PI * 61.7f * t) * 0.08f)
                        * (0.7f + 0.3f * Mathf.Sin(2 * Mathf.PI * t / (beat * 8)));
            }
            return Clip(name, d);
        }

        static void Add(float[] dst, float[] src, int at, float g)
        {
            for (int i = 0; i < src.Length; i++)
            {
                int j = (at + i) % dst.Length; // wrap tails so the loop is seamless
                dst[j] += src[i] * g;
            }
        }
    }
}
