# Breakpoint VR

A first-person VR boss rush built around posture duels. You start in a hall with two gates. Walk through one and the gate seals behind you. The guardian rises and the fight is on. Win, or fall, and you're back in the hall with your best time on the gate.

It's built in **Unity 6 (URP) with OpenXR and the Input System**, targeting **Meta Quest**, which is the stack the role calls for. There's also a full mouse-and-keyboard mode, with first-person arms, combos and lock-on, so you can play it in the editor without a headset.

| Hall of Gates | The Bell Warden rises | Bell Warden, mid-fight |
|---|---|---|
| ![Hub](docs/hub.png) | ![Bell Warden intro](docs/warden-intro.png) | ![Bell Warden](docs/warden.png) |
| **Red attack: duck** | **Moonlit Lancer: sidestep the thrust** | **Phase two** |
| ![Perilous sweep](docs/warden-perilous.png) | ![Moonlit Lancer](docs/lancer.png) | ![Lancer phase 2](docs/lancer-phase2.png) |

Every frame above is the game running in the Unity editor, captured from the Game view. There are no imported models, textures, animations or audio files. Everything is generated in code at startup (see *How it's built*).

## The combat

The structure (a hub, boss rooms, fast retries, clear times) and the posture system are inspired by Japanese indie boss rushes like *Kannagi Usagi*. All characters, art, names and content here are original.

- **Every boss has health and posture.** Blocked hits and deflects fill the posture bar. When it's full the boss staggers, and one strike lands a **deathblow**.
- **Deflect.** Raise your guard *just* as a blow lands to deflect it. A deflect does far more posture damage than a block and costs you almost none. Blockable attacks give an audible **chime** about 0.3s before impact. That's your cue.
- **Health damage matters too.** A boss's posture recovers more slowly the more health it's lost. So you punish its recovery frames, then deflect it to pieces.
- **Red attacks can't be blocked.** The weapon glows red and a marker shows the counter: **DUCK** under sweeps, **SIDESTEP** thrusts. In VR you actually duck and step.
- **Don't mash.** Hit a guarding boss three times in a row and it counterattacks.
- **Gourd.** You get three heals per fight. Drinking takes a moment, and getting hit mid-drink spills it.

### Bosses

| | The Bell Warden | The Moonlit Lancer |
|---|---|---|
| Arena | Bellfall Courtyard, at dusk | Moonmirror Pond, at night |
| Style | Huge, slow and heavy. Long, readable windups. | Fast spear duelist who keeps you at range. |
| Moves | Tolling slam, a **delayed** held slam that baits early parries, swing→backswing→slam chain, a leaping Bellquake to close distance, red **Bell Sweep** (duck) | 3-hit jab strings, crescent sweep, a **delayed** overhead feint, leaping Moonfall plunge, red **Piercing Thrust** (sidestep) |
| Lives | 1 | 2. Phase 2 is 20% faster, its crest burns red, and it adds the red **Tide Reaper** sweep. |
| Teaches | Deflect timing, ducking | Deflecting combos, spacing, sidestepping |

## VR interaction design

Most of the work went into making these actions feel physical without being unforgiving for someone wearing a headset for the first time:

- **Guard** is *where your blade is*, not a button. Hold it across the front of your body. Pointing it at the boss or letting it hang doesn't count.
- **Deflect** is guarding just before the hit, or **swatting**: flicking the blade fast into the incoming strike reopens the deflect window. Only a fresh flick counts, so waving the sword around doesn't keep you protected.
- **Attack** by swinging. A hit needs real blade speed, and harder swings do a bit more.
- **Ducking** is calibrated to your own standing height, so it works for a 5'2" student and a 6'4" coach alike.
- **The gourd** heals only when you raise your left hand to your mouth and press X.
- **The HUD** is diegetic. Your health and posture are on your left wrist, and the boss's bars float above the boss. Nothing is glued to your face except brief banners.
- **Comfort:** smooth movement on the left stick, 30° snap turn on the right (no smooth turning), and the view dims during dashes. In VR there's no camera shake or FOV kick (those are desktop-only). Hitstop is a few frames of slow motion, which doesn't move the camera.
- **Feedback:** controller haptics on blocks, deflects, hits and deathblows, plus sparks with light flashes, hitstop, lens shock and 3D-positioned sound, so you can hear which side a swing is coming from.

## Running it

You need **Unity 6 LTS** (tested on 6000.0.85f2) from [Unity Hub](https://unity.com/download). For Quest builds, also add the **Android Build Support** module (with OpenJDK and the Android SDK & NDK) when you install the editor.

### 1. Open the project (any Mac or PC, no headset)

1. In Unity Hub, click **Add → Add project from disk** and choose this `breakpoint-vr` folder. Open it with Unity 6. If the Hub mentions a different patch version, just open it with the one you have.
2. The first import takes a few minutes. The project is already set to use the new Input System, so there's no restart prompt.
3. On first load, a setup script creates `Assets/Scenes/Main.unity` and opens it. If it doesn't, use the menu **Breakpoint → Repair Project Setup**.
4. Press **Play**. With no headset attached it starts in desktop mode. Click the Game view to capture the mouse.

| Desktop controls | |
|---|---|
| Move / look | WASD / mouse |
| Attack (tap again for a 3-hit combo) | Left mouse |
| Guard (deflect = press just before impact) | Right mouse. The blade moves to meet the incoming blow's direction. |
| Lock on to the boss | Q or middle mouse |
| Dash (brief invulnerability) | Space |
| Duck | Ctrl or C |
| Drink from the gourd | R |
| Release mouse / leave arena | Esc / Backspace |

### 2. Play in VR from the editor (Windows PC + Quest Link)

Quest Link is Windows-only. On a Mac, skip to option 3.

1. **Edit → Project Settings → XR Plug-in Management**, Windows tab: tick **OpenXR**.
2. Under **XR Plug-in Management → OpenXR**, add the **Oculus Touch Controller Profile** to Interaction Profiles.
3. In the Meta Quest Link PC app, set Link as the active OpenXR runtime, then connect your headset with Link or Air Link.
4. Press **Play**. It detects the headset and starts in VR.

### 3. Build to a Meta Quest (Mac or PC)

1. Put the headset in developer mode: Meta Horizon phone app → your headset → Developer Mode. Plug it in with USB-C and accept the "Allow USB debugging" prompt in the headset.
2. **File → Build Profiles → Android → Switch Platform.**
3. Menu **Breakpoint → Configure Player Settings for Meta Quest**. This sets Linear color, IL2CPP, ARM64, API 32 and the bundle ID.
4. **Project Settings → XR Plug-in Management**, Android tab: tick **OpenXR**, then tick the **Meta Quest Support** feature group. Under OpenXR, add the **Oculus Touch Controller Profile**.
5. Open **Project Validation** under XR Plug-in Management and click **Fix All**.
6. **Build Profiles → Android**: set Run Device to your Quest, then click **Build And Run**. The game shows up in the headset under *Unknown Sources*.

| VR controls | |
|---|---|
| Move / snap turn | Left stick / right stick |
| Guard, deflect, attack | Your sword hand (see above) |
| Dash | A |
| Drink | Raise left hand to mouth + X |
| Duck / sidestep | Your body |

## How it's built

There's no hand-authored scene content and no imported art. A bootstrap script builds everything at runtime, and the whole game is about 5,600 lines of C# that diff cleanly in git.

- **Procedural animation, not keyframes.** Each boss is a joint rig (pelvis, spine, chest, neck, head, arms, legs) driven by `Body.cs`. Attacks are authored as three key poses: *anticipation*, *contact* and *follow-through*. A pose puts the weapon grip on a cylinder around the body and aims the weapon by elevation, so interpolating two poses sweeps the weapon through a real arc instead of cutting through the torso. Both arms are solved onto the weapon with two-bone IK. Feet plant and step on their own when the body moves or turns. The torso twists, leans and breathes. Springs with slight overshoot sell the windup. Armor plates, pauldrons and the giant bell swing from inertia, and the scarves, tabards and banners are verlet cloth.
- **Timing that reads.** The windup springs into the anticipation pose. The swing itself is driven directly, accelerating into contact and easing out through the follow-through. Recovery holds the follow-through (your punish window) before settling back to guard. Delayed attacks hold the coil to bait early parries.
- **Death.** On the final deathblow the armor comes apart into physics bodies, crumples, then sinks away in embers.
- **Look.** URP with ACES tonemapping, bloom, color grading, vignette and soft shadows. Each room has its own lighting mood (a procedural sky, trilight ambient and fog). Hits pulse the screen edges red, deflects add a lens shock, and low health drains the color.
- **Surfaces and meshes.** Tileable albedo and normal maps are generated from noise (stone, flagstone, planks, bronze, lacquer, rope, water and so on). Meshes are generated too: lathes, tapered limbs, rounded boxes, a curved faceted katana blade, a leaf spear head, bent armor plates, tori and a crescent crest.
- **Sound.** All of it is synthesized at startup: inharmonic struck-metal clangs, filtered whooshes, impacts, a growl, a temple bell with a baked reverb tail, ambience beds per room, and a procedural taiko combat loop that intensifies in phase two. Combat sounds are 3D-positioned, and each room has a reverb zone.

```
Assets/Breakpoint/
  Scripts/
    Game.cs     bootstrap, hub ↔ arena flow, boss intro, fades, hitstop, death dissolve, best times
    Player.cs   VR/desktop rig, first-person arms, combo, directional guard, lock-on, camera feel, health, posture, gourd
    Sword.cs    katana geometry, tip-speed tracking, trail
    Boss.cs     attack data + boss state machine: windup/hold/active/recovery, posture, stagger, deathblow, phase 2
    Bosses.cs   the two bosses: models, stats, key poses and move sets
    Body.cs     procedural rig: pose springs, arm/leg IK, foot stepping, secondary motion, physics collapse
    World.cs    hub and both arenas
    Hud.cs      wrist HUD (VR), souls-style bars with damage chip (desktop), banners
    Look.cs     sky, lighting mood, URP post-processing, hurt/shock/drain effects
    Fx.cs       particles (sparks, dust, embers, ambient fields), light flashes, camera trauma, weapon trails
    Audio.cs    synthesized SFX, ambience and music, 3D playback
    Meshes.cs   procedural meshes and verlet cloth ribbons
    Tex.cs      procedural textures and particle sprites
    Kit.cs      materials, construction helpers, easing, springs, two-bone IK, haptics
  Editor/
    BreakpointSetup.cs  creates the URP asset, material templates, scene, and Quest player settings
```

Boss move sets are plain data. Each attack has windup, hold, active and recovery timings, damage, posture damage, reach, arc, lunge and hop, three key poses, and an optional follow-up with a chance to chain. Adding a third boss means writing another function in `Bosses.cs`.

## Limitations and next steps

- **Tested in the editor, not yet on a headset.** It compiles with zero errors and warnings on Unity 6000.0.85f2 with URP 17. Desktop mode was driven through every flow with no runtime errors: hub, both arenas, the boss intros, boss attacks (including the red sweep and thrust warnings), player death and return to the hub, posture break, deathblow and armor collapse, and the Lancer's phase 2. VR feel still needs tuning on a real Quest: deflect window, swat threshold, guard zone and boss timings. All of these are constants near the top of `Player.cs` and in `Bosses.cs`.
- **Quest performance hasn't been profiled.** The editor look uses MSAA, soft shadows, HDR bloom and an SMAA desktop camera. On Quest you'd likely drop shadow distance and cascades, turn off HDR or use a cheaper bloom, cut particle rates, and enable fixed foveated rendering. The settings are in `BreakpointSetup.cs` and `Look.cs`.
- **`com.unity.pipeline`** is in the manifest. It's a dev-only package that lets the Unity CLI drive the editor (that's how the tests above ran). Remove it before shipping if you don't want it.
- **The art is procedural.** It's built to show the animation and combat systems, not to replace an artist. The next pass would swap in sculpted or AI-generated meshes (e.g. Meshy) on a skinned skeleton, and voice the boss intros with ElevenLabs. The pose and combat data don't depend on the meshes.
- **Single player.** The natural next step for a school is co-op or 1v1 posture duels with Netcode for GameObjects or Photon Fusion. Boss state is a small set of values (state, timer, current attack, pose target) that would be straightforward to sync.
