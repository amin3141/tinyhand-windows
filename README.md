# TinyHand for Windows

A tiny hand on a stick for Windows 11. Point at a slide, tap a detail with a little thock, or draw an arrow during a screen share. The stick swings from below the screen, and the soft shadow pulls in when the fingertip presses down.

**[Download the Windows 11 installer (.msi, x64)](https://github.com/amin3141/tinyhand-windows/releases/download/v0.4.4/TinyHand-0.4.4-x64.msi)** · [Portable executable](https://github.com/amin3141/tinyhand-windows/releases/latest/download/tinyhand-windows.exe)

### Install and launch

Run the MSI, open **Start**, and search for **TinyHand**. To launch it with one click, right-click the search result and choose **Pin to taskbar**. Click the pinned icon again to toggle the pointer. Press **Esc** to return to normal clicking.

### WinGet

Once the [WinGet catalog submission](https://github.com/microsoft/winget-pkgs/pull/506674) is approved and indexed, install TinyHand from a terminal with this command. Until then, use the MSI above.

```powershell
winget install --id amin3141.TinyHand --exact --source winget
```

### Controls

![Lavender hand on a presentation slide with the Windows pointer toolbar](docs/preview.png)

| Action | Control |
| --- | --- |
| Show or hide the hand | Ctrl+Alt+H, click the tray icon, or launch TinyHand again |
| Tap the screen | Left-click. TinyHand takes the click while presenting |
| Draw | Hold the left button and drag |
| Add an arrowhead | Hold Ctrl as you release the drag |
| Clear the ink | Ctrl+Alt+X. Finished strokes also fade after three seconds |
| Switch pointer | Move to the bottom center of the screen and use the toolbar. The ellipsis opens the visual gallery |
| Mute or unmute | Speaker button on the toolbar |
| Change settings or quit | Right-click the overlay or its tray icon |

### Customize the pointer

Choose **Water** under **Pointer style** to see ripples bend the desktop beneath the hand. Flick the pointer and stop to send a swell across the palm and around the fingers. Tap for a ripple or drag to leave a fading stroke. [Watch the nine-second Water demo](https://github.com/amin3141/tinyhand-windows/releases/download/v0.4.4/TinyHand-Water-0.4.4.mp4).

While Water is visible, TinyHand samples a small rectangle of the desktop around the hand in memory. The app neither saves nor uploads these pixels. If the desktop sample is unavailable, the water remains translucent. Without Direct3D 11, TinyHand uses the original Water artwork.

Choose **Monster** under **Pointer style** to try the 3D hand. Hold the left mouse button to curl the finger toward the screen and drag to draw with the tip of its amber claw. The other knuckles flex, vapor drifts toward you, and gnats scatter when you tap. The animation uses Direct3D 11. If the renderer is unavailable, TinyHand uses the original Monster artwork.

Choose **Lava** under **Pointer style** to watch the magma move beneath the crust. Bubbles form and burst along the seams, even when you hold the pointer still. Tap to send a wave of heat down the finger and scatter sparks from the point of contact.

Choose from 36 hand materials, a glowing laser, three pointer sizes, and 15 tap sounds. To keep a favorite in reach, select it, right-click, and choose **Pin current pointer to toolbar slot**. The five hand slots are customizable. The laser has its own button.

For your own artwork, choose **Import hand from PNG**. Use a transparent PNG with one extended fingertip pointing straight up. A narrow vertical stick beneath the wrist can supply the rod texture. TinyHand can also attach a rod to a hand-only image. Imported hands appear in the gallery. Scroll the mouse wheel inside the gallery to change pages when it holds more than 40 pointers.

TinyHand saves preferences and imported artwork in `%LOCALAPPDATA%\TinyHand Windows`. For a meeting or recording, share the entire display so the audience can see the desktop overlay.

### Build

On Windows, use stable Rust with the MSVC target, the Visual Studio C++ build tools, and the Windows SDK. The GNU target also works with a MinGW resource compiler.

```powershell
cargo build --release --locked
cargo test --release --locked
.\target\release\tinyhand-windows.exe
```

On a Windows PC with Direct3D 11 hardware, run `cargo test --release --locked monster -- --include-ignored` to check the animated hand, nail position during a drag, and vapor at different angles.

Run `cargo test --release --locked water -- --include-ignored` to check the water simulation and refraction on Direct3D 11 hardware. Set `$env:TINYHAND_LIVE_CHECK = '1'` beforehand to include the interactive compositor check. It briefly displays a synthetic test scene.

The Windows smoke test launches the packaged executable on a separate desktop, exercises its message loop, and checks that it exits cleanly.

```powershell
python tools/smoke_windows.py target/release/tinyhand-windows.exe
```

To build the per-user MSI or test a local WinGet or Chocolatey installation, see the [Windows packaging guide](packaging/README.md).

### Credits and license

This independent Rust port uses Kamran Ahmed’s original TinyHand artwork, tap sounds, and pointer geometry. The bundled sprites were prepared from upstream revision `69c5afc08f010a51f0b4154158d73f91d30508ae`. The import script preserves the hand artwork and prepares separate layers for the extensible rod and shadow. [Original TinyHand](https://github.com/nilbuild/tinyhand) · [Original demo](https://www.youtube.com/watch?v=5Z7rl13t7V4) · [MIT license](LICENSE)
