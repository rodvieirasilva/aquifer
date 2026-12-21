//! Black-box CLI tests: spawn the compiled binary against a temp database.

use std::path::Path;
use std::process::Output;

fn run(dir: &Path, args: &[&str]) -> Output {
    std::process::Command::new(env!("CARGO_BIN_EXE_aquifer"))
        .args(args)
        .current_dir(dir)
        .env("AQUIFER_DB", dir.join("aquifer.db"))
        .env("AQUIFER_MASTER_KEY_FILE", dir.join("aquifer.key"))
        .env("AQUIFER_WEB_DIR", dir.join("web"))
        .env("AQUIFER_LOG", "warn")
        .output()
        .expect("spawn aquifer")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).to_string()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).to_string()
}

#[test]
fn cli_end_to_end() {
    let dir = tempfile::tempdir().unwrap();
    let examples = format!("{}/aquifer", env!("CARGO_MANIFEST_DIR"));

    let init = run(dir.path(), &["init"]);
    assert!(init.status.success(), "init: {}", stderr(&init));
    assert!(dir.path().join("aquifer.db").exists());
    assert!(dir.path().join("aquifer.key").exists());

    let validate = run(dir.path(), &["validate", "-f", &examples]);
    assert!(validate.status.success(), "validate: {}", stderr(&validate));
    assert!(stdout(&validate).contains("manifest(s) valid"));

    let apply = run(dir.path(), &["apply", "-f", &examples]);
    assert!(apply.status.success(), "apply: {}", stderr(&apply));
    assert!(stdout(&apply).contains("create"));

    let plan = run(dir.path(), &["plan", "-f", &examples]);
    assert!(plan.status.success(), "plan: {}", stderr(&plan));
    assert!(stdout(&plan).contains("unchanged"));

    let consumers = run(dir.path(), &["get", "Consumer", "-o", "json"]);
    assert!(consumers.status.success());
    assert!(stdout(&consumers).contains("billing-api"));

    let consumer_one = run(
        dir.path(),
        &["get", "Consumer", "billing-api", "-o", "yaml"],
    );
    assert!(consumer_one.status.success());
    assert!(stdout(&consumer_one).contains("kind: Consumer"));
    assert!(stdout(&consumer_one).contains("name: billing-api"));

    let flags_json = run(dir.path(), &["get", "Flag", "-o", "json"]);
    assert!(flags_json.status.success());
    assert!(stdout(&flags_json).contains("new-billing-ui"));

    let export = run(dir.path(), &["export", "-o", "yaml"]);
    assert!(export.status.success());
    assert!(stdout(&export).contains("kind: Source"));

    let export_json = run(dir.path(), &["export", "-o", "json"]);
    assert!(export_json.status.success());
    assert!(stdout(&export_json).trim_start().starts_with('['));
    assert!(stdout(&export_json).contains("\"kind\": \"Source\""));

    let token = run(
        dir.path(),
        &[
            "token",
            "create",
            "--consumer",
            "billing-api",
            "--scopes",
            "read",
        ],
    );
    assert!(token.status.success(), "token: {}", stderr(&token));
    let token = stdout(&token).trim().to_string();
    assert!(token.starts_with("aq_"), "token: {token}");
    let prefix = token.split('_').nth(1).unwrap().to_string();

    std::fs::write(
        dir.path().join(".env"),
        "BILLING__DB_PASSWORD=secret-value\n",
    )
    .unwrap();
    let read = run(
        dir.path(),
        &[
            "read",
            "apps/billing/db_password",
            "--consumer",
            "billing-api",
        ],
    );
    assert!(read.status.success(), "read: {}", stderr(&read));
    assert_eq!(stdout(&read).trim(), "secret-value");

    let denied = run(
        dir.path(),
        &["read", "apps/other/token", "--consumer", "billing-api"],
    );
    assert!(!denied.status.success());
    assert_eq!(denied.status.code(), Some(1));

    let check = run(
        dir.path(),
        &[
            "policy",
            "check",
            "read",
            "apps/billing/db_password",
            "--consumer",
            "billing-api",
        ],
    );
    assert!(check.status.success(), "check: {}", stderr(&check));
    assert!(stdout(&check).contains("\"allowed\": true"));

    let flag = run(
        dir.path(),
        &[
            "flag",
            "eval",
            "new-billing-ui",
            "--consumer",
            "billing-api",
        ],
    );
    assert!(flag.status.success(), "flag: {}", stderr(&flag));
    assert!(stdout(&flag).contains("\"value\": true"));

    let source_list = run(dir.path(), &["source", "list"]);
    assert!(source_list.status.success());
    assert!(stdout(&source_list).contains("homelab-env"));

    let source_test = run(dir.path(), &["source", "test"]);
    assert!(
        source_test.status.success(),
        "source test: {}",
        stderr(&source_test)
    );
    assert!(stdout(&source_test).contains("homelab-env"));

    let source_sync = run(dir.path(), &["source", "sync"]);
    assert!(
        source_sync.status.success(),
        "source sync: {}",
        stderr(&source_sync)
    );
    assert!(stdout(&source_sync).contains("sources polled"));

    let federation = run(dir.path(), &["federation", "peers"]);
    assert!(federation.status.success());
    assert!(stdout(&federation).contains("edge"));

    let flag_list = run(dir.path(), &["flag", "list"]);
    assert!(flag_list.status.success());
    assert!(stdout(&flag_list).contains("new-billing-ui"));

    let flag_one = run(dir.path(), &["get", "Flag", "new-billing-ui", "-o", "yaml"]);
    assert!(flag_one.status.success());
    assert!(stdout(&flag_one).contains("kind: Flag"));

    let cases = dir.path().join("cases.yaml");
    std::fs::write(
        &cases,
        "cases:\n  - name: billing allowed\n    consumer: billing-api\n    action: read\n    path: apps/billing/db_password\n    expect: true\n",
    )
    .unwrap();
    let policy_test = run(dir.path(), &["policy", "test", cases.to_str().unwrap()]);
    assert!(
        policy_test.status.success(),
        "policy test: {}",
        stderr(&policy_test)
    );
    assert!(stdout(&policy_test).contains("PASS"));

    let tokens = run(dir.path(), &["token", "list"]);
    assert!(tokens.status.success());
    assert!(stdout(&tokens).contains(&prefix));

    let revoke = run(dir.path(), &["token", "revoke", &prefix]);
    assert!(revoke.status.success());
    assert!(stdout(&revoke).contains("\"revoked\":true"));

    let revoke_again = run(dir.path(), &["token", "revoke", &prefix]);
    assert!(revoke_again.status.success());
    assert!(stdout(&revoke_again).contains("\"revoked\":false"));

    let completions = run(dir.path(), &["completions", "bash"]);
    assert!(completions.status.success());
    assert!(stdout(&completions).contains("aquifer"));

    let delete = run(dir.path(), &["delete", "Flag", "new-billing-ui"]);
    assert!(delete.status.success());
    assert!(stdout(&delete).contains("deleted default/Flag/new-billing-ui"));

    let schema_show = run(dir.path(), &["schema", "show"]);
    assert!(schema_show.status.success());
    assert!(stdout(&schema_show).contains("Aquifer manifest"));

    let schema_dir = dir.path().join("schemas-out");
    let schema_export = run(
        dir.path(),
        &["schema", "export", "--out", schema_dir.to_str().unwrap()],
    );
    assert!(schema_export.status.success());
    assert!(schema_dir.join("manifest.schema.json").exists());

    let schema_validate = run(dir.path(), &["schema", "validate", "-f", &examples]);
    assert!(
        schema_validate.status.success(),
        "schema validate: {}",
        stderr(&schema_validate)
    );
    assert!(stdout(&schema_validate).contains("ok"));

    let help = run(dir.path(), &["--help"]);
    assert!(help.status.success());
    assert!(stdout(&help).contains("Usage"));

    let doctor = run(dir.path(), &["doctor"]);
    assert!(doctor.status.success(), "doctor: {}", stderr(&doctor));
    assert!(stdout(&doctor).contains("database: ok"));
}

