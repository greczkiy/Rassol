use super::*;
use crate::tests_contract::isolated;
use serde_json::{json, to_value};
use std::collections::BTreeMap;

fn fixture(root: &Path) -> Config {
    let game = root.join("game $ 雪");
    fs::create_dir_all(&game).unwrap();
    fs::create_dir_all(root.join("shader-replace")).unwrap();
    fs::write(game.join(GAME_EXE), "").unwrap();
    fs::write(root.join("vodka.exe"), "").unwrap();
    Config {
        paths: config::Paths {
            larp_exe: root.join("vodka.exe"),
            game_dir: game,
            cache_dir: root.join("warm cache"),
            data_dir: root.join("profile"),
            ..Default::default()
        },
        ..Default::default()
    }
}

// Expand only the expected paths. Keep the actual argv and env byte-for-byte,
// including Windows separators, spaces and the spelling of the supplied root.
fn expand(root: &Path, value: &str) -> String {
    match value.strip_prefix("@/") {
        Some(path) => root
            .join(path.replace('/', std::path::MAIN_SEPARATOR_STR))
            .into_os_string()
            .into_string()
            .unwrap(),
        None => value.to_owned(),
    }
}

type Env = BTreeMap<&'static str, &'static str>;

fn basic() -> Env {
    Env::from([
        ("LARP_LOG", "info"),
        ("NO_COLOR", "1"),
        ("LARP_CACHE_DIR", "@/warm cache"),
        ("LARP_DATA_DIR", "@/profile"),
        ("LARP_GAME_DIR", "@/game $ 雪"),
        ("LARP_SHADER_REPLACE", "@/shader-replace"),
    ])
}

fn shared() -> Env {
    let mut env = basic();
    env.extend([
        ("LARP_DLSS_PATH", "@/dlss"),
        ("LARP_FSR_PATH", "@/fsr"),
        ("LARP_RT", "hardware"),
        ("LARP_ULTRAWIDE", "0"),
        ("LARP_XESS_PATH", "@/xess"),
    ]);
    env
}

const PLAY_PERF_DEFAULTS: &[(&str, &str)] = &[
    ("LARP_WAIT_PIPELINES", "1"),
    ("LARP_QUAD_VARIANT_WAIT", "1"),
    ("LARP_WARM_SIBLINGS", "1"),
    ("LARP_CUT_PSO_PRELOAD", "1"),
    ("RASSOL_DSP_PAIR", "1"),
    ("RASSOL_BUNDLE_HASH", "1"),
    ("RASSOL_RT_SIZES", "1"),
    ("RASSOL_RECENT_SHAPES", "1"),
    ("RASSOL_PIECE_TREE", "auto"),
    ("LARP_HEAP_DIRECT", "1"),
    ("RASSOL_DIRECT_BURST", "1"),
    ("RASSOL_QUICK_BURST", "1"),
    ("RASSOL_DIRECT_GROUP", "1"),
    ("RASSOL_PACKED_NAMES", "1"),
    ("RASSOL_MIP_PARALLEL", "1"),
    ("RASSOL_THIN_PACKETS", "1"),
    ("RASSOL_RT_SCRATCH", "1"),
    ("RASSOL_DEPTH_PAIRS", "1"),
    ("RASSOL_XMA_SIMD", "1"),
    ("RASSOL_DETILE_POOL", "1"),
    ("RASSOL_TEXEVENT_POOL", "1"),
];

fn play() -> Env {
    let mut env = shared();
    env.extend(PLAY_PERF_DEFAULTS.iter().copied());
    env.extend([
        ("LARP_DS_TRIGGER_STRENGTH", "strong"),
        ("LARP_LAZY_PIPELINES", "0"),
        ("LARP_MNK_BINDINGS", "@/game $ 雪/bindings.ini"),
        ("LARP_OVERLAY_THEME", "ember"),
        ("LARP_PERF_OVERLAY", "0"),
    ]);
    env
}

