# Running Fieldhouse VR on Windows (agent runbook)

Instructions for an AI coding agent (or a person) on a Windows 10/11 PC. Follow the steps in order. Each step says how to check it worked. Steps marked **[HUMAN]** need the person at the keyboard. Stop and ask them, and don't try to work around it.

Facts you'll need:

| | |
|---|---|
| Unity version | **6000.0.85f2** (Unity 6 LTS). Any 6000.0.x patch should work. |
| Project folder | `fieldhouse-vr\` (the folder containing `Assets\`, `Packages\`, `ProjectSettings\`) |
| Scene | `Assets\Scenes\Main.unity` (already listed in Build Settings) |
| Setup method | `Fieldhouse.EditorTools.FieldhouseSetup.Ensure` |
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

- If the repository contains `fieldhouse-vr/`, clone it: `git clone <repo-url>`, then `cd <repo>\fieldhouse-vr`.
- Otherwise ask the person to copy the `fieldhouse-vr` folder over (zip it, excluding `Library\`, `Temp\`, `Logs\` and `UserSettings\`).

**Check:** `Test-Path .\Assets\Fieldhouse\Scripts\Game.cs` returns `True`.

Put the project at a short path such as `C:\dev\fieldhouse-vr`. Long paths can break Unity's package cache on Windows.

## 2. Install Unity Hub and the editor

```powershell
winget install --id Unity.UnityHub -e --accept-source-agreements
```

`--accept-source-agreements` accepts winget's source terms. **[HUMAN]** Confirm with the person before passing it, or let them run the command.

**[HUMAN] Sign in and activate a license.** Unity requires a signed-in Unity account and an activated license (the free Personal license is fine) before the editor will open. Ask the person to open Unity Hub, sign in, and add a Personal license under *Preferences → Licenses*. Don't enter credentials yourself.

Unity Hub 4.x installs as an MSIX app package under `C:\Program Files\WindowsApps\UnityTechnologies.UnityHub_*`, not `C:\Program Files\Unity Hub\`. Launch it from the Start menu. `Get-AppxPackage -Name UnityTechnologies.UnityHub` shows the installed version.

Then install the editor. Easiest: the person clicks **Installs → Install Editor → 6000.0.85f2** (or the newest 6000.0 LTS) in Unity Hub. Windows Mono build support is included by default, which is all you need for steps 3 to 6.

Headless alternative: Hub 4 no longer runs `-- --headless` commands. Use the standalone **Unity CLI** instead:

1. Download the installer to a file and read it before running it. Don't pipe it into `iex`:
   ```powershell
   Invoke-WebRequest https://unity.com/install.ps1 -OutFile "$env:TEMP\unity-cli-install.ps1" -UseBasicParsing
   ```
2. Run it with `UNITY_CLI_SKIP_SETUP=1`. Without that, it also runs `unity skill install --all`, which adds Unity skills to every AI agent client on the machine. That's a separate change the person should opt into themselves.
   ```powershell
   $env:UNITY_CLI_SKIP_SETUP = "1"; & "$env:TEMP\unity-cli-install.ps1"
   $UnityCli = "$env:LOCALAPPDATA\Unity\bin\unity.exe"
   ```
   It installs `unity.exe` into `%LOCALAPPDATA%\Unity\bin` and adds that folder to the user PATH.
3. Check the download size, then install the editor only (about 4 GB):
   ```powershell
   & $UnityCli install 6000.0.85f2 --dry-run --non-interactive
   & $UnityCli install 6000.0.85f2 --non-interactive --no-cm
   ```
   **[HUMAN]** Installing into `C:\Program Files\Unity\Hub\Editor\` shows a Windows UAC prompt before the download starts. Tell the person to watch for it and click **Yes**. If nobody approves it, the CLI exits with code 6 and *"The Windows elevation prompt was cancelled or timed out."*

After sign-in, Hub may offer an in-editor tutorial project that it creates with the newest Unity 6 editor (for example 6000.7.x), and it can install that editor too. Don't use that editor for this project. It's pinned to 6000.0.x, and a newer minor version would try to upgrade the packages. If the tutorial project is importing at the same time as step 3, it competes for CPU, so the person can close it.

For Quest builds (step 8) also add **Android Build Support** with **OpenJDK** and **Android SDK & NDK Tools**. Those modules need licence terms accepted. **[HUMAN]** Ask the person before accepting.

**Check:** `Test-Path $Unity` returns `True`.

## 3. First import and project setup (batch mode)

The first import downloads packages and builds `Library\`, which takes 5 to 15 minutes. Run it headless and wait for the process to exit:

```powershell
cd C:\dev\fieldhouse-vr
& $Unity -batchmode -nographics -projectPath "$PWD" `
  -executeMethod Fieldhouse.EditorTools.FieldhouseSetup.Ensure `
  -quit -logFile "$PWD\Logs\setup.log"
