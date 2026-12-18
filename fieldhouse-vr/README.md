# Fieldhouse VR

A VR training demo for two sports, built on the same stack as `breakpoint-vr`: Unity 6 (6000.0.85f2), URP 17, OpenXR, the Input System, and everything (venues, meshes, textures, sound) generated in code at runtime. No imported assets. Without a headset it runs in desktop mode with mouse and keyboard.

It teaches one real skill per sport, measures every rep the way a coach or a tracking system would, and gives you the one thing to fix next. You practise alongside other players in a shared session, and can play them in a match.

| Sport | Skill taught | Venue | Match |
|---|---|---|---|
| Baseball | **Swinging the bat**: timing, barrel control, attack angle | Night ballpark: two-deck bowl with a crowd, light towers, video board, skyline; batting cage, pitching machine | Home Run Derby |
| Basketball | **Shooting**: arc, depth and line, with backspin | Sunlit practice gym: maple floor with reflections, banners, bleachers; regulation hoop, ball rebounder | Around the World |

| Lobby | Batting | Shooting match (with the network panel) |
|---|---|---|
| ![Lobby](docs/lobby.png) | ![Batting](docs/batting.png) | ![Shooting match](docs/shooting-match.png) |

## The skills

### Batting

Four levels, chosen with 1–4 (VR: A):

1. **Tee work**: a stationary ball at a height and depth you can adjust. Builds a level, repeatable path to the ball.
2. **Front toss**: slow (44–48 mph) and always a strike. Adds timing.
3. **Batting practice**: real BP speed (58–64 mph), moving around the zone.
4. **Live arm**: a mix of fastballs (74–82 mph), changeups and curveballs, with balls and strikes. Adds plate discipline and pitch recognition.

**VR**: the game starts you in the batter's box. The bat is in your right hand if you bat right, your left if you bat left (switch in the menu), and you swing it for real. Contact uses your actual bat speed and path. You only need room to swing, not to walk: once the headset tracks (or you recenter), you're put back in the box, and if you drift half a metre between pitches you slide back.
**Desktop**: move the reticle to where the ball will cross the plate and click to swing. Timing and height are both yours.

Contact uses a collision-efficiency bat model: exit velocity = q·pitch + (1+q)·bat speed, where q peaks at about 0.21 at the sweet spot (68 cm from the knob) and falls off toward the hands and the end. The off-centre distance between bat and ball turns into launch angle and spin. The flight uses drag and Magnus lift, and is scored against the real fence.

After every pitch the coach card shows **exit velocity, launch angle, distance, bat speed, attack angle, where on the bat you hit it and how far out front**. On a miss it shows **how many milliseconds early or late you were and how far over or under the ball**. It then gives you the single most important fix, for example *"Topped it: you hit the top half. Track the ball lower and stay through it."*

### Shooting

Four levels: **Form shooting** (close, one spot), **Free throws**, **Around the world** (five spots around the key) and **Three-pointers**.

**VR**: the ball is always in your shooting hand; there's nothing to squeeze. Push it up at the rim and **tap the trigger** (index finger, either hand) as your arm straightens. A tap with your arm still keeps the ball. Release velocity comes from your hand's tracked velocity, and backspin from your wrist's angular velocity. An optional assist (0 / 35 / 70 %, stick click) evens out controller tracking noise in speed and line. **Your arc is never assisted.**
**Desktop**: look where you want the line. Looking higher adds arc (launch angle = look angle + 30°). Hold the mouse to charge power and release to shoot.

Each shot is measured at the rim plane with the three numbers shooting coaches use: **entry angle (ideal 45°), depth (ideal about 2 in past centre) and left/right**, plus release angle, release speed and backspin. A 2 % error in release speed moves depth by about ±15 cm, which is the whole margin at the rim at 45°. The drill makes that visible.

A rebounder under the hoop catches every shot and passes it back to you, so reps are fast.

## Multiplayer: how other players are simulated