fn assert_command(child: &Command, root: &Path, args: &[&str], env: Env) {
    assert_eq!(child.get_program(), root.join("vodka.exe").as_os_str());
    assert_eq!(child.get_current_dir(), Some(root));
    assert_eq!(
        child
            .get_args()
            .map(|v| v.to_str().unwrap())
            .collect::<Vec<_>>(),
        args.iter().map(|s| expand(root, s)).collect::<Vec<_>>()
    );
    let actual: BTreeMap<_, _> = child
        .get_envs()
        .filter_map(|(key, value)| {
            Some((key.to_str().unwrap(), value?.to_str().unwrap().to_owned()))
        })
        .collect();
    let expected = env
        .into_iter()
        .map(|(key, value)| (key, expand(root, value)))
        .collect();
    assert_eq!(actual, expected, "{args:?}");
}

fn action(config: &Config, root: &Path, kind: Kind, translate: bool) -> Command {
    config.validate().unwrap();
    let mut child = prepare_command_for_adapter(config, root, kind, None).unwrap();
    append_action_args(&mut child, config, kind, translate);
    child
}

#[test]
fn rassol_auto_threads_do_not_override_the_runtime() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let mut config = fixture(root);
    for workers in [0, 5, 6, 7, 8] {
        config.launch.subrender_workers = workers;
        let child = action(&config, root, Kind::Play, false);
        let value = child.get_envs()
            .find(|(k, _)| *k == "LARP_SUBRENDER_WORKERS")
            .and_then(|(_, v)| v)
            .map(|v| v.to_string_lossy().into_owned());
        assert_eq!(value, (workers != 0).then(|| workers.to_string()));
    }
}

#[test]
fn play_performance_respects_custom_values_and_stays_out_of_other_actions() {
    isolated(
        |child, _| {
            for &(key, _) in PLAY_PERF_DEFAULTS {
                child.env(key, "0");
            }
        },
        |root| {
            let config = fixture(root);
            for kind in [Kind::Play, Kind::Profile, Kind::Shaders] {
                let cmd = prepare_command(&config, root, kind).unwrap();
                for &(key, _) in PLAY_PERF_DEFAULTS {
                    assert_eq!(std::env::var(key).as_deref(), Ok("0"));
                    assert!(!cmd.get_envs().any(|(k, _)| k == key), "{key} must inherit");
                }
            }
        },
    );
}

#[test]
fn default_play_command() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let config = fixture(root);
    assert_eq!(runtime_dir(&config.paths.larp_exe).unwrap(), root);
    let child = action(&config, root, Kind::Play, false);
    assert_command(
        &child,
        root,
        &[
            "run",
            "@/game $ 雪/game_scarlett_master.exe",
            "--execute",
            "--console",
            "series-s",
            "--",
            "-skipToIIS",
        ],
        play(),
    );
    assert!(config.paths.game_dir.join("bindings.ini").is_file());
    assert!(config.paths.cache_dir.join("shaders").is_dir());
}

