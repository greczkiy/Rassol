# RASSOL 0.1.9-rc.4

## 0.1.9-rc.4 · December 15, 2026

- Added a compact keyboard default for DLSS 5 OneClick. The top-row 6 key and R3 + L1 / RS + LB toggle Neural Rendering. The controller also supports previous profiles using End.
- Assigned the Kerosene menu to F4 on fresh activation. This keeps F7 available for the game camera. Existing profiles are preserved.
- Documented the x64 Visual C++ runtime, WebView2 and the option to defer shader preparation in the setup wizard.

## 0.1.9-rc.3 · December 15, 2026

- Redesigned the launcher around a dark forest and lime palette, illustrated setup and Play headers, and a horizontal navigation bar. Existing manual color overrides are supported.
- Moved Series S and Series X to the main Play screen alongside resolution, upscaling, frame generation and the frame cap. Auto now shows both the internal render size and the output size. The launcher warns when a selected feature needs a missing runtime.
- Fixed a Windows path comparison that could hide the contents of the Mods tab when the same path appeared with different capitalization.
- New Windows installations start in English. EN and RU in the title bar switch the launcher language without changing the game language. Existing preferences are preserved.
- Added short descriptions under the game mod names. They appear before import and remain visible when a dependency is disabled.
- Organized Mods into four groups. ViceHook, Kerosene and Our Radio have separate controls. A single **DLSS 5 OneClick** switch turns ReShade, RenoDX and DLSSNR on or off together. Import all three files from one local build folder. The bundle stays off until you enable it.
- Moved the Neural Rendering controller shortcut into RassolCore. With RenoDX loaded, **R3 + L1** (Xbox **Right Stick click + LB**) presses **End** once while the game is in the foreground. Holding a third button when the combination forms cancels that press. Press **End** on the keyboard to use the same command. Existing ReShade settings are preserved. Release both buttons before using it again. The shortcut works independently of Kerosene and replaces the old DLSSPad add-on and external listener.
- New portable installations start with **Native mods** off. Existing settings are preserved. The graphics bundle operates independently of this switch.
- Corrected launcher and GPU labels without rewriting file paths or logs. Kept the graphics defaults and frame generation options from RC2.

[All patches and reversions](packaging/PATCH-HISTORY.md)
