using System.IO;
using System.Linq;
using UnityEditor;
using UnityEditor.Build;
using UnityEditor.SceneManagement;
using UnityEngine;
using UnityEngine.Rendering;
using UnityEngine.Rendering.Universal;
using UnityEngine.SceneManagement;

namespace Fieldhouse.EditorTools
{
    /// <summary>
    /// Everything in Fieldhouse is built from code at runtime, so the only assets the project needs are one empty
    /// scene (for the build list), the URP pipeline asset, and material templates in Resources (so the shader
    /// variants survive stripping in device builds). This creates or repairs them when the project is opened.
    /// Same setup as Breakpoint VR.
    /// </summary>
    [InitializeOnLoad]
    public static class FieldhouseSetup
    {
        const string ScenePath = "Assets/Scenes/Main.unity";
        const string ResDir = "Assets/Fieldhouse/Resources";
        const string SettingsDir = "Assets/Fieldhouse/Settings";

        static FieldhouseSetup()
        {
            EditorApplication.delayCall += Ensure;
        }

        [MenuItem("Fieldhouse/Repair Project Setup")]
        public static void Ensure()
        {
            if (EditorApplication.isPlayingOrWillChangePlaymode) return;
            EnsurePipeline();
            EnsureMaterials();
            EnsureScene();
        }

        static void EnsurePipeline()
        {
            if (!AssetDatabase.IsValidFolder(SettingsDir))
                AssetDatabase.CreateFolder("Assets/Fieldhouse", "Settings");

            const string rendererPath = SettingsDir + "/FH_Renderer.asset";
            const string assetPath = SettingsDir + "/FH_URP.asset";
            var renderer = AssetDatabase.LoadAssetAtPath<UniversalRendererData>(rendererPath);
            if (renderer == null)
            {
                renderer = ScriptableObject.CreateInstance<UniversalRendererData>();
                AssetDatabase.CreateAsset(renderer, rendererPath);
            }
            var urp = AssetDatabase.LoadAssetAtPath<UniversalRenderPipelineAsset>(assetPath);
            if (urp == null)
            {
                urp = UniversalRenderPipelineAsset.Create(renderer);
                AssetDatabase.CreateAsset(urp, assetPath);
            }

            var so = new SerializedObject(urp);
            void Set(string prop, System.Action<SerializedProperty> apply)
            {
                var p = so.FindProperty(prop);
                if (p != null) apply(p);
                else Debug.LogWarning("[Fieldhouse] URP asset has no property " + prop);
            }
            Set("m_SupportsHDR", p => p.boolValue = true);
            Set("m_MSAA", p => p.intValue = 4);
            Set("m_RenderScale", p => p.floatValue = 1f);
            Set("m_MainLightShadowsSupported", p => p.boolValue = true);
            Set("m_MainLightShadowmapResolution", p => p.intValue = 2048);
            Set("m_ShadowDistance", p => p.floatValue = 40f);
            Set("m_ShadowCascadeCount", p => p.intValue = 2);
            Set("m_SoftShadowsSupported", p => p.boolValue = true);
            Set("m_AdditionalLightsRenderingMode", p => p.intValue = 1);
            Set("m_AdditionalLightsPerObjectLimit", p => p.intValue = 4);
            // the gym's reflection probe is box-projected so the glossy floor reflects the lights where they are
            Set("m_ReflectionProbeBoxProjection", p => p.boolValue = true);
            so.ApplyModifiedPropertiesWithoutUndo();
            EditorUtility.SetDirty(urp);

            GraphicsSettings.defaultRenderPipeline = urp;
            int levels = QualitySettings.names.Length;
            int current = QualitySettings.GetQualityLevel();
            for (int i = 0; i < levels; i++)
            {
                QualitySettings.SetQualityLevel(i, false);
                QualitySettings.renderPipeline = urp;
            }
            QualitySettings.SetQualityLevel(current, false);
            AssetDatabase.SaveAssets();
        }

