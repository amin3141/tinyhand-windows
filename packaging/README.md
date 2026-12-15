# Windows installer and package-manager builds

The MSI installs TinyHand for the current Windows user in `%LOCALAPPDATA%\Programs\TinyHand` and creates a **TinyHand** Start menu shortcut. Launch the shortcut to try the pointer. Press **Esc** to return to the desktop or right-click the pointer and choose **Quit TinyHand** to exit. Uninstalling removes the program and shortcut. User artwork and preferences live separately in `%LOCALAPPDATA%\TinyHand Windows`.

### Build the packages

Build the x64 release executable first. Install WiX 4 and have Chocolatey CLI available, then run the packaging script from the repository root.

```powershell
cargo build --release --locked
dotnet tool install wix --tool-path .\target\wix --version 4.0.6
.\packaging\Build-Packages.ps1 -WixCommand .\target\wix\wix.exe
```

The script writes the MSI, WinGet manifests and Chocolatey package under `target/packages/<version>`. It embeds the same MSI in the Chocolatey package and puts its actual SHA-256 in both package-manager definitions. Keep those artifacts together when distributing a build.

### Try the 0.2.1 build locally

Choose one installation method for a given test. Quit TinyHand before removing it.

| Method | From the repository root |
| --- | --- |
| MSI | Open `target\packages\0.2.1\msi\TinyHand-0.2.1-x64.msi` |
| Chocolatey local feed | `choco install tinyhand-windows --version 0.2.1 --source "$PWD\target\packages\0.2.1\chocolatey" -y` |
| Validate the release manifests | `winget validate --manifest .\target\packages\0.2.1\winget` |

For a live local WinGet installation, the preview manifests use a loopback URL. In one terminal, serve the MSI directory.

```powershell
python -m http.server 18854 --bind 127.0.0.1 --directory .\target\packages\0.2.1\msi
```

On a PC configured to allow WinGet local manifests, run this in a second terminal. Stop the server with Ctrl+C after installation.

```powershell
winget install --manifest .\target\packages\0.2.1\winget-local --scope user
```

The separate `winget` directory contains the community submission manifests, which reference the release MSI's GitHub URL. That URL must serve this exact MSI before submitting the manifests. The local Chocolatey feed works directly with the bundled installer. [WinGet manifest documentation](https://learn.microsoft.com/en-us/windows/package-manager/package/manifest)
