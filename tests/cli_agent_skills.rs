use std::process::{Command, Output, Stdio};

fn run_cli(args: &[&str]) -> Output {
    run_command(Command::new(env!("CARGO_BIN_EXE_sessions-chronicle")).args(args))
}

fn run_command(command: &mut Command) -> Output {
    command
        .output()
        .expect("failed to run sessions-chronicle binary")
}

fn expected_skill() -> Vec<u8> {
    std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/skills/query-sessions/SKILL.md"
    ))
    .unwrap()
}

#[test]
fn print_skill_outputs_bundled_file_byte_for_byte() {
    let output = run_cli(&["--print-skill", "query-sessions"]);
    assert!(output.status.success());
    assert_eq!(output.stdout, expected_skill());
    assert!(output.stderr.is_empty());
}

#[test]
fn print_skill_equals_form_matches() {
    let output = run_cli(&["--print-skill=query-sessions"]);
    assert!(output.status.success());
    assert_eq!(output.stdout, expected_skill());
}

#[test]
fn list_skills_outputs_registry_listing() {
    let output = run_cli(&["--list-skills"]);
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(
        stdout,
        sessions_chronicle_core::skills::format_listing(sessions_chronicle_core::skills::SKILLS)
    );
    assert!(stdout.contains("query-sessions    "));
}

#[test]
fn list_skills_with_value_exits_2() {
    let output = run_cli(&["--list-skills=true"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
}

#[test]
fn unknown_skill_exits_2_with_available_names() {
    let output = run_cli(&["--print-skill", "nope"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert_eq!(
        output.stderr,
        b"error: unknown skill 'nope'; available skills: query-sessions\n"
    );
}

#[test]
fn empty_skill_name_is_unknown() {
    let output = run_cli(&["--print-skill="]);
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("unknown skill ''")
    );
}

#[test]
fn conflicting_output_options_exit_2() {
    let output = run_cli(&["--list-skills", "--print-db-path"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
}

#[test]
fn help_describes_skill_options() {
    let output = run_cli(&["--help"]);
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    for expected in [
        "--list-skills",
        "List bundled agent skills and exit",
        "--print-skill <NAME>",
        "Print a bundled agent skill to stdout and exit",
    ] {
        assert!(stdout.contains(expected), "missing {expected}");
    }
}

#[test]
fn skill_options_run_without_display() {
    for args in [
        &["--list-skills"][..],
        &["--print-skill", "query-sessions"][..],
    ] {
        let output = run_command(
            Command::new(env!("CARGO_BIN_EXE_sessions-chronicle"))
                .args(args)
                .env_remove("DISPLAY")
                .env_remove("WAYLAND_DISPLAY"),
        );
        assert!(output.status.success());
        assert!(!output.stdout.is_empty());
    }
}

#[test]
fn print_skill_does_not_depend_on_working_directory() {
    let dir = tempfile::tempdir().unwrap();
    let output = run_command(
        Command::new(env!("CARGO_BIN_EXE_sessions-chronicle"))
            .args(["--print-skill", "query-sessions"])
            .current_dir(dir.path()),
    );
    assert!(output.status.success());
    assert_eq!(output.stdout, expected_skill());
}

#[test]
fn skill_options_ignore_missing_sessions_dir() {
    let dir = tempfile::tempdir().unwrap();
    let missing = dir.path().join("missing");
    let output = run_command(
        Command::new(env!("CARGO_BIN_EXE_sessions-chronicle"))
            .arg("--sessions-dir")
            .arg(missing)
            .args(["--print-skill", "query-sessions"]),
    );
    assert!(output.status.success());
    assert_eq!(output.stdout, expected_skill());
}

#[test]
fn print_skill_survives_closed_stdout() {
    // The output may fit in the pipe before it closes, so this only checks graceful
    // end-to-end behavior. write_text_treats_broken_pipe_as_success tests EPIPE deterministically.
    let mut child = Command::new(env!("CARGO_BIN_EXE_sessions-chronicle"))
        .args(["--print-skill", "query-sessions"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    assert!(!String::from_utf8_lossy(&output.stderr).contains("panicked"));
    assert!(output.stderr.is_empty());
}