#[test]
fn configured_play_and_balanced_have_distinct_environment_contracts() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let mut config = fixture(root);
    config.launch = config::LaunchOptions {
        console: "series-x".into(),
        resolution: "2560x1440".into(),
        skip_intro: false,
        stream_budget: Some(3072),
        card_budget: Some(6144),
        kept_mips_mb: Some(512),
        ultimate_edition: true,
        vice_city_pack: true,
        dlss_preset: "K".into(),
        dlss_int8: "m-int8".into(),
        mip_bias: Some(-0.5),
        subrender_workers: 5,
        lazy_pipelines: true,
        prepare_mode: "balanced".into(),
        perf_overlay: true,
        hide_pipeline_banner: true,
        game_language: "pt-BR".into(),
        ultrawide: true,
        disable_native_mods: true,
        allow_tearing: false,
        vsync: true,
        async_compute: false,
        weather_fix: true,
        gpu_crash_diagnostics: true,
        ds_input: PlayStationInput::Sdl,
        ds_triggers: false,
        ds_trigger_strength: "weak".into(),
        ds_lightbar: "amber".into(),
        ds_haptics: false,
        dstorage_cache_gb: Some(0),
        ..Default::default()
    };
    config
        .theme
        .colors
        .insert("accent".into(), "#abcdef".into());
    config.paths.bindings = root.join("custom.ini");
    fs::write(&config.paths.bindings, "").unwrap();
    for (dir, marker) in [
        ("dlss", "nvngx_dlss.dll"),
        ("fsr", "amd_fidelityfx_loader_dx12.dll"),
        ("xess", "libxess_fg.dll"),
        ("dlss-int8", "dlssg_sm86.dll"),
        ("streamline", "sl.interposer.dll"),
        ("mfg", "MFGUnlocker.dll"),
    ] {
        let folder = config.paths.game_dir.join("bin").join(dir);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(marker), "").unwrap();
    }
    // Beside the runner wins over the same marker under game/bin.
    fs::create_dir(root.join("dlss")).unwrap();
    fs::write(root.join("dlss/nvngx_dlss.dll"), "").unwrap();

    let mut expected = shared();
    expected.extend([
        ("LARP_D3D12_DRED", "1"),
        ("LARP_DLSS_INT8", "m-int8"),
        ("LARP_DLSS_INT8_DIR", "@/game $ 雪/bin/dlss-int8"),
        ("LARP_DS_SDL", "1"),
        ("LARP_DUALSENSE", "auto"),
        ("LARP_FSR_PATH", "@/game $ 雪/bin/fsr"),
        ("LARP_MFG_UNLOCKER", "@/game $ 雪/bin/mfg/MFGUnlocker.dll"),
        ("LARP_MIP_BIAS", "-0.5"),
        ("LARP_NO_MODS", "1"),
        ("LARP_RESOLUTION", "2560x1440"),
        ("LARP_STREAMLINE_DIR", "@/game $ 雪/bin/streamline"),
        ("LARP_ULTRAWIDE", "1"),
        ("LARP_XESS_PATH", "@/game $ 雪/bin/xess"),
    ]);
    assert_command(
        &action(&config, root, Kind::Shaders, false),
        root,
        &[
            "prepare-shaders",
            "@/game $ 雪",
            "--prepare-mode",
            "balanced",
        ],
        expected.clone(),
    );
    assert!(!root.join(MFG_UI_INI).exists());

    expected.extend(PLAY_PERF_DEFAULTS.iter().copied());
    expected.extend([
        ("LARP_ASYNC_COMPUTE", "0"),
        ("LARP_DLSS_PRESET", "K"),
        ("LARP_DSTORAGE_CACHE_GB", "0"),
        ("LARP_DS_HAPTICS", "0"),
        ("LARP_DS_LIGHTBAR", "amber"),
        ("LARP_DS_TRIGGERS", "0"),
        ("LARP_DS_TRIGGER_STRENGTH", "weak"),
        ("LARP_GAME_LANGUAGE", "pt-BR"),
        ("LARP_HIDE_PIPELINE_BANNER", "1"),
        ("LARP_KEPT_MIPS_MB", "512"),
        ("LARP_LAZY_PIPELINES", "1"),
        ("LARP_MNK_BINDINGS", "@/custom.ini"),
        ("LARP_NO_TEARING", "1"),
        ("LARP_OVERLAY_THEME", "ember;accent=#abcdef"),
        ("LARP_OWNED", "9PN4LLBR8RCH,9PLVSSH8849X"),
        ("LARP_PERF_OVERLAY", "1"),
        ("LARP_SUBRENDER_WORKERS", "5"),
        ("LARP_VSYNC", "1"),
        ("LARP_WEATHER_FIX", "1"),
    ]);
    assert_command(
        &action(&config, root, Kind::Play, false),
        root,
        &[
            "run",
            "@/game $ 雪/game_scarlett_master.exe",
            "--execute",
            "--console",
            "series-x",
            "--stream-budget",
            "3072",
            "--card-budget",
            "6144",
            "--",
        ],
        expected,
    );
    assert!(root.join(MFG_UI_INI).is_file());
}

