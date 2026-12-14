# Running Breakpoint VR on Windows (agent runbook)

Instructions for an AI coding agent (or a person) on a Windows 10/11 PC. Follow the steps in order. Each step says how to check it worked. Steps marked **[HUMAN]** need the person at the keyboard. Stop and ask them, and don't try to work around it.

Facts you'll need:

| | |
|---|---|
| Unity version | **6000.0.85f2** (Unity 6 LTS). Any 6000.0.x patch should work. |
| Project folder | `breakpoint-vr\` (the folder containing `Assets\`, `Packages\`, `ProjectSettings\`) |
| Scene | `Assets\Scenes\Main.unity` (already listed in Build Settings) |
| Setup method | `Breakpoint.EditorTools.BreakpointSetup.Ensure` |
| Packages | URP 17.0.4, OpenXR 1.13.0, XR Management 4.5.0, Input System 1.11.2, com.unity.pipeline 1.1.0. All resolve automatically from `Packages\manifest.json`. |

The game builds itself in code at runtime: no imported models, textures or audio. With no headset it runs in **desktop mode** (mouse and keyboard).

Below, `$Unity` means the editor executable, normally:

```powershell
$Unity = "C:\Program Files\Unity\Hub\Editor\6000.0.85f2\Editor\Unity.exe"
```

Paths may contain spaces, so always quote them.

---

## 1. Get the project onto the machine

The project may not be in git yet. Do one of these:

- If the repository contains `breakpoint-vr/`, clone it: `git clone <repo-url>`, then `cd <repo>\breakpoint-vr`.
- Otherwise ask the person to copy the `breakpoint-vr` folder over (zip it, excluding `Library\`, `Temp\`, `Logs\` and `UserSettings\`).

**Check:** `Test-Path .\Assets\Breakpoint\Scripts\Game.cs` returns `True`.

Put the project at a short path such as `C:\dev\breakpoint-vr`. Long paths can break Unity's package cache on Windows.

## 2. Install Unity Hub and the editor

```powershell
winget install --id Unity.UnityHub -e --accept-source-agreements
```

`--accept-source-agreements` accepts winget's source terms. **[HUMAN]** Confirm with the person before passing it, or let them run the command.

**[HUMAN] Sign in and activate a license.** Unity requires a signed-in Unity account and an activated license (the free Personal license is fine) before the editor will open. Ask the person to open Unity Hub, sign in, and add a Personal license under *Preferences → Licenses*. Don't enter credentials yourself.

Then install the editor. Easiest: the person clicks **Installs → Install Editor → 6000.0.85f2** (or the newest 6000.0 LTS) in Unity Hub. Headless alternative:

```powershell
& "C:\Program Files\Unity Hub\Unity Hub.exe" -- --headless install --version 6000.0.85f2
```

If the headless install says the version isn't in the release list, fall back to the Hub UI or use another 6000.0.x LTS. Windows Mono build support is included by default, which is all you need for steps 3 to 6.

For Quest builds (step 8) also add **Android Build Support** with **OpenJDK** and **Android SDK & NDK Tools**. Those modules need licence terms accepted. **[HUMAN]** Ask the person before accepting.

**Check:** `Test-Path $Unity` returns `True`.

## 3. First import and project setup (batch mode)

The first import downloads packages and builds `Library\`, which takes 5 to 15 minutes. Run it headless and wait for the process to exit:

```powershell
cd C:\dev\breakpoint-vr
& $Unity -batchmode -nographics -projectPath "$PWD" `
  -executeMethod Breakpoint.EditorTools.BreakpointSetup.Ensure `
  -quit -logFile "$PWD\Logs\setup.log"
# Unity.exe returns immediately in PowerShell unless you wait for it:
# wrap the call as  Start-Process -FilePath $Unity -ArgumentList ... -Wait  if it doesn't block.
```

`Ensure` creates or repairs the URP pipeline asset, the material templates in `Assets\Breakpoint\Resources\`, and `Assets\Scenes\Main.unity` with its Build Settings entry. Running it again is harmless.

**Check:**

```powershell
Select-String -Path .\Logs\setup.log -Pattern "error CS" | Measure-Object   # Count must be 0
Select-String -Path .\Logs\setup.log -Pattern "Exiting batchmode successfully"
Test-Path .\Assets\Settings\BP_URP.asset, .\Assets\Breakpoint\Resources\BP_Lit.mat, .\Assets\Scenes\Main.unity
```

If the log shows `error CS`, report the first error with its file and line, and don't edit code to "fix" it without telling the person. A known, harmless line: *"URP Global Settings Asset has been created for you"*.

If the log says the license isn't activated, go back to the **[HUMAN]** step in section 2.

## 4. Build a Windows desktop player

```powershell
& $Unity -batchmode -nographics -projectPath "$PWD" `
  -buildWindows64Player "$PWD\Build\Win\Breakpoint.exe" `
  -quit -logFile "$PWD\Logs\build.log"
