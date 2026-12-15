using System.Collections.Generic;
using UnityEngine;

namespace Breakpoint
{
    /// <summary>
    /// Every sound is synthesized at startup: layered metal partials, filtered noise, pitched drums,
    /// baked room tails. Combat sounds play in 3D so a VR player hears where a swing comes from.
    /// </summary>
    public static class Sfx
    {
        const int SR = 44100;
        static bool ready;
        static AudioSource[] pool3d, pool2d;
        static int next3d, next2d;
        static AudioSource music, musicB, ambience;
        static GameObject host;

        static AudioClip[] clang, block, hit, swishLight, swishHeavy, swishSpear, stepStone, stepWood;
        static AudioClip glance, heavyStep, slam, roar, gong, warn, glint, crash, drink, dash, bell, sting, deathRumble;
        static AudioClip ambWind, ambNight, ambHall, musicCalm, musicFight, musicFight2;

        static System.Random rng = new System.Random(1234);
        static float N() => (float)(rng.NextDouble() * 2 - 1);

        // ------------------------------------------------------------------ setup

        public static void Init()
        {
            if (ready) return;
            ready = true;
            host = new GameObject("Audio");
            Object.DontDestroyOnLoad(host);
            pool3d = new AudioSource[20];
            for (int i = 0; i < pool3d.Length; i++)
            {
                var go = new GameObject("src3d");
                go.transform.SetParent(host.transform);
                var s = go.AddComponent<AudioSource>();
                s.playOnAwake = false;
                s.spatialBlend = 1f;
                s.rolloffMode = AudioRolloffMode.Logarithmic;
                s.minDistance = 2.5f;
                s.maxDistance = 60f;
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

            clang = Variants(3, i => Metal($"clang{i}", 1.4f, 1100 + i * 170, new[] { 1f, 2.76f, 5.40f, 8.93f, 13.3f }, 5.5f, 0.55f, 0.9f));
            block = Variants(3, i => Metal($"block{i}", 0.6f, 420 + i * 60, new[] { 1f, 2.3f, 3.9f }, 14f, 0.8f, 0.6f));
            hit = Variants(3, i => Impact($"hit{i}", 0.5f, 85 + i * 12, 0.7f, 900f));
            swishLight = Variants(3, i => Swoosh($"swishL{i}", 0.28f, 1800 + i * 300, 4500, 0.35f));
            swishHeavy = Variants(2, i => Swoosh($"swishH{i}", 0.6f, 300 + i * 60, 1400, 0.6f));
            swishSpear = Variants(2, i => Swoosh($"swishS{i}", 0.25f, 2600 + i * 400, 6000, 0.4f));
            stepStone = Variants(4, i => Knock($"stepS{i}", 0.18f, 180 + i * 25, 0.5f, 2500));
            stepWood = Variants(4, i => Knock($"stepW{i}", 0.2f, 240 + i * 30, 0.6f, 1200));
            // a dull, damped knock with a short scrape: the blade skidding off armor without biting
            glance = Mix(Metal("glanceA", 0.4f, 240, new[] { 1f, 1.62f, 2.71f }, 26f, 0.9f, 0.7f), Swoosh("glanceB", 0.22f, 900, 2600, 0.25f));
            heavyStep = Variants(1, i => Impact("heavyStep", 0.9f, 48, 1f, 300f))[0];
            slam = Reverb(Mix(Impact("slamA", 1.6f, 38, 1f, 500f), Crumble("slamB", 1.6f)), 0.35f, 0.5f);
            roar = Reverb(Roar("roar", 2.4f), 0.3f, 0.6f);
            gong = Reverb(Metal("gong", 4f, 110, new[] { 1f, 1.49f, 2.0f, 2.43f, 3.01f, 4.15f }, 0.9f, 0.1f, 1f), 0.25f, 0.6f);
            bell = Reverb(Metal("bell", 6f, 146, new[] { 0.5f, 1f, 1.19f, 1.5f, 2f, 2.5f, 2.66f }, 0.55f, 0.05f, 0.6f), 0.2f, 0.8f);
            warn = Reverb(Mix(Metal("warnA", 0.9f, 1600, new[] { 1f, 1.33f, 2.1f }, 4f, 0.2f, 0.5f), Impact("warnB", 0.8f, 55, 0.4f, 200f)), 0.3f, 0.5f);
            glint = Metal("glint", 0.35f, 3800, new[] { 1f, 2.7f }, 12f, 0f, 0.35f);
            crash = Reverb(Mix(Impact("crashA", 1.2f, 45, 1f, 2000f), Metal("crashB", 1.2f, 700, new[] { 1f, 2.3f, 3.7f, 5.1f }, 5f, 0.9f, 0.7f)), 0.35f, 0.6f);
            drink = Make("drink", 0.6f, t => Mathf.Sin(2 * Mathf.PI * (260 + 180 * Mathf.Sin(2 * Mathf.PI * 7 * t)) * t) * 0.12f * Env(t, 0.02f, 0.6f));
            dash = Swoosh("dash", 0.35f, 500, 2500, 0.5f);
            sting = Reverb(Mix(Taiko("stingA", 1.8f, 62, 1f), Metal("stingB", 3f, 98, new[] { 1f, 1.49f, 2.0f, 3.01f }, 1.2f, 0.1f, 0.6f)), 0.3f, 0.7f);
            deathRumble = Reverb(Crumble("death", 3f), 0.3f, 0.6f);

            ambWind = Ambient("wind", 12f, (t, s) =>
            {
                float lfo = 0.55f + 0.45f * Mathf.Sin(t * 0.37f) * Mathf.Sin(t * 0.13f + 1f);
                return s.Brown() * 0.5f * lfo;
            });
            ambNight = Ambient("night", 12f, (t, s) =>
            {
                float crickets = 0f;
                float pulse = Mathf.Repeat(t * 3.1f, 1f);
                if (pulse < 0.35f) crickets = Mathf.Sin(2 * Mathf.PI * 4600 * t) * Mathf.Sin(2 * Mathf.PI * 40 * t) * 0.05f * Mathf.Sin(pulse / 0.35f * Mathf.PI);
                float water = s.Lowpass(s.White(), 0.02f) * (0.4f + 0.3f * Mathf.Sin(t * 0.8f));
                return crickets * (0.5f + 0.5f * Mathf.Sin(t * 0.21f)) + water * 0.5f + s.Brown() * 0.15f;
            });
            ambHall = Ambient("hall", 12f, (t, s) => s.Brown() * 0.18f + Mathf.Sin(2 * Mathf.PI * 55 * t) * 0.02f);
            musicFight = Drums("fight", 76f, 4, false);
            musicFight2 = Drums("fight2", 92f, 4, true);
            musicCalm = Ambient("calm", 16f, (t, s) =>
            {
                float drone = Mathf.Sin(2 * Mathf.PI * 55 * t) * 0.08f + Mathf.Sin(2 * Mathf.PI * 82.4f * t) * 0.05f;
                float swell = 0.5f + 0.5f * Mathf.Sin(t * 2 * Mathf.PI / 16f);
                return drone * swell;
            });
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
        static float Vary => Random.Range(0.93f, 1.07f);

        public static void Clang(Vector3 p) { Init(); At(Pick(clang), p, 1f, Vary); }
        public static void Block(Vector3 p) { Init(); At(Pick(block), p, 0.9f, Vary); }
        public static void Hit(Vector3 p) { Init(); At(Pick(hit), p, 1f, Vary); }
        public static void Swish(Vector3 p, int weight = 0)
        {
            Init();
            At(weight == 0 ? Pick(swishLight) : weight == 1 ? Pick(swishHeavy) : Pick(swishSpear), p, weight == 1 ? 1f : 0.8f, Vary);
        }
        public static void Step(Vector3 p, bool wood, float vol = 0.5f) { Init(); At(wood ? Pick(stepWood) : Pick(stepStone), p, vol, Vary); }
        public static void HeavyStep(Vector3 p) { Init(); At(heavyStep, p, 0.9f, Vary); }
        public static void Slam(Vector3 p) { Init(); At(slam, p, 1f, Vary); }
        public static void Roar(Vector3 p, float pitch = 1f) { Init(); At(roar, p, 1f, pitch); }
        public static void Glance(Vector3 p) { Init(); At(glance, p, 0.95f, Vary); }
        public static void Gong() { Init(); Ui(gong, 1f); }
        public static void Bell(Vector3 p) { Init(); At(bell, p, 0.6f, 1f); }
        public static void Warn(Vector3 p) { Init(); At(warn, p, 1f, 1f); Ui(warn, 0.4f); }
        public static void Glint(Vector3 p) { Init(); At(glint, p, 0.9f, 1f); }
        public static void Crash(Vector3 p) { Init(); At(crash, p, 1f, 1f); }
        public static void Drink() { Init(); Ui(drink, 0.8f); }
        public static void Dash() { Init(); Ui(dash, 0.5f, Vary); }
        public static void Sting() { Init(); Ui(sting, 0.9f); }
        public static void DeathRumble(Vector3 p) { Init(); At(deathRumble, p, 1f, 1f); }

        public enum Room { Hall, Courtyard, Pond }

        public static void SetAmbience(Room r)
        {
            Init();
            ambience.clip = r == Room.Pond ? ambNight : r == Room.Courtyard ? ambWind : ambHall;
            ambience.volume = r == Room.Hall ? 0.5f : 0.7f;
            ambience.Play();
        }

        public enum Music { None, Calm, Fight, FightPhase2 }
        static Music current;
        static float musicTarget;

        public static void SetMusic(Music m)
        {
            Init();
            if (m == current) return;
            current = m;
            var clip = m == Music.Calm ? musicCalm : m == Music.Fight ? musicFight : m == Music.FightPhase2 ? musicFight2 : null;
            // crossfade: swap sources
            (music, musicB) = (musicB, music);
            music.clip = clip;
            music.volume = 0f;
            musicTarget = m == Music.Calm ? 0.5f : 0.55f;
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