#[test]
fn prepare_and_legacy_translate_argv_and_environment() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let mut config = fixture(root);
    for (mode, translate, args, env) in [
        (
            "full",
            false,
            &["prepare-shaders", "@/game $ 雪", "--pipelines"][..],
            basic(),
        ),
        ("fast", false, &["prepare-shaders", "@/game $ 雪"], basic()),
        (
            "balanced",
            false,
            &[
                "prepare-shaders",
                "@/game $ 雪",
                "--prepare-mode",
                "balanced",
            ],
            shared(),
        ),
        (
            "full",
            true,
            &["translate", "@/game $ 雪", "--pipelines"],
            basic(),
        ),
        ("fast", true, &["translate", "@/game $ 雪"], basic()),
    ] {
        config.launch.prepare_mode = mode.into();
        assert_command(
            &action(&config, root, Kind::Shaders, translate),
            root,
            args,
            env,
        );
    }
    config.launch.prepare_mode = "balanced".into();
    let mut warp =
        prepare_command_for_adapter(&config, root, Kind::Shaders, Some("1".as_ref())).unwrap();
    append_action_args(&mut warp, &config, Kind::Shaders, false);
    assert_command(
        &warp,
        root,
        &[
            "prepare-shaders",
            "@/game $ 雪",
            "--prepare-mode",
            "balanced",
        ],
        basic(),
    );
    assert!(!config.paths.data_dir.exists());
    assert!(!config.paths.game_dir.join("bindings.ini").exists());
    assert!(config.paths.cache_dir.join("shaders").is_dir());
}

#[test]
fn preparation_can_omit_a_relative_profile_but_play_requires_absolute_data() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let mut config = fixture(root);
    config.paths.data_dir = "relative".into();
    assert!(prepare_command(&config, root, Kind::Play).is_err());
    for mode in ["fast", "full", "balanced"] {
        config.launch.prepare_mode = mode.into();
        let child = action(&config, root, Kind::Shaders, false);
        assert!(
            !child
                .get_envs()
                .any(|(key, value)| key == "LARP_DATA_DIR" && value.is_some())
        );
    }
    config.paths.data_dir = root.join("profile");
    config.paths.cache_dir = "relative".into();
    for kind in [Kind::Play, Kind::Shaders] {
        assert!(prepare_command(&config, root, kind).is_err());
    }
}

#[test]
#[cfg(windows)]
fn only_an_unsupported_failed_preparation_can_fall_back_and_never_balanced() {
    use std::os::windows::process::ExitStatusExt;

    let runner = Runner::default();
    let decide = |kind, mode, code, line| {
        let report = RunReport {
            exit: ExitStatus::from_raw(code),
            pid: 0,
            started: 0,
            unknown_prepare: unsupported_preparation(line),
            compatibility_mode: false,
            diagnostics: Diagnostics::default(),
        };
        runner.should_translate(kind, &report, mode)
    };
    let unknown = "error: unrecognized subcommand 'prepare-shaders'";
    for mode in ["fast", "full"] {
        assert!(decide(Kind::Shaders, mode, 1, unknown).unwrap());
    }
    for kind in [Kind::Play, Kind::Profile] {
        assert!(!decide(kind, "full", 1, unknown).unwrap());
    }
    assert!(!decide(Kind::Shaders, "full", 0, unknown).unwrap());
    assert!(!decide(Kind::Shaders, "full", 1, "cannot open cache").unwrap());
    let unsupported = "error: unexpected argument '--prepare-mode'";
    assert_eq!(
        decide(Kind::Shaders, "balanced", 1, unsupported)
            .unwrap_err()
            .to_string(),
        "Balanced requires a newer VODKA core. Update or choose Fast or Full."
    );
    runner.active.lock().unwrap().cancelled = true;
    for mode in ["fast", "full", "balanced"] {
        assert!(!decide(Kind::Shaders, mode, 1, unknown).unwrap());
    }
}