# Unity.exe returns immediately in PowerShell unless you wait for it:
# wrap the call as  Start-Process -FilePath $Unity -ArgumentList ... -Wait  if it doesn't block.
```

`Ensure` creates or repairs the URP pipeline asset, the material templates in `Assets\Fieldhouse\Resources\`, and `Assets\Scenes\Main.unity` with its Build Settings entry. Running it again is harmless.

**Check:**

```powershell
Select-String -Path .\Logs\setup.log -Pattern "error CS" | Measure-Object   # Count must be 0
Select-String -Path .\Logs\setup.log -Pattern "Exiting batchmode successfully"
Test-Path .\Assets\Fieldhouse\Settings\FH_URP.asset, .\Assets\Fieldhouse\Resources\FH_Lit.mat, .\Assets\Scenes\Main.unity
```

If the log shows `error CS`, report the first error with its file and line, and don't edit code to "fix" it without telling the person. A known, harmless line: *"URP Global Settings Asset has been created for you"*.

If the log says the license isn't activated, go back to the **[HUMAN]** step in section 2.

## 4. Build a Windows desktop player

```powershell
& $Unity -batchmode -nographics -projectPath "$PWD" `
  -buildWindows64Player "$PWD\Build\Win\Fieldhouse.exe" `
  -quit -logFile "$PWD\Logs\build.log"
```

This builds the scenes in Build Settings (`Main.unity`) using the Mono backend.

**Check:** `Test-Path .\Build\Win\Fieldhouse.exe` returns `True`, and `build.log` contains `Build Finished, Result: Success` (or similar wording) and no `error CS`.

## 5. Run it

```powershell
& .\Build\Win\Fieldhouse.exe -screen-width 1600 -screen-height 900 -screen-fullscreen 0
```

You can also open the project in the editor (`& $Unity -projectPath "$PWD"`) and press **Play**.

**Check:** the player log has no exceptions:

```powershell
Get-ChildItem "$env:USERPROFILE\AppData\LocalLow" -Recurse -Filter Player.log |
  Sort-Object LastWriteTime -Descending | Select-Object -First 1 |
  Select-String -Pattern "Exception|NullReference"
