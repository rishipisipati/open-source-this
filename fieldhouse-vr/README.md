# Fieldhouse VR

A VR training demo for two sports, built on the same stack as `breakpoint-vr`: Unity 6 (6000.0.85f2), URP 17, OpenXR, the Input System, and everything (venues, meshes, textures, sound) generated in code at runtime. No imported assets. Without a headset it runs in desktop mode with mouse and keyboard.

It teaches one real skill per sport, measures every rep the way a coach or a tracking system would, and gives you the one thing to fix next. You practise alongside other players in a shared session, and can play them in a match.

| Sport | Skill taught | Venue | Match |
|---|---|---|---|
| Baseball | **Swinging the bat**: timing, barrel control, attack angle | Night stadium, batting cage, pitching machine | Home Run Derby |
| Basketball | **Shooting**: arc, depth and line, with backspin | Gym, regulation hoop, ball rebounder | Around the World |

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

**VR**: the bat is attached to your bottom hand, and you swing it for real. Contact uses your actual bat speed and path.
**Desktop**: move the reticle to where the ball will cross the plate and click to swing. Timing and height are both yours.

Contact uses a collision-efficiency bat model: exit velocity = q·pitch + (1+q)·bat speed, where q peaks at about 0.21 at the sweet spot (68 cm from the knob) and falls off toward the hands and the end. The off-centre distance between bat and ball turns into launch angle and spin. The flight uses drag and Magnus lift, and is scored against the real fence.

After every pitch the coach card shows **exit velocity, launch angle, distance, bat speed, attack angle, where on the bat you hit it and how far out front**. On a miss it shows **how many milliseconds early or late you were and how far over or under the ball**. It then gives you the single most important fix, for example *"Topped it: you hit the top half. Track the ball lower and stay through it."*

### Shooting

Four levels: **Form shooting** (close, one spot), **Free throws**, **Around the world** (five spots around the key) and **Three-pointers**.

**VR**: grip or trigger to hold the ball, then shoot it like a real ball. Release velocity comes from your hand's tracked velocity, and backspin from your wrist's angular velocity. An optional assist (0 / 35 / 70 %, stick click) evens out controller tracking noise in speed and line. **Your arc is never assisted.**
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
| H | | Switch to left-handed |
| Tab / N | B | Network panel / network conditions |
| Backspace | Y | Back to the lobby |

In the lobby, walk onto a pad to go to a drill.

## Running it

See [RUN_ON_WINDOWS.md](RUN_ON_WINDOWS.md) for the step-by-step guide (install, batch setup, build, VR via Link, Quest). The short version, with the editor installed:

```powershell
$Unity = "C:\Program Files\Unity\Hub\Editor\6000.0.85f2\Editor\Unity.exe"
Start-Process -Wait $Unity "-batchmode -nographics -projectPath `"$PWD`" -executeMethod Fieldhouse.EditorTools.FieldhouseSetup.Ensure -quit -logFile `"$PWD\Logs\setup.log`""
Start-Process -Wait $Unity "-batchmode -nographics -projectPath `"$PWD`" -buildWindows64Player `"$PWD\Build\Win\Fieldhouse.exe`" -quit -logFile `"$PWD\Logs\build.log`""
.\Build\Win\Fieldhouse.exe -screen-fullscreen 0 -screen-width 1600 -screen-height 900
```

Dev switches: `-venue 0|1|2` (lobby, batting, shooting), `-auto` (the computer takes your swings and shots), `-match` with `-shots` (start the match), `-net 0|1|2` (network condition), `-shots <folder> [-count N] [-every S]` (save screenshots, then quit), `-netpanel`, `-fps N`.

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
| `World.cs` | Procedural lobby, stadium and gym |
| `Player.cs`, `Hud.cs` | VR and desktop rig, input and world-space panels |
| `Kit.cs`, `Meshes.cs`, `Tex.cs`, `Look.cs`, `Fx.cs`, `Audio.cs` | Shared with Breakpoint: materials, meshes, textures, post-processing, effects and synthesized audio |

## Limitations

- Bots are simulated in-process. There is no real transport yet (see above).
- The VR path compiles and shares all of its logic with desktop mode, but this build was only checked in desktop mode. Swing and release feel need tuning on a headset, and Quest performance hasn't been profiled.
- Pitches come from a pitching machine (one release point, no wind-up to read). A live pitcher avatar would make timing practice closer to a game.
