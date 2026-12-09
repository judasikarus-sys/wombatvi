//! WOMBATVI.REBRAND: `WOMBATVI_<NAME>` and the legacy `VICTORY_<NAME>` both
//! reach the executable's readers, and the canonical name wins when both are
//! set. Checked through `wombatvi config`, which prints what it resolved.
//! Original WOMBATVI code (AGPL-3.0-or-later).

use std::process::Command;

fn game_dir_line(tag: &str, vars: &[(&str, &str)]) -> String {
    // A folder of its own (no wombatvi.toml or victory.toml in it); no new
    // dependency, so Cargo.lock (part of the translator fingerprint) stays.
    let cwd = std::env::temp_dir().join(format!("wombatvi-env-alias-{}-{tag}", std::process::id()));
    std::fs::create_dir_all(&cwd).unwrap();
    let cache = cwd.join("cache");
    let data = cwd.join("data");
    let mut command = Command::new(env!("CARGO_BIN_EXE_wombatvi"));
    command.arg("config").current_dir(&cwd);
    for name in ["GAME_DIR", "CONFIG", "CACHE_DIR", "DATA_DIR", "TEST_TITLES"] {
        command.env_remove(format!("VICTORY_{name}")).env_remove(format!("WOMBATVI_{name}"));
    }
    command.env("VICTORY_CACHE_DIR", &cache).env("VICTORY_DATA_DIR", &data);
    for (k, v) in vars {
        command.env(k, v);
    }
    let output = command.output().unwrap();
    let _ = std::fs::remove_dir_all(&cwd);
    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    stdout
        .lines()
        .find(|l| l.starts_with("game_dir"))
        .unwrap_or_else(|| panic!("no game_dir line: {stdout}\n{}", String::from_utf8_lossy(&output.stderr)))
        .to_string()
}

#[test]
fn the_legacy_name_alone_is_read() {
    assert!(game_dir_line("legacy", &[("VICTORY_GAME_DIR", "legacy-only")]).contains("legacy-only"));
}

#[test]
fn the_canonical_name_alone_is_read() {
    assert!(game_dir_line("canonical", &[("WOMBATVI_GAME_DIR", "canonical-only")]).contains("canonical-only"));
}

#[test]
fn the_canonical_name_wins_over_the_legacy_one() {
    let line = game_dir_line("both", &[("VICTORY_GAME_DIR", "the-legacy"), ("WOMBATVI_GAME_DIR", "the-canonical")]);
    assert!(line.contains("the-canonical") && !line.contains("the-legacy"), "{line}");
}