#[test]
fn launch_and_setup_resolve_the_same_shader_pack() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let mut config = fixture(root);
    let check = |cfg: &Config, expected: &Path| {
        assert_eq!(
            crate::pcsetup::resolve_shader_replace_dir(cfg, root).as_deref(),
            Some(expected)
        );
        for kind in [Kind::Play, Kind::Shaders] {
            let cmd = action(cfg, root, kind, false);
            let pack = cmd
                .get_envs()
                .find(|(key, _)| *key == "LARP_SHADER_REPLACE")
                .unwrap()
                .1;
            assert_eq!(pack, Some(expected.as_os_str()));
        }
    };
    let bundled = root.join("shader-replace");
    check(&config, &bundled);
    config.paths.shader_replace = root.join("custom");
    assert!(crate::pcsetup::resolve_shader_replace_dir(&config, root).is_none());
    for kind in [Kind::Play, Kind::Shaders] {
        assert!(prepare_command(&config, root, kind).is_err());
    }
    fs::create_dir(&config.paths.shader_replace).unwrap();
    check(&config, &config.paths.shader_replace);
    config.paths.shader_replace.clear();
    fs::remove_dir(bundled).unwrap();
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shaders/replace");
    check(&config, &source);
}

#[test]
fn explicit_profile_and_play_probe_have_different_guards_and_environments() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let mut config = fixture(root);
    config.launch.dlss_preset = "K".into();
    config.launch.dlss_int8 = "m-int8".into();
    for vendor in [None, Some(0x1002), Some(0x8086)] {
        assert!(configure_for_vendor(&mut config.clone(), Kind::Profile, vendor).is_err());
        for kind in [Kind::Play, Kind::Shaders] {
            let mut effective = config.clone();
            assert!(!configure_for_vendor(&mut effective, kind, vendor).unwrap());
            assert!(!effective.launch.use_mfg_unlocker);
            assert_eq!(effective.launch.dlss_preset, "default");
            assert_eq!(effective.launch.dlss_int8, "off");
        }
    }
    for kind in [Kind::Play, Kind::Shaders, Kind::Profile] {
        let mut effective = config.clone();
        assert!(configure_for_vendor(&mut effective, kind, Some(0x10de)).unwrap());
        assert_eq!(effective, config);
    }
    config.paths.game_dir.clear();
    assert_command(
        &action(&config, root, Kind::Profile, false),
        root,
        &["nvprofile"],
        Env::from([("LARP_LOG", "info"), ("NO_COLOR", "1")]),
    );
    assert!(!config.paths.cache_dir.exists());
    let exe = &config.paths.larp_exe;
    for name in [None, Some("GeForce RTX"), Some("AMD Radeon")] {
        assert!(nvprofile_probe(name, exe, root).is_none());
    }
    let probe = nvprofile_probe(Some("nViDiA GeForce"), exe, root).unwrap();
    assert_command(&probe, root, &["nvprofile"], Env::new());
    assert_eq!(probe.get_envs().count(), 0);
    assert!(nvprofile_probe(Some("NVIDIA"), &root.join("missing.exe"), root).is_none());
}

// Independent snapshot, including launch settings supplied by the shared title schema.
const MANAGED: &str = "
    LOG GAME_DIR CACHE_DIR SHADER_REPLACE DATA_DIR DLSS_PATH FSR_PATH XESS_PATH
    STREAMLINE_DIR MNK_BINDINGS OVERLAY_THEME XESS_FG MFG_UNLOCKER DLSS_PRESET
    DLSS_INT8 DLSS_INT8_DIR OWNED RT SUBRENDER_WORKERS LAZY_PIPELINES PERF_OVERLAY
    HIDE_PIPELINE_BANNER GAME_LANGUAGE ULTRAWIDE MODS_DIR NO_TEARING VSYNC ASYNC_COMPUTE
    WEATHER_FIX DS_TRIGGERS DS_HAPTICS DS_TRIGGER_STRENGTH DS_LIGHTBAR MIP_BIAS
    KEPT_MIPS_MB DSTORAGE_CACHE_GB RESOLUTION DISPLAY_MODE HDR FRAME_RATE UPSCALER
    UPSCALER_SCALE SHARPENING SHARPENER RR FRAME_GENERATION FRAME_GENERATOR REFLEX
    TEXTURE_DETAIL DEPTH_OF_FIELD FIRST_PERSON VIGNETTE AIM_VIGNETTE DARK_EDGES
    HEAT_HAZE DRAW_SCALE CROWD_DENSITY TRAFFIC_DENSITY PANEL_SCALE";

