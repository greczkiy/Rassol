//! Filter only child commands. Never change the launcher process environment.
use std::process::Command;

pub(super) fn portable() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("rassol-portable.txt")))
        .is_none_or(|marker| marker.try_exists().unwrap_or(true))
}

// Keep the launcher's documented Play defaults and explicit tuning overrides.
// The contract tests compare this set against all existing RASSOL defaults.
fn ordinary_override(name: &str) -> bool {
    matches!(name,
        "RASSOL_DSP_PAIR" | "RASSOL_BUNDLE_HASH" | "RASSOL_RT_SIZES"
        | "RASSOL_RECENT_SHAPES" | "RASSOL_PIECE_TREE" | "RASSOL_DIRECT_BURST"
        | "RASSOL_QUICK_BURST" | "RASSOL_DIRECT_GROUP" | "RASSOL_PACKED_NAMES"
        | "RASSOL_MIP_PARALLEL" | "RASSOL_THIN_PACKETS" | "RASSOL_RT_SCRATCH"
        | "RASSOL_DEPTH_PAIRS" | "RASSOL_XMA_SIMD" | "RASSOL_DETILE_POOL"
        | "RASSOL_TEXEVENT_POOL")
}

const NEVER: &[&str] = &[
    "RASSOL_BENCH_DIR", "RASSOL_DISPLAY_LANE", "LARP_INPUT_SCRIPT",
    "LARP_INPUT_SCRIPT_2", "LARP_RASSOL_G32_BENCH",
];

const PRIVATE: &[&str] = &[
    "LARP_LOG_FILE", "LARP_REPLAY_CAPTURE", "LARP_TABLE_REPLAY_CAPTURE",
    "LARP_EMIT_DUMP", "LARP_SHADER_SAVE", "LARP_RR_PROBE_DIR", "LARP_RR_PROBE",
    "LARP_AUDIT_DIR", "LARP_AUDIT_OUT", "LARP_AFTERMATH_PATH", "LARP_LATEWARP_PATH",
    "LARP_SDL_PATH", "LARP_ALIAS_POOL_DUMP", "LARP_DUMP_TARGETS",
];

fn blocked(upper: &str, packaged: bool) -> bool {
    NEVER.contains(&upper) || (packaged && (
        (upper.starts_with("RASSOL_") && !ordinary_override(upper))
        || PRIVATE.contains(&upper)
        || upper.starts_with("LARP_TEST_")
        || upper == "LARP_CAPTURE" || upper.starts_with("LARP_CAPTURE_")
        || upper == "LARP_RECORD" || upper.starts_with("LARP_RECORD_")
    ))
}

// Covers the early returns of build() and the separate NVIDIA helper commands.
pub(super) fn inherited(child: &mut Command) {
    let packaged = portable();
    for (key, _) in std::env::vars_os() {
        let upper = key.to_string_lossy().to_ascii_uppercase();
        if blocked(&upper, packaged)
            || (packaged && crate::process::is_managed_larp_env(&upper))
        {
            child.env_remove(key);
        }
    }
}

// Recheck at the common Windows spawn boundary. Preserve configured launch
// paths and the parent's ordinary overrides. Remove even absent trial keys
// explicitly so they cannot appear through late process-wide inheritance.
pub(crate) fn seal_normal_launch(child: &mut Command) {
    let packaged = portable();
    let remove: Vec<_> = child.get_envs()
        .filter(|(k, v)| v.is_some() && blocked(&k.to_string_lossy().to_ascii_uppercase(), packaged))
        .map(|(k, _)| k.to_owned())
        .collect();
    for key in remove { child.env_remove(key); }
    for (key, _) in std::env::vars_os() {
        if blocked(&key.to_string_lossy().to_ascii_uppercase(), packaged) {
            child.env_remove(key);
        }
    }
    for &key in NEVER { child.env_remove(key); }
    if packaged {
        for &key in PRIVATE { child.env_remove(key); }
    }
}
