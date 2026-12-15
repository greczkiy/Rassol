# RASSOL patch history

RASSOL is a Windows fork of [VODKA](https://github.com/skuza-oss/vodka). This history follows the changes made in the fork, from the first local builds to the Windows release candidate. The original LARP compatibility layer, graphics backends, upscalers and frame generation support come from upstream. The version numbers below belong to RASSOL.

The first development work used VODKA 0.7.2. The numbered builds start from [VODKA 0.7.3](https://github.com/skuza-oss/vodka/tree/v0.7.3) (`8ae22b02f19c`). RASSOL 0.1.7 brought over selected changes from [VODKA 0.7.5](https://github.com/skuza-oss/vodka/compare/v0.7.3...v0.7.5) (`926b76c`). The rest of the fork continued on the 0.7.3 base.

**Reading the measurements.** Base FPS counts frames rendered by the game before frame generation. Early manual drives, later scripted routes and short startup checks answer different questions. The hardware, traffic, camera, graphics settings and state of the shader cache all affect the result. The figures below explain individual decisions. They do not form a speed comparison across versions.

## 0.1.0 - First standalone build

14 December 2026

- Gave the Windows launcher its own identity, shortcuts, artwork and settings. The local builds kept separate saves, mods and caches while sharing the game files. Disabled the upstream updater to prevent it from replacing the fork. The core still used the upstream executable name in this build.
- Added Low, Medium, High and Ultra detail presets. The first version changed world and image settings independently of output resolution, render scale and frame generation. Ultra combined several quality levels.
- Added a Super Quality scale of 85% and separate controls for changing scale without rewriting other graphics settings. The launcher previews the aligned render dimensions used by the runtime.
- Reduced repeated work when binding vertex inputs and root parameters. Cached pipeline properties after descriptor selection, simplified tracking of partially loaded texture mip levels and avoided waking the entire read queue for a single eligible request.

## 0.1.1 - Memory budgets and frame reporting

14 December 2026

- Switched the launcher to `RassolCore.exe`, added migration for the bundled core path and introduced the in-app release history in English and Russian.
- At 4K with a Windows GPU memory budget above 12 GiB and up to 16 GiB, reduced texture heap size from 128 to 64 MiB and the compaction threshold from 384 to 192 MiB. Texture resolution stayed the same. Allocation searches skip unsuitable heaps earlier, and idle reserve heaps can be returned under pressure.
- Reused descriptor and upload addresses, skipped unnecessary indexing and sorting when checking command dependencies, and moved deferred shader cache cleanup to a background worker that combines repeated requests.
- Added individual base frame times, GPU waits, queue idle time, command preparation costs and memory pressure to the session log. The local frame report could now show long frames that the earlier interval summaries obscured.

An alternative sharpening pass was tested separately. The original RCAS filter stayed in place.

## 0.1.2 - Background submission and batched texture uploads

14 December 2026

- Enabled a submission worker on eligible Windows systems with at least 16 logical processors available for frame work. It checked dependencies and submitted ready groups in order. Operations requiring an immediate result, including publication of ray tracing geometry, retained a synchronization point.
- Batched compatible texture layout conversions and shared transitions on the temporary GPU buffer. Destination copies kept their original order. Overlapping regions and single uploads retained the serial path.
- Reduced repeated resource references in dense scenes and stopped completion processing at the first unresolved wait. Added worker backlog, wait causes and synchronous fallback counts to the logs.

The final sections of two manual drives averaged 18.37 base FPS with background submission and 25.77 with inline submission. Those runs differed in workload and available memory. The smoother control run informed the next default. An alternative address cache cleanup algorithm also regressed on write-heavy tests and was dropped.

## 0.1.3 - Inline submission restored

14 December 2026

- Restored submission on the calling thread by default. Early submission of ready groups and batched texture uploads were retained. Background submission remained available for diagnosis.
- Grouped consecutive buffer, descriptor table and constant bindings under one lock. Draws, barriers, pipeline changes and cancellation checks end the group. Memory validation can check up to 32 regions per read lock.
- Allowed up to two additional workers from the existing pool to assist with urgent geometry pipelines when both CPU capacity and memory headroom permit.
- Added phase timings for memory checks, command processing, pipeline waits, Reflex and presentation. Work on different threads can overlap.

## 0.1.4 - Geometry allocation and resource lifetime

14 December 2026

- On eligible 4K configurations, moved 4 MiB geometry pages into dedicated 16 MiB heaps. A single page could previously keep a shared 128 MiB heap alive. The old allocator remains a fallback.
- Under sustained video memory pressure, allowed idle pages to be unmapped after one second. Reclamation is rate-limited and pauses if recently released pages are needed again.
- Added a guarded path for compatible NVIDIA color targets to share storage when their physical pages, ranges, formats and descriptions match exactly. It excludes partial overlaps, depth targets and sensitive HDR formats.
- Extended the frame report with the slowest 30-second window, changes in frame generation, memory headroom and early unmaps.

## 0.1.5 - CPU placement and command translation trials

14 December 2026

- On the tested Ryzen 9 9950X3D topology, kept the game on the larger-cache die and assigned eight translation workers to the other die. The previous policy remained available for other topologies, restricted processor masks and manual overrides.
- On eligible high-thread-count systems, allowed the first complete command chunk to be handed off after 192 words. Later chunks kept the 384-word threshold. A bounded look-ahead could prioritize a much heavier translation job while limiting how often the first job could be overtaken. GPU command order was preserved.

Both changes were experimental. The control showed fewer long frames, and the next build disabled both by default.

## 0.1.6 - Streaming, resource release and repeatable routes

14 December 2026

- Added a memory-sensitive RAM cache for frequently requested BCPack texture blocks, with a 128 or 256 MiB budget. Uncompressed reads can go directly into a private mip buffer. Writes into game memory retain the protected copy path.
- Moved some final D3D12 buffer releases to a bounded background queue after GPU completion. The queue is limited to 256 objects and an estimated 16 MiB. Memory pressure restores the original path.
- Added streaming, cache, error and release timing counters. Returned CPU placement and early command translation to the previous defaults.
- Added a separate post-build test using a fresh working copy of a fixed save. It measured a low street camera, a city panorama and a drive in traffic separately. Camera position, vehicle motion and route checks helped identify incomplete runs. These tools were part of the development workflow.

## 0.1.7 - Pipeline warm-up and selected upstream changes

15 December 2026

- Added startup preparation for uncommon graphics pipeline combinations seen on the city route. Extra preparation can increase loading time. Reduced duplicate pipeline lookups, reused temporary storage and grouped small writes to GPU memory.
- Added fallback scratch storage for ray tracing work when the original region is too small. Split eligible texture preparation and publication work across workers while retaining publication order and cancellation checks.
- Integrated selected 0.7.5 work on DirectStorage file access, BCPack cache indexing, XMA audio decoding, memory locking and reuse of recently freed pages. Retained the RASSOL RAM cache and streaming priorities. The vectorized XMA path is gated on AVX2 support.
- Added checks for 36 camera turns across the three route types. Reports distinguished Ray Reconstruction from fallback to ordinary DLSS upscaling. The selected build kept the existing render scheduling and lighting defaults after other variants showed frequent fallback on some flights.

The trial series also explored an extra buffer, alternative worker placement, profile-guided builds, shader changes and different scheduling policies. Individual faster drives did not establish a repeatable improvement at the same image quality. A comparison with stock VODKA 0.7.5 had different traffic and a camera-angle discrepancy, so it cannot establish a general advantage for either build.

## 0.1.8 - Resolution-aware graphics presets

15 December 2026

This was a launcher update. It kept the 0.1.7 core. The four quick presets now set output resolution and scaling mode alongside detail settings.

| Preset | Output | Scaling mode | Draw distance | Street density |
| --- | --- | --- | --- | --- |
| Low | 1920 × 1080 | Performance | 40% | 25% |
| Medium | 2560 × 1440 | Balanced | 60% | 50% |
| High | 2560 × 1440 | Quality | 80% | 75% |
| Ultra | 3840 × 2160 | Quality | 100% | 100% |

- Preserved the chosen upscaler, frame generator, multiplier, frame cap and camera settings. Ultra reproduced the reference configuration, including medium local shadows and mirrors.
- Extended the controls to trees, particles, decals, grass and particle shadows, volumetric lighting and water tessellation. Applying a preset clears three manual distance overrides so the main distance control can take effect.
- Added resolution and scaling mode to Undo and to detection of a custom mix. Hardware recommendations require an explicit choice.

A separate core prototype tested finer-grained material locks, lower instrumentation overhead and selective waits for depth textures. The sampled requests did not qualify for the shorter wait. That prototype stayed outside 0.1.8.

## Research between 0.1.8 and the release candidate

The GPU numbers below identify experiments. They use a separate numbering scheme from the RASSOL versions. For example, GPU-016 was built after RASSOL 0.1.8.

| Work | What was learned or retained |
| --- | --- |
| GPU-001, GPU-004, GPU-005 and GPU-008 | Compared frame generation modes, examined the cost of Ray Reconstruction and frame generation inputs, traced ray tracing geometry updates and reviewed memory pressure. These investigations supplied controls for later trials. |
| GPU-006 series | Explored compiler settings, lighting shaders, descriptor reuse, mesh index writes, integer operations and address calculations. Several changes affected only offline tests or generated code. No shader variant from this series was selected for the release candidate. |
| GPU-010 through GPU-015 | Added optional GPU timing markers and investigated pipeline history, idle intervals, resolution sensitivity, geometry updates and the timing of CPU signals. The GPU-010 instrumentation formed the basis for the next presentation experiment. |
| GPU-016 through GPU-019 | Prototyped a second presentation queue. Follow-up trials examined the age of Ray Reconstruction inputs, mesh command batching and chains of CPU waits. The mesh batching trial took longer on comparable route sections. A drive missing a required turn was excluded from the speed comparison. |
| GPU-020 through GPU-022 | Repeated the queue comparison in both orders, traced the threads sending wake-up signals and sampled GPU work. A marker spanning a shader measures the whole marked interval. These observations did not justify removing synchronization or rewriting an individual atomic operation. |
| GPU-023 through GPU-025 | Separated clean-install defaults, startup checks and frame pacing investigations. An explicit frame cap in a test profile did not change the first-run defaults. |

### Why the separate presentation queue stayed experimental

GPU-020 used the same GPU-016 executable with the ordinary queue (A) and a second Direct3D 12 queue for presentation (B). Four complete pairs were compared on the driving section. The test system used a Ryzen 9 9950X3D and an RTX 5080 with 4K output, DLSS Quality, hardware ray tracing, Ray Reconstruction, Reflex and DLSS Frame Generation at 3×.

| Driving section | Ordinary queue A | Experimental queue B |
| --- | ---: | ---: |
| Base FPS, pooled over four runs per mode | 28.43 | 29.60 |
| Average share of frame intervals at or below 33.33 ms | 41.19% | 49.77% |
| Average 1% low, base FPS | 17.64 | 20.23 |

One incomplete drive required a repeat of its entire pair. The results include a 928 ms frame during pipeline creation in the first ordinary-queue run. That stall pulled down the 1% low for A.

B reduced mean base frame time by 1.39 ms across the pairs. The 95th percentile of the interval from CPU frame start to the display event also rose in every pair, by 1.71 ms on average. This metric does not measure physical input-to-screen latency. The prototype also had unresolved issues with resizing, switching modes and recovering from presentation errors.

**The 29.60 figure belongs to the experimental queue.** Fewer than half of its frame intervals met the 33.33 ms budget on average. The test did not demonstrate sustained 30 base FPS. The Windows release candidate uses the ordinary queue. Its packaged build was outside this comparison.

## 0.1.9-rc.1 - Portable Windows candidate

15 December 2026

- Changed the Windows build target from the development machine's Zen 5 configuration to a generic x86-64 CPU target. The launcher and core use a common release identifier. The portable layout keeps the core, settings, saves and cache with RASSOL and lets the user select the game directory separately.
- Isolated normal launcher commands from inherited benchmark controls, scripted input and the experimental presentation queue. The source retains research code behind explicit controls. Standard Play uses the ordinary presentation path.
- Checked clean-install defaults against the corresponding VODKA 0.7.5 settings. A new profile starts with Series S, automatic output resolution, hardware ray tracing and automatic upscaler selection in Performance mode. Sharpening starts at 0.2. Reflex is on. Ray Reconstruction and frame generation are off. Ultra remains an explicit choice.
- Added a confirmation dialog before the launcher forcibly stops an active game. Cancel has initial focus. Repeated clicks cannot open duplicate prompts. Cancelling shader preparation or a profile task still works immediately.

**Exit behavior.** Save in the game and close the game window for a normal exit. Confirming a forced stop in the launcher can discard unsaved progress. The normal exit path can also reach the one-second suspension deadline. A separate wait then gives previously accepted asynchronous save operations up to three seconds to finish. The isolated test saves remained structurally readable. Whether progress initiated in the last second always survives a restart remains unverified.

**Scope of startup checks.** Separate tests exercised the ordinary-queue core with Series S automatic settings, DLAA on Series S and X, and Series X configurations using FSR, XeSS, DLSS or the game's TAAU. These checks established that the selected modes reached rendering on the test system. They do not measure performance, certify visual equivalence or verify every generated frame on screen.

## 0.1.9-rc.2 · December 15, 2026

- Moved the core and its optional graphics libraries into the engine folder. A graphics add-on installed for the core no longer sits beside the launcher. Portable runtime selection skips the neighbouring game installation.
- Added separate controls for ViceHook, Kerosene, Our Radio, ReShade and the OneClick add-ons. Components start disabled. Local import checks the supported files against a built-in SHA-256 list. The launcher leaves music, logs, settings and third-party installers in the original installation.
- Added an empty Our Radio library and an action to open it. The launcher guards dependency order and rolls back grouped changes on a rename error.
- Improved the keyboard and mouse controls editor. The saved bindings file stays compatible with the earlier format.
- Added Windows installation and troubleshooting instructions, paired source packaging and an offline package check.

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

## 0.1.9-rc.4 · December 15, 2026

- Added a compact keyboard default for DLSS 5 OneClick. The top-row 6 key and R3 + L1 / RS + LB toggle Neural Rendering. The controller also supports previous profiles using End.
- Assigned the Kerosene menu to F4 on fresh activation. This keeps F7 available for the game camera. Existing profiles are preserved.
- Documented the x64 Visual C++ runtime, WebView2 and the option to defer shader preparation in the setup wizard.
