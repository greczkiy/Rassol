# Optional mods

Close the game and open **Mods**. There are four groups, three for game plug-ins and one for graphics. New portable installations start with **Native mods** off. Imported components stay off until you enable them. Changes apply the next time you start the game. Back up your saves before trying mods and use them only in offline play.

| Group | What it does | Requirements |
| --- | --- | --- |
| [ViceHook](https://github.com/0x000NULL/vicehook) | Loads compatible ASI plug-ins from the local mods folder | Turn on **Native mods** |
| [Kerosene](https://github.com/ACDevkit/Kerosene) | Adds the optional trainer and menu | Enable ViceHook first |
| [Our Radio](https://gtavimods.org/en/mods/our-radio-7d2dfc) | Plays your local music | Enable ViceHook first |
| **DLSS 5 OneClick** | Switches [ReShade](https://reshade.me/), RenoDX and DLSSNR on or off together | Works independently of **Native mods** |

## Import from a local build

The clean download includes the launcher controls and an empty radio folder. Supply third-party plug-ins from a separate local build you trust.

1. Choose **Import** next to the group you want. Select the folder in the source build that contains the core and the required files. For builds that keep the core in `engine`, select that folder.
2. The launcher checks the expected file names and SHA-256 hashes. Unsupported versions are rejected. The importer skips music, logs, personal settings and installer programs.
3. For game plug-ins, turn on **Native mods** and then **ViceHook** before enabling Kerosene or Our Radio. Turn both off before disabling ViceHook. To pause all three game plug-ins, turn off **Native mods**.
4. Start the game and check **Logs**. The switches show the state of the installed files. Compatibility varies by driver and game version.

## DLSS 5 OneClick

The bundle contains three files, one each for ReShade, RenoDX and DLSSNR. Choose **Import** on the DLSS 5 OneClick row and select a single source folder. The launcher can keep verified files that are already installed and add any missing ones. After import, all three components are off.

Use **DLSS 5 OneClick** to switch all three on or off together. If all files are present but only some components are active, the launcher shows a partial activation notice. Click once to enable the entire bundle. Click again to turn it all off.

### Keyboard and controller shortcuts

1. With the game closed, enable **DLSS 5 OneClick** in **Mods**. Leave Kerosene off if you only need the graphics effect.
2. In the game, press **6** on the keyboard’s top row. On PlayStation click the right stick while holding **L1**. On Xbox click the right stick while holding **LB**. Release both buttons before using the combination again.
3. The shortcut toggles Neural Rendering. Choose the frame generation multiplier separately on the Play screen.

RASSOL creates a minimal ReShade.ini with `NRToggleKey=54` under `[RenoDX.DLSS5]` on first activation if the file is absent. Existing profiles are preserved. For a profile from RC3, End (35) still works. To use a compact keyboard with that profile, close the game and set the existing entry to 54. Controller support requires either 54 or 35. Remove the old DLSSPad add-on or external controller listener before testing.

The controller shortcut holds the selected key for 155 ms while the game is in the foreground. Release keyboard modifiers first. A third controller button held when the combination forms cancels that press. A button pressed before the other may still perform its usual game action.

## Kerosene shortcuts

In a fresh profile, open the menu with **F4** or **R1 + D-pad Left** (Xbox **RB + D-pad Left**). Press the same combination to close it. RASSOL preserves any existing `engine/mods/Kerosene/settings.ini`. If an older menu uses F7, choose F4 under Key Bindings to avoid also switching the camera.

## Music

Select **Music folder** to open `engine/mods/our-radio/music`. Add your own supported MP3 files there. This directory starts completely empty. Back up your tracks separately when changing releases. Importing the plug-in will never import a library.

## Recovering from a conflict

Close the game and back up any files you added. If a mod exists twice, move the duplicate outside the installation and click **Refresh**. A `.disabled` suffix means the file is inactive. If the graphics bundle cannot be disabled normally, unpack a clean copy into a new directory. Keep third-party graphics libraries out of the launcher directory.

The built-in importer accepts a fixed list of files. It does not run third-party installers or copy the older XInput proxy. The core already supports loading ViceHook from the mods directory. An optional mod may have its own settings, network activity and license terms once it is enabled.
