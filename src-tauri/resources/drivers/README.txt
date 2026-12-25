# AudioMix Bundled Driver Resources

Place the official EV-signed `usbip-win2` installer (`USBip-0.9.8.1-x64.exe`) here before running
`npx.cmd tauri build --bundles nsis` (or run `.\scripts\build-installer.ps1`, which stages it
automatically from your Downloads folder or official GitHub Releases).

Binary `.exe` files in this folder are excluded from Git via `.gitignore` so the repository stays
lightweight while the generated `AudioMix_*_x64-setup.exe` installer is 100% self-contained.
