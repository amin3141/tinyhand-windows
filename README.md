# TinyHand for Windows

A tiny hand on a stick for Windows 11. Point at a slide, tap a detail with a little thock, or draw an arrow during a screen share. The stick swings from below the screen, and the soft shadow pulls in when the fingertip presses down.

![Lavender hand on a presentation slide with the Windows pointer toolbar](docs/preview.png)

**[Download TinyHand for Windows 11 (x64)](https://github.com/amin3141/tinyhand-windows/releases/latest/download/tinyhand-windows.exe)**

Run the standalone executable to enter presentation mode. Its artwork and sounds are built in. Press **Esc** to return to your desktop. The tray icon stays available for your next presentation.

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

The Windows smoke test launches the packaged executable on a separate desktop, exercises its message loop, and checks that it exits cleanly.

```powershell
python tools/smoke_windows.py target/release/tinyhand-windows.exe
```

To build the per-user MSI or test a local WinGet or Chocolatey installation, see the [Windows packaging guide](packaging/README.md).

### Credits and license

This independent Rust port uses Kamran Ahmed’s original TinyHand artwork, tap sounds, and pointer geometry. The bundled sprites were prepared from upstream revision `69c5afc08f010a51f0b4154158d73f91d30508ae`. The import script preserves the hand artwork and prepares separate layers for the extensible rod and shadow. [Original TinyHand](https://github.com/nilbuild/tinyhand) · [Original demo](https://www.youtube.com/watch?v=5Z7rl13t7V4) · [MIT license](LICENSE)
