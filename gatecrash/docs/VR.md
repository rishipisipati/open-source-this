# Gatecrash VR (Meta Quest 2 / 3 / Pro)

The VR ride is a WebXR mode of the normal web app, so there's nothing to sideload: the Quest Browser opens it like any other page. It uses the same `RideGame` controller and the same API as the desktop ride, so scoring, health, adaptive selection, speedrun timing and records are identical. Only the presentation and the controls change.

- You ride first person on a full-size bike. The question and the four options sit on a dashboard panel just above the handlebars. The answers are also on the gates ahead.
- Countdown, pause, "bank cleared" and ride-over messages appear on a board straight ahead.
- Comfort: the camera never rolls, shakes or zooms. Lane changes are a quick ~180 ms slide. The road bend and the scenery still move.

## Controls (Touch controllers)

| Input | Riding | Paused / overlays |
|---|---|---|
| Thumbstick flick left/right (either hand) | Change lane | |
| Trigger or grip | Lock in (boost through the gate) | Resume · Ride again · Keep riding · Retry |
| B / Y | Pause | Results (exits VR) · Finish (bank cleared) |
| A / X | | End ride (while paused) |

Controllers buzz on lane changes, lock-ins, right and wrong gates and penalties. Taking the headset off or opening the Quest menu pauses the ride, and that time doesn't count against a speedrun.

## Running it for a headset on your Wi-Fi

WebXR only works on a secure origin (HTTPS or `localhost`), so the dev server has an HTTPS mode with a self-signed certificate.

1. Start the API. The Docker stack serves it at `http://localhost:8080` (see the main README). If something else already uses port 8080, change the `web` port mapping in `docker-compose.yml`.
2. Start the HTTPS dev server and proxy it to that API:

   ```bash
   cd web
   API_PROXY_TARGET=http://localhost:8080 API_PROXY_ORIGIN=http://localhost:8080 npm run dev:vr
   ```

   Vite prints a `Network: https://192.168.x.y:5173/` address. `API_PROXY_ORIGIN` rewrites the Origin header so the API's CSRF check (`APP_ORIGIN`) still passes.
3. On the Quest (same Wi-Fi), open the Browser and go to that `https://192.168.x.y:5173` address. The certificate is self-signed, so tap **Advanced → Proceed**.
4. Sign in, pick a bank in the Garage, and press **Ride in VR** (or **Speedrun in VR**), or press `V`. This button only appears in a browser with a headset. You can also go straight to `/vr/<bank id>`.
5. Press **Enter VR**. Sit comfortably facing forward: the start position is your seat. Long-press the Oculus button to recenter.

### Alternative: USB and `adb reverse` (no certificate warning)

With developer mode on and the headset connected by USB:

```bash
adb reverse tcp:5173 tcp:5173
cd web && API_PROXY_TARGET=http://localhost:8080 API_PROXY_ORIGIN=http://localhost:8080 npm run dev
```

Then open `http://localhost:5173` in the Quest Browser. `localhost` counts as a secure origin.

### Without a headset

`/vr/<bank id>` on a desktop browser offers **Preview on this screen**. It's the same first-person view and in-world HUD, driven by the keyboard (←/→, ↑/Space, Esc, E to end while paused, M to mute). It's useful for layout work. The Immersive Web Emulator browser extension also works for testing the XR path.

## Code

- `web/src/routes/ride/VrRideScreen.svelte`: session lifecycle, XR frame loop, action mapping, HUD state
- `web/src/lib/ride/vrHud.ts`: canvas-texture dashboard and message board, parented to the VR rig
- `web/src/lib/ride/xrInput.ts`: edge-detected Touch controller input and haptics
- `web/src/lib/ride/scene.ts`: `enableXR()` puts the camera in a rig that rides the bike (`local` reference space, foveation on)

## Known gaps

- The PB ghost's "Best" label and the speedrun run card (medal, image export) aren't shown in VR. Results open on the normal results page after you exit.
- No hand tracking yet. Controllers are required.
- There's no screen-reader output in VR. The desktop ride keeps its live regions.
