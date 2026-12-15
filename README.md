# RASSOL

**0.1.9-rc.4 · Windows x64 · Public pre-release**

> [!WARNING]
> **Test build.** You may encounter crashes, startup hangs or performance drops. Back up your saves and extract this build into a separate folder.

[Download the Windows x64 test build](https://github.com/greczkiy/Rassol/releases/download/v0.1.9-rc.4/Rassol-0.1.9-rc.4-win64.zip) · [Release notes and checksums](https://github.com/greczkiy/Rassol/releases/tag/v0.1.9-rc.4)

RASSOL is an unofficial Windows compatibility layer and launcher for GTA VI, based on [VODKA 0.7.3](https://github.com/skuza-oss/vodka/tree/v0.7.3) with [selected changes from 0.7.5](https://github.com/skuza-oss/vodka/compare/v0.7.3...v0.7.5). VODKA builds on LARP. The game and its data are required separately. RASSOL is independent of Rockstar Games and Take-Two.

[Install and troubleshoot](packaging/INSTALL.md) · [Mods and radio](packaging/MODS.md) · [All patches and reversions](packaging/PATCH-HISTORY.md) · [Credits and licenses](packaging/CREDITS.md)

## What changed from VODKA

| Area | RASSOL changes |
| --- | --- |
| Launcher | Separate Windows identity, portable data, local core selection, a revised home page and a built-in release history. Automatic upstream updates are disabled. |
| Graphics | Four presets set detail, output resolution and scaling mode while preserving your Series S/X profile, upscaler and frame generation settings. Auto shows both render and output sizes. Play warns about missing runtimes. Ultra is an explicit choice. |
| Renderer | Changes to texture allocation, resource retirement, pipeline warm-up and command processing. The patch history explains which experiments were reversed. The experimental presentation queue is excluded from this candidate. |
| Controls | A searchable keyboard and mouse editor with per-action reset and conflict feedback. |
| Mods | Four groups cover ViceHook, Kerosene, Our Radio and DLSS 5 OneClick. One switch controls ReShade, RenoDX and DLSSNR together. Import all three files from one local build folder. They stay off until you enable the bundle. See the [built-in controller shortcut](packaging/MODS.md#controller-shortcut). |

Upstream supplies the compatibility layer, graphics backends, upscalers and frame generation technology. The [patch history](packaging/PATCH-HISTORY.md) separates those features from fork changes.

## Getting started

Extract the entire Windows ZIP into a new writable directory. Open **Rassol.exe**, choose your existing game folder and check **System → Runtimes**. Complete the save import or skip it, prepare shaders and start the game. See the [installation guide](packaging/INSTALL.md) for requirements, offline setup and rollback.

## Known limitations

- One Series X startup stopped responding before the scene loaded. Subsequent attempts reached the city. The cause remains under investigation.
- Frame rate depends on the scene, hardware and settings. The historical measurements describe specific builds. A short startup check cannot establish a stable city frame rate.
- Save before closing the game and wait for the save operation to finish. A suspend timeout has been observed at shutdown. Force quit can discard unsaved changes.
- Graphics providers and generation modes depend on the GPU and installed runtimes. Mods can affect stability. Start with the unmodified profile when diagnosing a problem.
- This candidate targets Windows x64. Keep the earlier installation intact for rollback.

Include the version, graphics profile, console selection and steps to reproduce when reporting an issue. Remove personal data from logs. Do not upload game files, saves or music.

## Building on Windows

Use PowerShell 7, Python 3.12 or later, Visual Studio C++ build tools, Windows SDK with DXC, the pinned Rust MSVC toolchain, Node.js 24 and pnpm 11. The reference environment uses Rust 1.98.1, Windows SDK 10.0.26100.0, Node.js 24.24.0 and pnpm 11.29.1.

From this directory run

```powershell
.\Build-Windows.ps1 -Dxc 'C:\Program Files (x86)\Windows Kits\10\bin\10.0.26100.0\x64\dxc.exe'
```

The script uses locked dependencies, builds for generic x86-64, runs tests and checks the output in `dist/Rassol`. Use `-Offline` only with populated Cargo and pnpm caches. The optional `-Jobs` argument sets the worker count. To verify a clean build separately, run `python -B packaging/audit.py --source . --package dist/Rassol`. Copy the complete output outside the source tree before running. The root marker protects the development tree from accidental writes.

The main license is [GPL-3.0-or-later](LICENSE). See [the upstream documentation](UPSTREAM.md) and [upstream changelog](UPSTREAM-CHANGELOG.md) for project history. Use the build entry point above for this fork.
