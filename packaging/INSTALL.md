# Install RASSOL on Windows x64

## First launch

The launcher opens in English on a fresh installation. Select **EN** or **RU** next to the window controls to switch immediately. The launcher remembers your choice. Other languages and the system language option remain in Settings. This choice does not affect the game language.

Use the Windows release ZIP and your own installed game. The ZIP contains the launcher, the core and replacement shaders. You’ll need a Direct3D 12 compatible GPU and a current graphics driver. Hardware ray tracing requires DXR support.

Check these Windows prerequisites separately from **System → Runtimes**.

- **Launcher** — If the launcher won’t open, install or repair the [Microsoft Edge WebView2 Runtime](https://developer.microsoft.com/en-us/microsoft-edge/webview2/). Choose **Evergreen Bootstrapper** for an online installation or **Evergreen Standalone Installer → x64** for offline setup.
- **Game core** — Install the latest [Microsoft Visual C++ v14 Redistributable for x64](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist?view=msvc-170#latest-supported-redistributable-version) if it’s missing. If Windows reports a missing `MSVCP140.dll`, `VCRUNTIME140.dll` or `VCRUNTIME140_1.dll`, run the [x64 installer](https://aka.ms/vc14/vc_redist.x64.exe) and select **Install** or **Repair**.

1. Extract the entire `Rassol` folder to a new location where you can save files. Keep any earlier installation in its own folder.
2. Open **`Rassol.exe`**. Keep `rassol-portable.txt` beside it. On first launch, RASSOL creates `data`, `cache` and `bindings.ini` here.
3. On **Play**, check the game folder. RASSOL can detect a folder named `Game` next to `Rassol`. Otherwise, click **Choose folder** and select the folder containing `game_scarlett_master.exe`. Use **Change** if the detected path is wrong.
4. Check that the core points to `Rassol\engine\RassolCore.exe`. [Install the recommended components](#install-components) before continuing.
5. Return to **Play**. Under **Bring your saves**, choose **Skip** to start fresh. You can import progress later from **Saves**. To import now, back up your saves first, select the source and click **Import…**.
6. Under **Prepare shaders**, choose **Prepare** to reduce stutter in new areas. When preparation finishes, select **Finish setup** and then **Play**. To finish setup without preparing shaders now, choose **Later**. You can start preparation at any time from the arrow next to **Play** → **Prepare shaders only**.

## Install components

1. Open **System** and scroll past **PC recommendations** to **Runtimes**. You can leave the Windows settings under **PC recommendations** unchanged.
2. Under **Recommended for your GPU**, click **Install recommended** if the button appears. This downloads components over the internet and installs them under `Rassol\engine`. The selection includes Direct3D 12 Agility SDK 1.620.2, SDL3 and graphics components for your current settings.
3. Click **Verify all runtimes**. Check that each recommended item says **Verified**. You can leave optional items uninstalled. Check this list again after changing graphics features.

For offline setup, open **⋯ → Import file…** on the relevant component and select its files or a supported archive from a trusted source. The launcher checks file hashes against the versions it supports.

## Check graphics settings

On **Play**, Auto shows the internal render size and the output size. The first is the resolution the game renders before upscaling. The second is the resolution sent to the display. If a warning says a runtime is missing, open **System → Runtimes**, install the required component and choose **Verify all runtimes**.

The optional [DLSS 5 OneClick bundle](MODS.md#dlss-5-oneclick) has its own **Import** button under **Mods**. Select one local build folder. ReShade, RenoDX and DLSSNR stay off until you enable the bundle. The [controller shortcut](MODS.md#controller-shortcut) is built into RassolCore. No separate controller plug-in or helper program is needed.

## Troubleshooting

| Problem | What to do |
|---|---|
| The launcher window won’t open | Install or repair Microsoft Edge WebView2 Evergreen Runtime, then reopen `Rassol.exe`. |
| The core or replacement shaders are missing | Extract the complete ZIP again into a fresh folder. Keep `engine\RassolCore.exe` and `shader-replace` in their original locations under `Rassol`. |
| A component needs repair | Close the game, choose **Repair** on that component in **System → Runtimes**, then verify again. If an import fails, check the package version and any missing files listed there. |
| **Prepare** is missing | Check the game and core paths. Complete **Bring your saves** by skipping or importing. If setup is already complete, open the arrow beside **Play** and choose **Prepare shaders only**. |
| The game won’t start | Check **Logs** for the first error and **System** for hardware or driver warnings. Compatibility varies by GPU and driver. |
| The game stops responding | Save and close the game window normally whenever possible. Use **Force quit** only if the game is stuck. Unsaved progress may be lost. |

### Return to an earlier version

Automatic updates are disabled. Keep each release in a separate folder. To switch back, close the game and launcher, then open `Rassol.exe` from the earlier installation. Each version keeps its own saves in `data` by default. Back up both versions’ `data` folders before moving progress. Avoid copying launcher settings between versions because they may point to the previous installation.