#[test]
fn every_action_removes_stale_managed_values_and_inherits_user_overrides() {
    isolated(
        |child, _| {
            // Seed the actual declarations so additions also differ from the golden map.
            for key in MANAGED_LARP_ENV_KEYS
                .iter()
                .copied()
                .chain(SETTINGS.iter().filter_map(|def| def.env))
            {
                child.env(key, "stale");
            }
            child.env("larp_hdr", "mixed case");
            for key in [
                "PIPELINE_WORKERS",
                "RT_FAST_TRACE",
                "NO_MODS",
                "WARP",
                "D3D12_DRED",
                "DUALSENSE",
                "DS_SDL",
                "MOUSE_RAW_THREAD",
                "FUTURE_OVERRIDE",
            ] {
                child.env(format!("LARP_{key}"), "override");
            }
        },
        |root| {
            let mut config = fixture(root);
            for (kind, mode, translate, set) in [
                (Kind::Play, "full", false, play()),
                (Kind::Shaders, "full", false, basic()),
                (Kind::Shaders, "fast", false, basic()),
                (Kind::Shaders, "balanced", false, shared()),
                (Kind::Shaders, "full", true, basic()),
                (Kind::Shaders, "fast", true, basic()),
                (
                    Kind::Profile,
                    "full",
                    false,
                    Env::from([("LARP_LOG", "info"), ("NO_COLOR", "1")]),
                ),
            ] {
                config.launch.prepare_mode = mode.into();
                let mut expected: BTreeMap<_, _> = MANAGED
                    .split_whitespace()
                    .map(|key| (format!("LARP_{key}"), None))
                    .collect();
                expected.extend(
                    set.into_iter()
                        .map(|(key, value)| (key.to_owned(), Some(expand(root, value)))),
                );
                let mut child = prepare_command(&config, root, kind).unwrap();
                append_action_args(&mut child, &config, kind, translate);
                // Missing entries inherit, explicit None removes. Comparing both
                // catches accidental clearing of diagnostics even on Profile.
                let actual: BTreeMap<_, _> = child
                    .get_envs()
                    .map(|(key, value)| {
                        (
                            key.to_str().unwrap().to_ascii_uppercase(),
                            value.map(|v| v.to_str().unwrap().to_owned()),
                        )
                    })
                    .collect();
                assert_eq!(actual, expected, "{kind:?} {mode} translate={translate}");
            }
        },
    );
}

#[test]
fn process_status_and_batched_log_payloads() {
    let mut status = Status {
        kind: Kind::Shaders,
        active: true,
        message: "Preparing".into(),
        done: Some(1),
        total: Some(4),
        failed: false,
        cancelled: false,
        startup_error: None,
        crash: None,
    };
    assert_eq!(
        to_value(&status).unwrap(),
        json!({
            "kind": "shaders", "active": true, "message": "Preparing", "done": 1, "total": 4,
            "failed": false, "cancelled": false, "startupError": null, "crash": null
        })
    );
    status.kind = Kind::Play;
    status.active = false;
    status.message = "Failed".into();
    status.done = None;
    status.total = None;
    status.failed = true;
    for (error, wire) in [
        (StartupError::Agility, json!("agility")),
        (StartupError::EnhancedBarriers, json!("enhancedBarriers")),
        (StartupError::GameBuild, json!("gameBuild")),
        (
            StartupError::D3d12(0x80004005),
            json!({"d3d12": 2147500037_u32}),
        ),
    ] {
        status.startup_error = Some(error);
        assert_eq!(
            to_value(&status).unwrap(),
            json!({
                "kind": "play", "active": false, "message": "Failed", "done": null, "total": null,
                "failed": true, "cancelled": false, "startupError": wire, "crash": null
            })
        );
    }
    assert_eq!(to_value(Kind::Profile).unwrap(), "profile");
    let lines = [
        Line {
            source: "launcher",
            text: "Starting".into(),
        },
        Line {
            source: "stdout",
            text: "1/2".into(),
        },
        Line {
            source: "stderr",
            text: "warning".into(),
        },
    ];
    assert_eq!(
        to_value(&lines[..]).unwrap(),
        json!([
            {"source": "launcher", "text": "Starting"},
            {"source": "stdout", "text": "1/2"},
            {"source": "stderr", "text": "warning"}
        ])
    );
}