The game is built as a host-authoritative networked game, but the other players are simulated in-process. Three bots (Maya, Jalen and Sofia, each with their own ping and skill) join every session. They are real network clients: **they only act on messages they receive, and the host only knows about them through messages they send.** Every message goes through a simulated link with latency, jitter and packet loss.

- **Links**: each peer has its own one-way latency (18–72 ms), jitter and loss. Events (turns, pitches, swings, shots, results) use a reliable, ordered channel with resends. Poses use an unreliable 20 Hz channel.
- **Avatars**: each peer streams head and two hands at 20 Hz. The host renders remote players with snapshot interpolation and a per-peer adaptive buffer (rtt/2 + 2·jitter + 60 ms). The body, arms and legs are solved from those three points with IK.
- **Fair remote results**: a remote batter's at-bat is replayed on the host behind that peer's interpolation delay. If their swing message arrives after the host has already simulated past contact, the host **rolls back and resimulates**. A remote shooter's release is launched when their delayed avatar reaches the release.
- **Network panel** (Tab, or B in VR): ping, jitter, loss, buffer depth and traffic for every peer. **N** cycles the network between *Normal*, *Congested* (latency ×2.5, +3 % loss) and *Terrible* (×5, +8 %) so you can watch interpolation and rollback cope.

Moving to real networking means replacing `Link` in `Net.cs` with a transport (Netcode for GameObjects, Photon, or plain UDP). Messages, the session, interpolation and rollback stay the same.

### Matches

- **Home Run Derby** (M, or X in VR, in the stadium): two rounds of five pitches each, in turn. Home runs score 3, and line drives and hard-hit balls score 1. Everyone sees each batter's swing and flight.
- **Around the World** (M, or X in VR, in the gym): one shot a turn, and a make moves you to the next of the five spots. First to finish all five wins.

## Controls

| Desktop | VR (Quest Touch) | |
|---|---|---|
| WASD / mouse | Left stick / right stick snap turn | Move / look |
| Click | Swing the bat / shoot the ball | Swing / shoot |
| 1–4 | A | Change level |
| M | X | Start or stop the match |
| G | Right stick click | Shooting assist |
| Esc | Menu button (left controller) | Menu: your height (VR), bat left or right, shoot left or right (set separately), network panel, go to batting / shooting / lobby |
| Tab / N | B | Network panel / network conditions |
| Backspace | Y | Back to the lobby |

The game starts in batting practice. Switch drills from the menu, or walk onto a pad in the lobby.

### Fitting the game to your height (VR)

A swing only feels right if the game puts you at your real height. The game uses Quest's floor-level tracking, so your eyes sit at the height Quest measures above the floor it has stored. That stored floor is often a few centimetres off, and an error of a few centimetres changes where the ball arrives relative to your real swing by the same amount. So on first launch in VR, before the first pitch, the game runs a two-step calibration that takes about ten seconds:

1. **Floor.** Touch the floor with either controller and pull its trigger. The game takes the lowest point that controller reached, and moves the whole tracked space so that point is the game's floor. A/X keeps Quest's floor.
2. **Height.** Stand tall, look ahead, and pull a trigger. Your eye height on the corrected floor, plus 11 cm to the top of your head, is your height. It's shown in feet/inches and cm. If the number is off, the stick changes it 1 cm at a time by moving the floor, since the floor is the only measurement that can be wrong. Then save with the trigger or A/X.

It's saved for next time, and **Height** in the menu runs it again. Your height sets the strike zone and the tee height, how far off the plate you stand (taller batters stand a little farther off), and the height of the coach's card. The game logs the result as `[Calib]` lines in `Player.log`. Without a calibration, the game falls back to the tallest head height it has seen.

## Running it

See [RUN_ON_WINDOWS.md](RUN_ON_WINDOWS.md) for the step-by-step guide (install, batch setup, build, VR via Link, Quest). The short version, with the editor installed:

