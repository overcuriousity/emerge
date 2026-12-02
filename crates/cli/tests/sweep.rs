//! Stage 3, Task 13: `colony sweep`, run as the built binary on the frozen fixture files.
use std::process::{Command, Output};

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../core/tests/fixtures");
const THRESHOLDS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/thresholds.toml");

fn sweep(extra: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_colony"))
        .args(["sweep", "--days", "20", "--thresholds", THRESHOLDS])
        .args(["--settings", &format!("{FIXTURES}/settings.toml"), "--catalogue", &format!("{FIXTURES}/catalogue.toml"), "--scenario", &format!("{FIXTURES}/scenario.toml")])
        .args(extra)
        .output()
        .unwrap()
}

fn lines(out: &Output) -> Vec<serde_json::Value> {
    String::from_utf8_lossy(&out.stdout).lines().map(|l| serde_json::from_str(l).unwrap()).collect()
}

#[test]
fn a_sweep_writes_one_line_per_run_in_order() {
    let out = sweep(&["--seeds", "1-3", "--set", "attack_hit_chance=0.5,0.9"]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let runs = lines(&out);
    assert_eq!(runs.len(), 6);
    assert_eq!(runs.iter().map(|r| r["seed"].as_u64().unwrap()).collect::<Vec<_>>(), [1, 2, 3, 1, 2, 3]);
    assert_eq!(runs.iter().map(|r| r["set"]["attack_hit_chance"].as_str().unwrap().to_string()).collect::<Vec<_>>(), ["0.5", "0.5", "0.5", "0.9", "0.9", "0.9"]);
    for r in &runs {
        assert!(r["error"].is_null() && r["hash"].is_string() && r["report"]["verdict"]["population"].is_boolean() && r["seconds"].is_number(), "{r}");
    }
    // The table: one row per combination, with how many seeds said yes.
    let table = String::from_utf8_lossy(&out.stderr);
    assert!(table.contains("attack_hit_chance=0.5 | 3 | 0 |") && table.contains("attack_hit_chance=0.9 | 3 | 0 |"), "{table}");
}

#[test]
fn the_result_does_not_depend_on_the_number_of_jobs() {
    let strip = |out: &Output| -> Vec<serde_json::Value> {
        lines(out)
            .into_iter()
            .map(|mut r| {
                r["seconds"] = serde_json::Value::Null;
                r
            })
            .collect()
    };
    let one = sweep(&["--seeds", "1-4", "--jobs", "1"]);
    let four = sweep(&["--seeds", "1-4", "--jobs", "4"]);
    assert!(one.status.success() && four.status.success());
    assert_eq!(strip(&one), strip(&four));
    assert_eq!(strip(&one).len(), 4);
}

#[test]
fn a_bad_setting_fails_its_runs_only() {
    let out = sweep(&["--seeds", "1-3", "--set", "attack_hit_chance=-1,0.5"]);
    assert!(out.status.success(), "a sweep that ran to its end succeeded, whatever it found");
    let runs = lines(&out);
    assert_eq!(runs.len(), 6);
    for r in &runs[..3] {
        assert!(r["error"].is_string() && r["report"].is_null() && r["hash"].is_null() && r["seconds"].is_null(), "{r}");
    }
    for r in &runs[3..] {
        assert!(r["error"].is_null() && r["report"].is_object(), "{r}");
    }
    assert!(String::from_utf8_lossy(&out.stderr).contains("attack_hit_chance=-1 | 3 | 3 |"));
}

#[test]
fn an_unknown_setting_is_refused_before_any_run() {
    let out = sweep(&["--seeds", "1-3", "--set", "no_such_key=1,2"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("no_such_key"));
    assert!(out.stdout.is_empty());
    assert!(!sweep(&["--seeds", "3-1"]).status.success());
}