        static void EnsureMaterials()
        {
            if (!AssetDatabase.IsValidFolder(ResDir))
                AssetDatabase.CreateFolder("Assets/Fieldhouse", "Resources");

            var lit = Shader.Find("Universal Render Pipeline/Lit");
            MakeMaterial("FH_Lit", lit, m => m.EnableKeyword("_NORMALMAP"));
            MakeMaterial("FH_LitEmissive", lit, m =>
            {
                m.EnableKeyword("_NORMALMAP");
                m.EnableKeyword("_EMISSION");
                m.SetColor("_EmissionColor", Color.white);
                m.globalIlluminationFlags = MaterialGlobalIlluminationFlags.RealtimeEmissive;
            });
            MakeMaterial("FH_Cloth", lit, m =>
            {
                m.EnableKeyword("_NORMALMAP");
                m.SetFloat("_Cull", 0f);
                m.doubleSidedGI = true;
            });
            // a coarse base map times a fine tiling detail map: big surfaces (mowed outfield, maple floor) look sharp
            // up close and patterned from afar without large textures
            MakeMaterial("FH_LitDetail", lit, m =>
            {
                m.EnableKeyword("_NORMALMAP");
                m.EnableKeyword("_DETAIL_MULX2");
                m.SetTexture("_DetailAlbedoMap", Texture2D.grayTexture);
                m.SetTexture("_DetailNormalMap", Texture2D.normalTexture);
            });
            // alpha-tested, double-sided: the crowd cards
            MakeMaterial("FH_Cutout", lit, m =>
            {
                m.EnableKeyword("_ALPHATEST_ON");
                m.SetFloat("_AlphaClip", 1f);
                m.SetFloat("_Cutoff", 0.5f);
                m.SetFloat("_Cull", 0f);
                m.renderQueue = (int)RenderQueue.AlphaTest;
                m.SetOverrideTag("RenderType", "TransparentCutout");
            });
            MakeMaterial("FH_SkyCube", Shader.Find("Skybox/Cubemap"), null);
            MakeMaterial("FH_Additive", Shader.Find("Legacy Shaders/Particles/Additive"), null);
            MakeMaterial("FH_AlphaBlend", Shader.Find("Legacy Shaders/Particles/Alpha Blended"), null);
            MakeMaterial("FH_Sky", Shader.Find("Skybox/Procedural"), null);
        }

        static void MakeMaterial(string name, Shader shader, System.Action<Material> setup)
        {
            string path = ResDir + "/" + name + ".mat";
            var existing = AssetDatabase.LoadAssetAtPath<Material>(path);
            if (existing != null && existing.shader == shader) return;
            if (existing != null) AssetDatabase.DeleteAsset(path);
            if (shader == null)
            {
                Debug.LogError("[Fieldhouse] Missing shader for " + name);
                return;
            }
            var m = new Material(shader);
            setup?.Invoke(m);
            AssetDatabase.CreateAsset(m, path);
            AssetDatabase.SaveAssets();
        }

        static void EnsureScene()
        {
            if (!File.Exists(ScenePath))
            {
                if (SceneManager.GetActiveScene().isDirty) return;
                Directory.CreateDirectory("Assets/Scenes");
                var scene = EditorSceneManager.NewScene(NewSceneSetup.EmptyScene, NewSceneMode.Single);
                EditorSceneManager.SaveScene(scene, ScenePath);
                AssetDatabase.Refresh();
            }

            if (!EditorBuildSettings.scenes.Any(s => s.path == ScenePath))
            {
                EditorBuildSettings.scenes = new[] { new EditorBuildSettingsScene(ScenePath, true) }
                    .Concat(EditorBuildSettings.scenes).ToArray();
            }

            var active = SceneManager.GetActiveScene();
            if (string.IsNullOrEmpty(active.path) && !active.isDirty)
                EditorSceneManager.OpenScene(ScenePath);
        }

        [MenuItem("Fieldhouse/Configure Player Settings for Meta Quest")]
        static void ConfigureQuest()
        {
            PlayerSettings.companyName = "Fieldhouse";
            PlayerSettings.productName = "Fieldhouse VR";
            PlayerSettings.colorSpace = ColorSpace.Linear;
            PlayerSettings.SetApplicationIdentifier(NamedBuildTarget.Android, "com.fieldhouse.vrdemo");
            PlayerSettings.SetScriptingBackend(NamedBuildTarget.Android, ScriptingImplementation.IL2CPP);
            PlayerSettings.Android.targetArchitectures = AndroidArchitecture.ARM64;
            PlayerSettings.Android.minSdkVersion = (AndroidSdkVersions)32;
            EditorUserBuildSettings.androidBuildSubtarget = MobileTextureSubtarget.ASTC;
            Debug.Log("[Fieldhouse] Player settings set for Quest. Now enable OpenXR for Android in " +
                      "Project Settings > XR Plug-in Management (see README).");
        }
    }
}