```

There should be no matches. Lines starting `[XR]` that mention `XR_ERROR_FORM_FACTOR_UNAVAILABLE` are expected with no headset connected: the game falls back to desktop mode. To check visually, take a screenshot. You should see batting practice: a night stadium seen from the batter's box, with the pitching machine on the mound straight ahead and the coach card at the lower left. (`-venue 0` starts in the lobby instead.)

**Dev switches** (add them to the command above; all are off by default):

| Switch | What it does |
|---|---|
| `-venue N` | Start in venue N: 0 lobby, 1 batting (stadium, the default), 2 shooting (gym). |
| `-auto` | The computer takes your swings and shots, so a drill runs unattended. |
| `-net N` | Start with network condition N: 0 normal, 1 congested, 2 terrible. |
| `-shots <folder>` | Save screenshots into the folder, then quit. Default: 10, every 2.2 s. Change them with `-count N` and `-every S`. Add `-match` to start the venue's match, `-netpanel` to show the network panel, `-tour` to take each shot from a fixed viewpoint around the venue, and `-calib` to step through the height calibration panels. |
| `-fps N` | Cap the desktop frame rate (72 matches the headset) and write `[Perf] desktop` timing lines to Player.log every 5 s. Use it to compare GPU load between scenes fairly. |
| `-captureAudio <wav>` | Record the game's own audio mix to a WAV file (plus `<wav>.start.txt` with the UTC start time), for lining up with a screen recording. |

## 6. Desktop controls (tell the person)

| | |
|---|---|
| Capture mouse | Click the window (Esc releases it) |
| Move / look | WASD / mouse |
| Batting: aim / swing | Move the reticle to where the ball will cross / click |
| Shooting: aim / shoot | Look at the line (look higher for more arc) / hold click to charge, release to shoot |
| Change level | 1–4 |
| Start or stop the match (Derby / Around the World) | M |
| Shooting assist | G |
| Menu: bat left or right, shoot left or right, network panel, go to batting / shooting / lobby | Esc |
| Network panel / network conditions | Tab / N |
| Back to the lobby | Backspace |

The game starts in batting practice. Switch drills from the menu, or in the lobby walk onto the green pad for batting or the orange pad for shooting.

## 7. Play in VR on Windows (Meta Quest + Link) **[HUMAN]**

This needs a headset, so the person must do the physical steps. You can guide them:

1. Install the **Meta Quest Link** PC app. In it, go to *Settings → General* and set Meta Quest Link as the **active OpenXR runtime**.
2. Connect the headset with a Link cable or Air Link, and enter Link mode in the headset.
3. In the Unity editor: **Edit → Project Settings → XR Plug-in Management**, Windows (desktop) tab, tick **OpenXR**. Under **XR Plug-in Management → OpenXR**, add **Oculus Touch Controller Profile** to *Interaction Profiles*. Open **Project Validation** and click **Fix All**.
4. Press **Play** in the editor. The game detects the headset and starts in VR. Or rebuild with step 4; the built exe also starts in VR when Link is active.

First launch in VR: before the first pitch, a panel asks the person to touch the floor with a controller and pull its trigger, then stand tall and pull a trigger. This fits the game to their real height. Check that the height shown matches theirs. If it doesn't, the stick nudges it 1 cm at a time; then save with the trigger. It's saved, and **Height** in the menu runs it again.

VR controls: left stick moves, right stick snap-turns. The game starts you in the batter's box, and you only need room to swing your arms: the drills keep you on your spot. Batting: the bat is in your right hand (left if you bat left), so take a real swing. Shooting: the ball is always in your shooting hand; push it up at the rim and tap the index-finger trigger as your arm straightens. A changes level, X starts the match, B shows the network panel, Y goes back to the lobby, and right stick click sets the shooting assist. The menu button on the left controller opens the menu: point a controller at a row and pull the trigger to switch batting side or shooting hand, or to go to another drill.

## 8. Build to a Quest (standalone, optional)

Needs the Android modules from step 2. Do it in the editor UI:

1. **File → Build Profiles → Android → Switch Platform.**
2. Menu **Fieldhouse → Configure Player Settings for Meta Quest**.
3. **XR Plug-in Management**, Android tab: tick **OpenXR** and the **Meta Quest Support** feature group. Add the Oculus Touch Controller Profile, then **Project Validation → Fix All**.
4. **[HUMAN]** Headset in developer mode (Meta Horizon phone app), plugged in by USB-C, "Allow USB debugging" accepted in the headset.
5. **Build Profiles → Android → Run Device:** the Quest, then **Build And Run**. The app appears under *Unknown Sources*.

Quest performance hasn't been profiled. See the README's limitations section if frame rate is low.

## Troubleshooting

| Symptom | Fix |
|---|---|
| Pink/magenta objects | The URP asset isn't assigned. Rerun step 3 (`Ensure`), or use menu **Fieldhouse → Repair Project Setup**. |
| `The type name 'ParticleSystem' could not be found` | Add `"com.unity.modules.particlesystem": "1.0.0"` to `Packages\manifest.json` if it's missing, then reopen. |
| Input does nothing in the editor | Click the Game view to capture the mouse. Active Input Handling must be *Input System Package* (`activeInputHandler: 1` in `ProjectSettings\ProjectSettings.asset`). |
| Batch mode hangs on first run | It's importing. Watch the log file grow. If nothing is written for 10+ minutes, check that the license is activated (section 2). |
| Package resolution errors | Delete `Library\` and `Packages\packages-lock.json` (if present) and rerun step 3. Check the machine can reach `packages.unity.com`. |

## Rules for the agent

- Don't sign in, enter passwords or license keys, or accept license terms yourself. Ask the person.
- Don't commit or push unless the person asks.
- `com.unity.pipeline` is a dev-only package for driving the editor from a CLI. It's safe to leave in, and don't remove it unless asked.
- Report results honestly: say which checks passed, which you couldn't run (anything needing a headset), and quote any errors verbatim.