// Extra Windows checks for the packaged launcher. No renderer or helper is started.
mod normal_mode {
    use super::*;

    fn removed(cmd: &Command, key: &str) {
        let value = cmd.get_envs()
            .find(|(k, _)| k.to_string_lossy().eq_ignore_ascii_case(key))
            .map(|(_, v)| v);
        assert!(matches!(value, Some(None)), "{key} is inherited or set");
    }

    fn known_value(cmd: &Command, key: &str, expected: &std::ffi::OsStr) {
        let value = cmd.get_envs()
            .find(|(k, _)| k.to_string_lossy().eq_ignore_ascii_case(key))
            .and_then(|(_, v)| v);
        assert_eq!(value, Some(expected), "configured {key}");
    }

    const FILTER: &[&str] = &[
        "rAsSoL_BeNcH_DiR", "rassol_display_lane", "RaSsOl_AuDiT_DiR",
        "RASSOL_GPU_SPARSE", "RASSOL_G32_BLAKE3", "RASSOL_SL_GUIDES_RESIDENT",
        "RASSOL_SL_HUDLESS_RESIDENT", "RASSOL_NOT_YET_KNOWN",
        "RASSOL_TEST_ROOT", "RASSOL_TEST_OUTPUT",
        "LARP_INPUT_SCRIPT", "larp_input_script_2", "LARP_RASSOL_G32_BENCH",
        "LARP_LOG_FILE", "LARP_REPLAY_CAPTURE", "LARP_TABLE_REPLAY_CAPTURE",
        "LARP_EMIT_DUMP", "LARP_SHADER_SAVE", "LARP_RR_PROBE_DIR",
        "LARP_AUDIT_DIR", "LARP_AUDIT_OUT", "LARP_AFTERMATH_PATH",
        "LARP_LATEWARP_PATH", "LARP_SDL_PATH", "LARP_CAPTURE", "LARP_RECORD",
    ];

    fn packaged(root: &Path) -> Config {
        let mut cfg = fixture(root);
        fs::write(root.join("install/rassol-portable.txt"), b"").unwrap();
        assert!(crate::platform::rassol_portable_for_launch());
        cfg.paths.larp_exe = root.join("RassolCore.exe");
        fs::write(&cfg.paths.larp_exe, b"").unwrap();
        cfg
    }

    #[test]
    fn filter_dirty_parent_and_keep_launch_paths() {
        isolated(
            |child, root| {
                for &k in FILTER {
                    // This is a sentinel, never a valid display trial request.
                    child.env(k, "synthetic-only");
                }
                for key in ["LARP_DATA_DIR", "LARP_CACHE_DIR", "LARP_MNK_BINDINGS",
                            "LARP_GAME_DIR", "LARP_SHADER_REPLACE", "LARP_MODS_DIR"] {
                    child.env(key, root.join("outside"));
                }
                for &(key, _) in PLAY_PERF_DEFAULTS { child.env(key, "0"); }
                child.env("LARP_D3D12_DRED", "custom");
            },
            |root| {
                let mut cfg = packaged(root);
                fs::create_dir(root.join("outside")).unwrap();
                assert!(crate::mods::extra_dir(&cfg).unwrap().is_none());
                for &key in FILTER { assert!(std::env::var_os(key).is_some()); }
                for (kind, mode, translate) in [
                    (Kind::Play, "full", false), (Kind::Profile, "full", false),
                    (Kind::Shaders, "fast", false), (Kind::Shaders, "full", false),
                    (Kind::Shaders, "balanced", false), (Kind::Shaders, "full", true),
                ] {
                    cfg.launch.prepare_mode = mode.into();
                    let mut cmd = action(&cfg, root, kind, translate);
                    for &key in FILTER { removed(&cmd, key); }
                    for &(key, _) in PLAY_PERF_DEFAULTS {
                        assert!(!cmd.get_envs().any(|(k, _)| k == key), "override {key}");
                    }
                    assert!(!cmd.get_envs().any(|(k, _)| k == "LARP_D3D12_DRED"));
                    cmd.env("RASSOL_ADDED_LATE", "synthetic-only");
                    cmd.env("LARP_INPUT_SCRIPT", "synthetic-only");
                    crate::platform::seal_normal_launch(&mut cmd);
                    for &key in FILTER { removed(&cmd, key); }
                    removed(&cmd, "RASSOL_ADDED_LATE");
                    removed(&cmd, "LARP_MODS_DIR");
                    if kind == Kind::Play {
                        known_value(&cmd, "LARP_DATA_DIR", cfg.paths.data_dir.as_os_str());
                        known_value(&cmd, "LARP_CACHE_DIR", cfg.paths.cache_dir.as_os_str());
                        known_value(&cmd, "LARP_GAME_DIR", cfg.paths.game_dir.as_os_str());
                        known_value(&cmd, "LARP_SHADER_REPLACE", root.join("shader-replace").as_os_str());
                    }
                }
                let probe = nvprofile_probe(Some("NVIDIA"), &cfg.paths.larp_exe, root).unwrap();
                for &key in FILTER { removed(&probe, key); }
                removed(&probe, "LARP_MODS_DIR");
                for &key in FILTER { assert!(std::env::var_os(key).is_some()); }
            },
        );
    }

