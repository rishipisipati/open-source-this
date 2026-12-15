# Breakpoint VR

A first-person VR boss rush built around sword duels. You start in the Hall of Gates, a ten-sided courtyard ringed by ten shrine gates. Walk through one and you're in that guardian's arena, with the gate sealed behind you. Win, or fall, and you're back in the hall with your best time written under the gate.

Before your first fight, there's a practice dummy in the hall that walks you through the rules and shows you the damage numbers for every hit.

It's built in **Unity 6 (URP) with OpenXR and the Input System**, for **Meta Quest**. It's been played on a Quest 2 over Link from a Windows laptop. There's also a full mouse-and-keyboard mode with first-person arms, so you can play it without a headset.

| Hall of Gates | Practice dummy | Dummy broken: stab it |
|---|---|---|
| ![Hall of Gates](docs/hub.png) | ![Practice dummy](docs/dummy.png) | ![Dummy open](docs/dummy-open.png) |
| **The Ashen Ronin** | **The Frostbound Abbess: duck** | **The Iron Maw** |
| ![Ashen Ronin](docs/ronin.png) | ![Frostbound Abbess](docs/abbess-duck.png) | ![Iron Maw](docs/iron-maw.png) |
| **The Vermilion Widow** | **The Jade Sentinel** | **The Hollow Shogun** |
| ![Vermilion Widow](docs/widow.png) | ![Jade Sentinel](docs/sentinel.png) | ![Hollow Shogun](docs/shogun.png) |

