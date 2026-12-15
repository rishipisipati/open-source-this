using UnityEngine;
using UnityEngine.Rendering;
using UnityEngine.Rendering.Universal;

namespace Fieldhouse
{
    /// <summary>Lighting mood for a room: sky, sun, ambient, fog and color grading.</summary>
    public class Mood
    {
        public Color skyTint = new Color(0.5f, 0.5f, 0.5f), ground = new Color(0.37f, 0.35f, 0.34f);
        public float atmosphere = 1f, skyExposure = 1.3f, sunSize = 0.04f;
        public Color sun = Color.white;
        public float sunIntensity = 1.2f;
        public Vector3 sunEuler = new Vector3(30, -30, 0);
        public Color ambientSky = Color.gray, ambientEquator = Color.gray, ambientGround = Color.black;
        public Color fog = Color.gray;
        public float fogStart = 15f, fogEnd = 80f;
        public float exposure, contrast = 12f, saturation = -5f, bloom = 0.7f, bloomThreshold = 1f, vignette = 0.3f;
        public Color filter = Color.white, shadows = new Color(1, 1, 1, 0), highlights = new Color(1, 1, 1, 0);
        public Color bloomTint = Color.white;
        public float reflections = 1f;
        /// <summary>A generated sky (Art.NightSky) instead of the procedural one.</summary>
        public Cubemap skyCube;
        public float skyRotation;
    }

    public static class Look
    {
        static Volume volume;
        static Vignette vignette;
        static ChromaticAberration aberration;
        static ColorAdjustments grade;
        static float baseVignette, baseSaturation;
        static float hurt, shock, drain;
        static Color vignetteColor = Color.black;

        public static Light Apply(Transform root, Camera cam, Mood m, bool vr)
        {
            // sun
            var sun = new GameObject("Sun").AddComponent<Light>();
            sun.transform.SetParent(root, false);
            sun.type = LightType.Directional;
            sun.color = m.sun;
            sun.intensity = m.sunIntensity;
            sun.shadows = LightShadows.Soft;
            sun.shadowStrength = 0.85f;
            sun.shadowBias = 0.04f;
            sun.shadowNormalBias = 0.3f;
            sun.transform.rotation = Quaternion.Euler(m.sunEuler);
            RenderSettings.sun = sun;

            // sky
            Material sky;
            if (m.skyCube != null)
            {
                sky = Mat.SkyCube(m.skyCube);
                sky.SetFloat("_Exposure", m.skyExposure);
                sky.SetFloat("_Rotation", m.skyRotation);
                sky.SetColor("_Tint", new Color(0.5f, 0.5f, 0.5f));
            }
            else
            {
                sky = Mat.Sky();
                sky.SetFloat("_SunDisk", 2f);
                sky.SetFloat("_SunSize", m.sunSize);
                sky.SetFloat("_SunSizeConvergence", 6f);
                sky.SetFloat("_AtmosphereThickness", m.atmosphere);
                sky.SetColor("_SkyTint", m.skyTint);
                sky.SetColor("_GroundColor", m.ground);
                sky.SetFloat("_Exposure", m.skyExposure);
            }
            RenderSettings.skybox = sky;
            cam.clearFlags = CameraClearFlags.Skybox;

            RenderSettings.ambientMode = AmbientMode.Trilight;
            RenderSettings.ambientSkyColor = m.ambientSky;
            RenderSettings.ambientEquatorColor = m.ambientEquator;
            RenderSettings.ambientGroundColor = m.ambientGround;
            RenderSettings.defaultReflectionMode = DefaultReflectionMode.Skybox;
            RenderSettings.reflectionIntensity = m.reflections;
            RenderSettings.fog = true;
            RenderSettings.fogMode = FogMode.Linear;
            RenderSettings.fogColor = m.fog;
            RenderSettings.fogStartDistance = m.fogStart;
            RenderSettings.fogEndDistance = m.fogEnd;
            DynamicGI.UpdateEnvironment();

            // post-processing
            var camData = cam.GetUniversalAdditionalCameraData();
            camData.renderPostProcessing = true;
            camData.antialiasing = vr ? AntialiasingMode.None : AntialiasingMode.SubpixelMorphologicalAntiAliasing;
            camData.antialiasingQuality = AntialiasingQuality.High;

            if (volume == null)
            {
                volume = new GameObject("PostFX").AddComponent<Volume>();
                Object.DontDestroyOnLoad(volume.gameObject);
                volume.isGlobal = true;
                volume.profile = ScriptableObject.CreateInstance<VolumeProfile>();
            }
            var p = volume.profile;
            T Get<T>() where T : VolumeComponent
            {
                if (!p.TryGet<T>(out var c)) c = p.Add<T>(true);
                return c;
            }

            var tone = Get<Tonemapping>();
            tone.mode.Override(TonemappingMode.ACES);

            var bloom = Get<Bloom>();
            bloom.intensity.Override(m.bloom);
            bloom.threshold.Override(m.bloomThreshold);
            bloom.scatter.Override(0.72f);
            bloom.tint.Override(m.bloomTint);
            bloom.highQualityFiltering.Override(!vr);

            grade = Get<ColorAdjustments>();
            grade.postExposure.Override(m.exposure);
            grade.contrast.Override(m.contrast);
            grade.saturation.Override(m.saturation);
            grade.colorFilter.Override(m.filter);
            baseSaturation = m.saturation;

            var smh = Get<ShadowsMidtonesHighlights>();
            smh.shadows.Override(new Vector4(m.shadows.r, m.shadows.g, m.shadows.b, m.shadows.a));
            smh.highlights.Override(new Vector4(m.highlights.r, m.highlights.g, m.highlights.b, m.highlights.a));

            vignette = Get<Vignette>();
            vignette.intensity.Override(m.vignette);
            vignette.smoothness.Override(0.45f);
            vignette.color.Override(Color.black);
            baseVignette = m.vignette;

            aberration = Get<ChromaticAberration>();
            aberration.intensity.Override(0f);

            if (!vr)
            {
                var grain = Get<FilmGrain>();
                grain.type.Override(FilmGrainLookup.Thin1);
                grain.intensity.Override(0.18f);
            }
            return sun;
        }

        /// <summary>Red edge pulse when the player takes damage.</summary>
        public static void Hurt(float amount) => hurt = Mathf.Clamp01(hurt + amount);
        /// <summary>Lens shock on deflects and deathblows.</summary>
        public static void Shock(float amount) => shock = Mathf.Clamp01(shock + amount);
        /// <summary>Desaturate the world (low health, death).</summary>
        public static void Drain(float amount) => drain = Mathf.Clamp01(amount);

        public static void Tick(float lowHealth)
        {
            if (vignette == null) return;
            float dt = Time.unscaledDeltaTime;
            hurt = Mathf.Max(0, hurt - dt * 1.8f);
            shock = Mathf.Max(0, shock - dt * 3f);
            float danger = Mathf.Clamp01(1f - lowHealth / 0.3f) * (0.6f + 0.4f * Mathf.Sin(Time.unscaledTime * 5f));
            float red = Mathf.Max(hurt, danger * 0.6f);
            vignette.intensity.Override(Mathf.Lerp(baseVignette, 0.55f, red));
            vignette.color.Override(Color.Lerp(Color.black, new Color(0.45f, 0f, 0f), red));
            aberration.intensity.Override(Mathf.Clamp01(shock + hurt * 0.4f));
            grade.saturation.Override(Mathf.Lerp(baseSaturation, -80f, Mathf.Max(drain, danger * 0.3f)));
        }
    }
}