    #[test]
    fn empty_bench_and_default_play_performance() {
        isolated(
            |child, _| {
                for (key, _) in std::env::vars_os() {
                    if key.to_string_lossy().to_ascii_uppercase().starts_with("RASSOL_") {
                        child.env_remove(key);
                    }
                }
                child.env("RASSOL_BENCH_DIR", "");
            },
            |root| {
                let cfg = packaged(root);
                let mut cmd = action(&cfg, root, Kind::Play, false);
                assert!(std::env::var_os("RASSOL_BENCH_DIR").is_some_and(|s| s.is_empty()));
                removed(&cmd, "RASSOL_BENCH_DIR");
                crate::platform::seal_normal_launch(&mut cmd);
                removed(&cmd, "RASSOL_DISPLAY_LANE");
                removed(&cmd, "LARP_INPUT_SCRIPT");
                for &(key, value) in PLAY_PERF_DEFAULTS {
                    known_value(&cmd, key, std::ffi::OsStr::new(value));
                }
            },
        );
    }

    #[test]
    fn explicit_mods_selection_survives_filtering() {
        isolated(
            |child, root| { child.env("LARP_MODS_DIR", root.join("unrelated")); },
            |root| {
                let mut cfg = packaged(root);
                let installed = root.join("separate runner");
                fs::create_dir_all(installed.join("shader-replace")).unwrap();
                cfg.paths.larp_exe = installed.join("RassolCore.exe");
                fs::write(&cfg.paths.larp_exe, b"").unwrap();
                let custom = root.join("selected mods");
                fs::create_dir(&custom).unwrap();
                cfg.paths.mods_dir = custom.clone();
                cfg.launch.disable_native_mods = false;
                assert_eq!(crate::mods::extra_dir(&cfg).unwrap().as_ref(), Some(&custom));
                let mut cmd = action(&cfg, &installed, Kind::Play, false);
                crate::platform::seal_normal_launch(&mut cmd);
                known_value(&cmd, "LARP_MODS_DIR", custom.as_os_str());
            },
        );
    }

    #[test]
    fn unmarked_discovery_still_accepts_custom_mods() {
        isolated(
            |child, root| { child.env("LARP_MODS_DIR", root.join("chosen")); },
            |root| {
                assert!(!crate::platform::rassol_portable_for_launch());
                let mut cfg = fixture(root);
                let custom = root.join("chosen");
                fs::create_dir(&custom).unwrap();
                cfg.paths.larp_exe = root.join("install/vodka.exe");
                fs::write(&cfg.paths.larp_exe, b"").unwrap();
                assert_eq!(crate::mods::extra_dir(&cfg).unwrap().as_ref(), Some(&custom));
            },
        );
    }
}