```

This builds the scenes in Build Settings (`Main.unity`) using the Mono backend.

**Check:** `Test-Path .\Build\Win\Breakpoint.exe` returns `True`, and `build.log` contains `Build Finished, Result: Success` (or similar wording) and no `error CS`.

## 5. Run it

```powershell
& .\Build\Win\Breakpoint.exe -screen-width 1600 -screen-height 900 -screen-fullscreen 0
```

You can also open the project in the editor (`& $Unity -projectPath "$PWD"`) and press **Play**.

**Check:** the player log has no exceptions:

```powershell
Get-ChildItem "$env:USERPROFILE\AppData\LocalLow" -Recurse -Filter Player.log |
  Sort-Object LastWriteTime -Descending | Select-Object -First 1 |
  Select-String -Pattern "Exception|NullReference"
```

There should be no matches. To check visually, take a screenshot. You should see a dusk courtyard with two red shrine gates: an orange swirl on the left, a blue one on the right.

## 6. Desktop controls (tell the person)

| | |
|---|---|
| Capture mouse | Click the window (Esc releases it) |
| Move / look | WASD / mouse |
| Attack (tap up to 3x for a combo) | Left mouse |
| Guard (press just before a hit to deflect) | Right mouse |
| Lock on | Q or middle mouse |
| Dash / duck / drink | Space / Ctrl or C / R |
| Leave a fight | Backspace |

Walk into a gate to fight its boss. Left gate: the Bell Warden. Right gate: the Moonlit Lancer.

## 7. Play in VR on Windows (Meta Quest + Link) **[HUMAN]**

This needs a headset, so the person must do the physical steps. You can guide them:

1. Install the **Meta Quest Link** PC app. In it, go to *Settings → General* and set Meta Quest Link as the **active OpenXR runtime**.
2. Connect the headset with a Link cable or Air Link, and enter Link mode in the headset.
3. In the Unity editor: **Edit → Project Settings → XR Plug-in Management**, Windows (desktop) tab, tick **OpenXR**. Under **XR Plug-in Management → OpenXR**, add **Oculus Touch Controller Profile** to *Interaction Profiles*. Open **Project Validation** and click **Fix All**.
4. Press **Play** in the editor. The game detects the headset and starts in VR. Or rebuild with step 4; the built exe also starts in VR when Link is active.

VR controls: left stick moves, right stick snap-turns, A dashes. Hold the sword across your body to guard and swing it to attack. Raise the left hand to your mouth and press X to drink. You physically duck and step.

## 8. Build to a Quest (standalone, optional)

Needs the Android modules from step 2. Do it in the editor UI:

1. **File → Build Profiles → Android → Switch Platform.**
2. Menu **Breakpoint → Configure Player Settings for Meta Quest**.
3. **XR Plug-in Management**, Android tab: tick **OpenXR** and the **Meta Quest Support** feature group. Add the Oculus Touch Controller Profile, then **Project Validation → Fix All**.
4. **[HUMAN]** Headset in developer mode (Meta Horizon phone app), plugged in by USB-C, "Allow USB debugging" accepted in the headset.
5. **Build Profiles → Android → Run Device:** the Quest, then **Build And Run**. The app appears under *Unknown Sources*.

Quest performance hasn't been profiled. See the README's limitations section if frame rate is low.

## Troubleshooting

| Symptom | Fix |
|---|---|
| Pink/magenta objects | The URP asset isn't assigned. Rerun step 3 (`Ensure`), or use menu **Breakpoint → Repair Project Setup**. |
| `The type name 'ParticleSystem' could not be found` | Add `"com.unity.modules.particlesystem": "1.0.0"` to `Packages\manifest.json` if it's missing, then reopen. |
| Input does nothing in the editor | Click the Game view to capture the mouse. Active Input Handling must be *Input System Package* (`activeInputHandler: 1` in `ProjectSettings\ProjectSettings.asset`). |
| Batch mode hangs on first run | It's importing. Watch the log file grow. If nothing is written for 10+ minutes, check that the license is activated (section 2). |
| Package resolution errors | Delete `Library\` and `Packages\packages-lock.json` (if present) and rerun step 3. Check the machine can reach `packages.unity.com`. |

## Rules for the agent

- Don't sign in, enter passwords or license keys, or accept license terms yourself. Ask the person.
- Don't commit or push unless the person asks.
- `com.unity.pipeline` is a dev-only package for driving the editor from a CLI. It's safe to leave in, and don't remove it unless asked.
- Report results honestly: say which checks passed, which you couldn't run (anything needing a headset), and quote any errors verbatim.