Every frame above is the game itself, captured with its `-shots` dev switch. There are no imported models, textures, animations or audio files. Everything is generated in code at startup (see *How it's built*).

## The combat

The structure (a hub, boss rooms, fast retries, clear times) and the posture system are inspired by Japanese indie boss rushes like *Kannagi Usagi*. All characters, art, names and content here are original.

- **Health and posture.** Every guardian has a red health bar and an orange posture bar. Your hits and deflects fill posture. Health damage makes posture drain more slowly, so wearing a guardian down makes it easier to break.
- **The armor only gives to two kinds of strike:**
  - **Diagonal cuts from up high**, top-left to bottom-right or top-right to bottom-left. Anything else (flat, straight down, upward) bounces off for no damage.
  - **Stabs.** Push the tip straight in. A stab does light damage (40% of a cut).
- **Cross cuts.** Cut one diagonal and then the other straight away. The second half of the X hits 1.4× harder.
- **Posture break and the finisher.** When posture fills, the guardian is open. A ring and a countdown appear on it. Only a **stab** finishes it; cuts do nothing. Wait more than **7 seconds** and it gets back up with full health.
- **Deflect.** Raise your guard just as a blow lands. A deflect does far more posture damage than a block and costs you almost none. A guardian's weapon flashes white with a glint right before a blockable hit lands, and that's your cue.
- **Red attacks can't be blocked.** The weapon glows red and a marker shows the counter: **DUCK** under sweeps, **SIDESTEP** thrusts. In VR you actually duck and step.
- **Don't mash.** Three blocked or bounced hits in a row and the guardian counterattacks.
- **Gourd.** Three heals per fight. Drinking takes a moment, and getting hit mid-drink spills it.

### The practice dummy

The dummy stands to the left of the notice board. On your first visit it runs a short lesson, one step at a time: cut, cross cut, a swing that bounces off (VR only), stab, break its posture, then finish it with a stab before the 7 seconds run out. It follows exactly the same rules as the guardians.

Every hit pops up a number, for example `10`, `14 cross!`, `4 stab` or `0 bounced off`. Once the lesson's done, the dummy stays there for practice.

### The guardians

| # | Guardian | Arena | Weapon and style | Lives |
|---|---|---|---|---|
| 1 | The Bell Warden | Bellfall Courtyard | Huge, slow, heavy. A delayed slam that baits early parries, and a red sweep to duck. | 1 |
| 2 | The Moonlit Lancer | Moonmirror Pond | Spear duelist: three-jab strings and a red thrust to sidestep. Phase two is faster and adds a red sweep. | 2 |
| 3 | The Ashen Ronin | Cinder Village | Katana. Quick, clean cuts. | 1 |
| 4 | The Frostbound Abbess | Silent Peak | Long staff, and she sweeps early. | 1 |
| 5 | The Iron Maw | Sunken Forge | War hammer. Slow but very hard-hitting, and very tough. | 1 |
| 6 | The Vermilion Widow | Maple Garden | Naginata. Fights at long range. | 1 |
| 7 | The Bamboo Shade | Swaying Grove | Short blade. The fastest of the ten, and the easiest to break. | 1 |
| 8 | The Storm Herald | Storm Cliff | Great axe. Heavy, with a second life. | 2 |
| 9 | The Jade Sentinel | Emerald Stair | Cross-bladed spear with long reach. Patient. | 1 |
| 10 | The Hollow Shogun | Black Sun Throne | Field sword as long as a spear. The last gate. | 2 |

Guardians 3 to 10 share one armored-body builder and three move sets (sword, polearm, heavy). Each one has its own size, build, armor, helmet, weapon, speed, damage and toughness.

## VR interaction design

Most of the work went into making these actions feel physical without being unforgiving for someone wearing a headset for the first time:

- **Guard** is *where your blade is*, not a button. Hold it across the front of your body. Pointing it at the guardian or letting it hang doesn't count.
- **Deflect** is guarding just before the hit, or **swatting**: flicking the blade fast into the incoming strike reopens the deflect window. Only a fresh flick counts, so waving the sword around doesn't keep you protected.
- **Cuts and stabs are judged on the whole stroke**, from where the swing started to where it ended, not just the frame of contact. The judging is deliberately forgiving: a clean diagonal from above always counts as a cut, other thrust-like motions count as stabs, and on an open guardian any thrust-like motion finishes it. Every strike is written to the player log with its numbers (`[Cut]` lines), so the thresholds can be tuned from real play.
- **Ducking** is calibrated to your own standing height.
- **Either hand.** The pause menu has a sword-hand setting. The gourd, the drink button, the dash button and the wrist HUD all move to the other hand.
- **The gourd** heals only when you raise it to your mouth and press its button.
- **The HUD** is diegetic. Your health and posture are on your off-hand wrist, and the guardian's bars float above it. Bars are plain: bright red for what's left, dark for what's gone.
- **Comfort:** smooth movement on the left stick, 30° snap turn on the right (no smooth turning), and the view dims during dashes. In VR there's no camera shake or FOV kick (those are desktop-only).
- **Feedback:** controller haptics on blocks, deflects, hits and finishers, plus sparks, light flashes, hitstop and 3D sound, so you can hear which side a swing is coming from.
- **Pause menu** from inside the headset: resume, sword hand, leave this fight, clear best times, quit.

## Running it

You need **Unity 6 LTS** (tested on 6000.0.85f2) from [Unity Hub](https://unity.com/download). For standalone Quest builds, also add the **Android Build Support** module (with OpenJDK and the Android SDK & NDK).

For a step-by-step Windows guide, including batch-mode builds and dev switches, see [RUN_ON_WINDOWS.md](RUN_ON_WINDOWS.md).

### 1. Open the project (any Mac or PC, no headset)

1. In Unity Hub, click **Add → Add project from disk** and choose this `breakpoint-vr` folder. Open it with Unity 6.
2. The first import takes a few minutes. The project already uses the new Input System, so there's no restart prompt.
3. On first load, a setup script creates `Assets/Scenes/Main.unity` and opens it. If it doesn't, use the menu **Breakpoint → Repair Project Setup**.
4. Press **Play**. With no headset attached it starts in desktop mode. Click the Game view to capture the mouse.

| Desktop controls | |
|---|---|
| Move / look | WASD / mouse |
| Cut (click twice for an X) | Left mouse. Desktop cuts are always diagonal. |
| Stab | F (or a mouse side button) |
| Guard (deflect = press just before impact) | Right mouse |
| Lock on | Q or middle mouse |
| Dash / duck / drink | Space / Ctrl or C / R |
| Pause menu | Esc |

### 2. Play in VR on Windows (Quest + Link)

Quest Link is Windows-only.

1. In the Meta Quest Link PC app, set Link as the active OpenXR runtime, then connect your headset with a Link cable or Air Link.
2. **Edit → Project Settings → XR Plug-in Management**, Windows tab: tick **OpenXR**, and add the **Oculus Touch Controller Profile** under OpenXR.
3. Press **Play** in the editor, or run a Windows build. Either one detects the headset and starts in VR.

### 3. Build to a Meta Quest (standalone)

1. Put the headset in developer mode (Meta Horizon phone app), plug it in by USB-C, and accept "Allow USB debugging" in the headset.
2. **File → Build Profiles → Android → Switch Platform.**
3. Menu **Breakpoint → Configure Player Settings for Meta Quest** (Linear color, IL2CPP, ARM64, API 32, bundle ID).
4. **XR Plug-in Management**, Android tab: tick **OpenXR** and the **Meta Quest Support** feature group, add the Oculus Touch Controller Profile, then **Project Validation → Fix All**.
5. **Build Profiles → Android**: set Run Device to your Quest, then **Build And Run**. It shows up under *Unknown Sources*.

| VR controls (right-handed; A/X swap if left-handed) | |
|---|---|
| Move / snap turn | Left stick / right stick |
| Guard, deflect, cut, stab | Your sword hand |
| Dash | A |
| Drink | Raise the gourd to your mouth + X |
| Duck / sidestep | Your body |
| Pause menu | Menu button, or B / Y |

## How it's built

There's no hand-authored scene content and no imported art. A bootstrap script builds everything at runtime, and the whole game is about 8,400 lines of C# that diff cleanly in git.

- **Procedural animation, not keyframes.** Each guardian is a joint rig driven by `Body.cs`. Attacks are three key poses (anticipation, contact, follow-through). Weapon grips sit on a cylinder around the body, so blending two poses sweeps the weapon through a real arc. Both arms are solved onto the weapon with two-bone IK. Feet plant and step on their own. Springs with slight overshoot sell the windup. Armor plates swing from inertia, and scarves, capes and banners are verlet cloth.
- **Timing that reads.** Windups spring into the anticipation pose, the swing accelerates into contact, and recovery holds the follow-through (your punish window). Delayed attacks hold the coil to bait early parries.
- **Death.** On the final finisher the armor comes apart into physics bodies, crumples, then sinks away in embers.
- **Look.** URP with ACES tonemapping, bloom, color grading and soft shadows. Each arena has its own lighting mood (procedural sky, ambient and fog). Hits pulse the screen edges red, and low health drains the color.
- **Surfaces and meshes.** Tileable albedo and normal maps are generated from noise, and meshes are generated too: lathes, tapered limbs, rounded boxes, a curved katana blade, spear and axe heads, bent armor plates and so on.
- **Sound.** All of it is synthesized at startup: metal clangs, whooshes, impacts, temple bells, ambience beds per room, and a procedural taiko combat loop. Combat sounds are 3D-positioned, and each room has a reverb zone.

```
Assets/Breakpoint/
  Scripts/
    Game.cs        bootstrap, hall ↔ arena flow, intros, fades, hitstop, end cards, best times
    Player.cs      VR/desktop rig, first-person arms, cut/stab judging, guard, lock-on, health, posture, gourd
    Sword.cs       katana geometry, tip-speed tracking, trail
    Boss.cs        attack data and the guardian state machine: windup/hold/active/recovery, posture, break, finisher
    Bosses.cs      names and colors of all ten, plus the Bell Warden and Moonlit Lancer
    Guardians.cs   guardians 3–10: one armored-body builder, three move sets, per-guardian specs
    Puppet.cs      the practice dummy: lesson steps, damage numbers, same rules as the guardians
    Body.cs        procedural rig: pose springs, arm/leg IK, foot stepping, secondary motion, physics collapse
    World.cs       the Hall of Gates and the first two arenas
    Arenas.cs      arenas 3–10
    Hud.cs         wrist HUD (VR), screen bars (desktop), hints and banners
    PauseMenu.cs   in-headset pause menu: resume, sword hand, leave, clear best times, quit
    Look.cs        sky, lighting mood, URP post-processing, hurt/drain effects
    Fx.cs          particles, light flashes, camera trauma, weapon trails
    Audio.cs       synthesized SFX, ambience and music, 3D playback
    AudioCapture.cs  -captureAudio: records the game's own mix to a WAV for screen recordings
    PerfLog.cs     [Perf] frame-timing lines in the player log (VR, or desktop with -fps)
    DevShots.cs    -shots: automated screenshots
    Meshes.cs      procedural meshes and verlet cloth
    Tex.cs         procedural textures and sprites
    Kit.cs         materials, construction helpers, easing, springs, two-bone IK, haptics
  Editor/
    BreakpointSetup.cs  creates the URP asset, material templates, scene, and Quest player settings
```

Guardian move sets are plain data: windup, hold, active and recovery timings, damage, posture damage, reach, arc, lunge, three key poses, and an optional follow-up. Adding a guardian means adding a `Spec` in `Guardians.cs` and an arena in `Arenas.cs`.

## Limitations and next steps

- **Played over Link, not yet standalone.** The Windows build has been played on a Quest 2 over Link, with frame timing and every strike logged. A standalone Quest (Android) build hasn't been tested or profiled. On Quest you'd likely drop shadow distance, HDR and particle rates, and turn on fixed foveated rendering (see `BreakpointSetup.cs` and `Look.cs`).
- **Tuning.** The deflect window, swat threshold, guard zone and cut/stab thresholds are constants in `Player.cs`. Guardian timings are in `Bosses.cs` and `Guardians.cs`.
- **Known visual issues.** The Hollow Shogun's black sun renders as a pink ball, and the Storm Herald's rain is hard to see.
- **`com.unity.pipeline`** is a dev-only package that lets the Unity CLI drive the editor. Remove it before shipping if you don't want it.
- **The art is procedural.** It's built to show the animation and combat systems, not to replace an artist. The pose and combat data don't depend on the meshes, so sculpted models on a skinned skeleton could be swapped in.
- **Single player.** Co-op or 1v1 duels with Netcode for GameObjects or Photon Fusion would be the natural next step. Guardian state is a small set of values that would be straightforward to sync.
