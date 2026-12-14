using System.IO;
using System.Linq;
using UnityEditor;
using UnityEditor.Build;
using UnityEditor.SceneManagement;
using UnityEngine;
using UnityEngine.Rendering;
using UnityEngine.Rendering.Universal;
using UnityEngine.SceneManagement;

namespace Breakpoint.EditorTools
{
    /// <summary>
    /// Everything in Breakpoint is built from code at runtime, so the only assets the
    /// project needs are one empty scene (for the build list) and two material assets
    /// in Resources (so the Standard shader and its emission variant survive stripping
    /// in device builds). This creates them the first time the project is opened.
    /// </summary>
    [InitializeOnLoad]
    public static class BreakpointSetup
    {
        const string ScenePath = "Assets/Scenes/Main.unity";
        const string ResDir = "Assets/Breakpoint/Resources";

        static BreakpointSetup()
        {
            EditorApplication.delayCall += Ensure;
        }

        [MenuItem("Breakpoint/Repair Project Setup")]
        public static void Ensure()
        {
            if (EditorApplication.isPlayingOrWillChangePlaymode) return;
            EnsurePipeline();
            EnsureMaterials();
            EnsureScene();
        }

        // ------------------------------------------------------------------ URP

        const string SettingsDir = "Assets/Breakpoint/Settings";

        static void EnsurePipeline()
        {
            if (!AssetDatabase.IsValidFolder(SettingsDir))
                AssetDatabase.CreateFolder("Assets/Breakpoint", "Settings");

            const string rendererPath = SettingsDir + "/BP_Renderer.asset";
            const string assetPath = SettingsDir + "/BP_URP.asset";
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

            // Serialized field names are stable across URP 17.x; set them in one place.
            var so = new SerializedObject(urp);
            void Set(string prop, System.Action<SerializedProperty> apply)
            {
                var p = so.FindProperty(prop);
                if (p != null) apply(p);
                else Debug.LogWarning("[Breakpoint] URP asset has no property " + prop);
            }
            Set("m_SupportsHDR", p => p.boolValue = true);
            Set("m_MSAA", p => p.intValue = 4);
            Set("m_RenderScale", p => p.floatValue = 1f);
            Set("m_MainLightShadowsSupported", p => p.boolValue = true);
            Set("m_MainLightShadowmapResolution", p => p.intValue = 2048);
            Set("m_ShadowDistance", p => p.floatValue = 32f);
            Set("m_ShadowCascadeCount", p => p.intValue = 2);
            Set("m_SoftShadowsSupported", p => p.boolValue = true);
            Set("m_AdditionalLightsRenderingMode", p => p.intValue = 1); // per pixel
            Set("m_AdditionalLightsPerObjectLimit", p => p.intValue = 4);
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

        // ------------------------------------------------------------------ materials

        static void EnsureMaterials()
        {
            if (!AssetDatabase.IsValidFolder(ResDir))
                AssetDatabase.CreateFolder("Assets/Breakpoint", "Resources");

            var lit = Shader.Find("Universal Render Pipeline/Lit");
            MakeMaterial("BP_Lit", lit, m => m.EnableKeyword("_NORMALMAP"));
            MakeMaterial("BP_LitEmissive", lit, m =>
            {
                m.EnableKeyword("_NORMALMAP");
                m.EnableKeyword("_EMISSION");
                m.SetColor("_EmissionColor", Color.white);
                m.globalIlluminationFlags = MaterialGlobalIlluminationFlags.RealtimeEmissive;
            });
            MakeMaterial("BP_Cloth", lit, m =>
            {
                m.EnableKeyword("_NORMALMAP");
                m.SetFloat("_Cull", 0f); // two-sided
                m.doubleSidedGI = true;
            });
            MakeMaterial("BP_Additive", Shader.Find("Legacy Shaders/Particles/Additive"), null);
            MakeMaterial("BP_AlphaBlend", Shader.Find("Legacy Shaders/Particles/Alpha Blended"), null);
            MakeMaterial("BP_Sky", Shader.Find("Skybox/Procedural"), null);
        }

        static void MakeMaterial(string name, Shader shader, System.Action<Material> setup)
        {
            string path = ResDir + "/" + name + ".mat";
            var existing = AssetDatabase.LoadAssetAtPath<Material>(path);
            if (existing != null && existing.shader == shader) return;
            if (existing != null) AssetDatabase.DeleteAsset(path); // older pipeline's material
            if (shader == null)
            {
                Debug.LogError("[Breakpoint] Missing shader for " + name);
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
                // Don't clobber a scene the user is editing.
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

        [MenuItem("Breakpoint/Configure Player Settings for Meta Quest")]
        static void ConfigureQuest()
        {
            PlayerSettings.companyName = "Breakpoint";
            PlayerSettings.productName = "Breakpoint VR";
            PlayerSettings.colorSpace = ColorSpace.Linear;
            PlayerSettings.SetApplicationIdentifier(NamedBuildTarget.Android, "com.breakpoint.vrdemo");
            PlayerSettings.SetScriptingBackend(NamedBuildTarget.Android, ScriptingImplementation.IL2CPP);
            PlayerSettings.Android.targetArchitectures = AndroidArchitecture.ARM64;
            PlayerSettings.Android.minSdkVersion = (AndroidSdkVersions)32;
            EditorUserBuildSettings.androidBuildSubtarget = MobileTextureSubtarget.ASTC;
            Debug.Log("[Breakpoint] Player settings set for Quest. Now enable OpenXR for Android in " +
                      "Project Settings > XR Plug-in Management (see README).");
        }
    }
}