#[test]
fn cli_rejects_an_invalid_manifest() {
    let dir = tempfile::tempdir().unwrap();
    let bad = dir.path().join("bad.yaml");
    std::fs::write(
        &bad,
        "apiVersion: rodvieirasilva.github.io/aquifer/v1\nkind: NotAKind\nmetadata:\n  name: broken\nspec: {}\n",
    )
    .unwrap();

    let validate = run(dir.path(), &["validate", "-f", bad.to_str().unwrap()]);
    assert!(!validate.status.success());
    assert!(!stderr(&validate).is_empty());

    let schema_validate = run(
        dir.path(),
        &["schema", "validate", "-f", bad.to_str().unwrap()],
    );
    assert!(!schema_validate.status.success());
}

#[test]
fn mcp_stdio_speaks_json_rpc() {
    use std::io::Write;

    let dir = tempfile::tempdir().unwrap();
    let init = run(dir.path(), &["init"]);
    assert!(init.status.success(), "init: {}", stderr(&init));

    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_aquifer"))
        .arg("mcp")
        .current_dir(dir.path())
        .env("AQUIFER_DB", dir.path().join("aquifer.db"))
        .env("AQUIFER_MASTER_KEY_FILE", dir.path().join("aquifer.key"))
        .env("AQUIFER_WEB_DIR", dir.path().join("web"))
        .env("AQUIFER_LOG", "error")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    {
        let stdin = child.stdin.as_mut().unwrap();
        for request in [
            serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}),
            serde_json::json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
            serde_json::json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call",
                "params": {"name": "list_paths", "arguments": {}}}),
        ] {
            writeln!(stdin, "{request}").unwrap();
        }
    }
    drop(child.stdin.take());
    let output = child.wait_with_output().unwrap();
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("\"serverInfo\""), "stdout: {text}");
    assert!(text.contains("read_config"));
    assert!(text.contains("structuredContent"));
}