```powershell
$Unity = "C:\Program Files\Unity\Hub\Editor\6000.0.85f2\Editor\Unity.exe"
Start-Process -Wait $Unity "-batchmode -nographics -projectPath `"$PWD`" -executeMethod Fieldhouse.EditorTools.FieldhouseSetup.Ensure -quit -logFile `"$PWD\Logs\setup.log`""
Start-Process -Wait $Unity "-batchmode -nographics -projectPath `"$PWD`" -buildWindows64Player `"$PWD\Build\Win\Fieldhouse.exe`" -quit -logFile `"$PWD\Logs\build.log`""
.\Build\Win\Fieldhouse.exe -screen-fullscreen 0 -screen-width 1600 -screen-height 900
```

Dev switches: `-venue 0|1|2` (lobby, batting (the default), shooting), `-auto` (the computer takes your swings and shots), `-match` with `-shots` (start the match), `-net 0|1|2` (network condition), `-shots <folder> [-count N] [-every S]` (save screenshots, then quit), `-netpanel`, `-fps N`, `-tour` with `-shots` (fixed camera viewpoints around the venue, to check the world), `-calib` with `-shots` (step through the height calibration panels; desktop never saves a calibration).

## Code map (`Assets/Fieldhouse/Scripts`)

| File | What it does |
|---|---|
| `Game.cs` | Bootstrap, venue loading and fades, global keys |
| `Lobby.cs`, `Batting.cs`, `Shooting.cs` | The three venues: drills, coaching, matches, bot behaviour |
| `Ball.cs` | Ball specs, the 240 Hz flight integrator (gravity, drag, Magnus) and analytic collision shapes |
| `Bat.cs` | Bat geometry, swept bat-ball collision and the collision-efficiency model |
| `Pitching.cs` | Pitch generation and aim solver, plus the desktop swing model |
| `Net.cs` | Simulated links, messages, session, snapshot interpolation and bots |
| `Avatar.cs` | Three-point IK bodies for remote players |
| `World.cs`, `WorldLobby.cs`, `WorldDiamond.cs`, `WorldGym.cs` | Procedural lobby, ballpark and gym |
| `Art.cs` | Generated textures (mowed grass, clay, maple, block, padding, crowd atlas), the night-sky cubemap, swept stands, light glows and beams, static batching, reflection probes |
| `Player.cs`, `Hud.cs` | VR and desktop rig, input and world-space panels |
| `Calibration.cs` | VR floor and height calibration: floor touch, stand tall, check and save |
| `Kit.cs`, `Meshes.cs`, `Tex.cs`, `Look.cs`, `Fx.cs`, `Audio.cs` | Shared with Breakpoint: materials, meshes, textures, post-processing, effects and synthesized audio |

## How the venues stay cheap

Everything is generated at load, behind the fade, and is built to stay well inside a VR frame:

- **One shadow-casting light per venue.** The ballpark's light towers and roof banks are emissive panels with additive glows and faint haze cones, not real spot lights. The gym's sun casts the window patches; a few unshadowed point lights fill.
- **Static batching.** Everything that never moves is merged at load (`Art.Batch`); the pitching machine, live hoop and pads stay separate.
- **The crowd is one mesh** of alpha-tested cards from a 4x4 atlas, with gaps and empty seats: the whole bowl in one draw call.
- **Reflections are captured once.** The gym and lobby floors use a box-projected probe rendered at load, not every frame.
- **Small textures, detail maps.** Grass is a 256 px mowing pattern plus a tiled detail map; the night sky is a 512 px cubemap built once and kept.
- **Contact-shadow blobs** under props instead of ambient occlusion.

Measured in desktop mode (uncapped, 2560x1440, RTX 3070 Laptop): about 2 ms a frame in every venue. The 72 Hz headset budget is 13.9 ms.

## Limitations

- Bots are simulated in-process. There is no real transport yet (see above).
- The VR path compiles and shares all of its logic with desktop mode, but this build was only checked in desktop mode. Swing and release feel need tuning on a headset, and Quest performance hasn't been profiled.
- Pitches come from a pitching machine (one release point, no wind-up to read). A live pitcher avatar would make timing practice closer to a game.
