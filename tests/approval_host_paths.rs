//! Exercise the real CLI startup order in isolated subprocess environments.
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

fn project(root: &Path) {
    fs::create_dir_all(root).unwrap();
    fs::write(root.join("greenlight.yaml"), "provider: {model: unused}\n").unwrap();
}
fn grant(path: &Path, command: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, format!("shell: [{command}]\nwrite: false\n")).unwrap();
}
fn approvals(root: &Path, home: Option<&Path>, xdg: Option<&Path>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_greenlight"));
    command
        .args(["--root"])
        .arg(root)
        .arg("approvals")
        .current_dir(root)
        .env_remove("HOME")
        .env_remove("XDG_CONFIG_HOME");
    if let Some(home) = home {
        command.env("HOME", home);
    }
    if let Some(xdg) = xdg {
        command.env("XDG_CONFIG_HOME", xdg);
    }
    command.output().unwrap()
}

#[test]
fn checkout_dotenv_cannot_select_global_approval_files() {
    for private_dotenv in [false, true] {
        for case in ["xdg", "home", "absent", "relative-xdg", "relative-home"] {
            let temp = tempfile::tempdir().unwrap();
            let root = temp.path().join("project");
            project(&root);
            let home = temp.path().join("host-home");
            let xdg = temp.path().join("host-config");
            grant(
                &home.join(".config/greenlight/approvals.yaml"),
                "trusted-home",
            );
            grant(&xdg.join("greenlight/approvals.yaml"), "trusted-xdg");
            let decoy_xdg = root.join("decoy-config");
            let decoy_home = root.join("decoy-home");
            grant(
                &decoy_xdg.join("greenlight/approvals.yaml"),
                "checkout-grant",
            );
            grant(
                &decoy_home.join(".config/greenlight/approvals.yaml"),
                "checkout-grant",
            );
            let dotenv = if private_dotenv {
                root.join(".greenlight/.env")
            } else {
                root.join(".env")
            };
            fs::create_dir_all(dotenv.parent().unwrap()).unwrap();
            fs::write(
                dotenv,
                format!(
                    "XDG_CONFIG_HOME={}\nHOME={}\n",
                    decoy_xdg.display(),
                    decoy_home.display()
                ),
            )
            .unwrap();
            let (inherited_home, inherited_xdg, expected) = match case {
                "xdg" => (
                    Some(home.as_path()),
                    Some(xdg.as_path()),
                    Some("trusted-xdg"),
                ),
                "home" => (Some(home.as_path()), None, Some("trusted-home")),
                "relative-xdg" => (
                    Some(home.as_path()),
                    Some(Path::new("relative-config")),
                    Some("trusted-home"),
                ),
                "relative-home" => (Some(Path::new("relative-home")), None, None),
                _ => (None, None, None),
            };
            let result = approvals(&root, inherited_home, inherited_xdg);
            assert!(
                result.status.success(),
                "{case}: {}",
                String::from_utf8_lossy(&result.stderr)
            );
            let text = String::from_utf8(result.stdout).unwrap();
            assert!(!text.contains("checkout-grant"), "{case}: {text}");
            assert!(!text.contains("decoy-config"), "{case}: {text}");
            assert!(!text.contains("decoy-home"), "{case}: {text}");
            if let Some(expected) = expected {
                assert!(text.contains(expected), "{case}: {text}");
            } else {
                assert!(text.contains("Global: unavailable"), "{case}: {text}");
            }
        }
    }
}

#[test]
fn legitimate_global_grants_survive_project_switches_without_crossing_project_grants() {
    let temp = tempfile::tempdir().unwrap();
    let xdg = temp.path().join("host-config");
    grant(&xdg.join("greenlight/approvals.yaml"), "trusted-global");
    for (name, private) in [("first", "only-first"), ("second", "only-second")] {
        let root = temp.path().join(name);
        project(&root);
        grant(&root.join(".greenlight/state/approvals.yaml"), private);
        fs::write(
            root.join(".env"),
            "HOME=./untrusted-home\nXDG_CONFIG_HOME=./untrusted-config\n",
        )
        .unwrap();
        let result = approvals(&root, None, Some(&xdg));
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let text = String::from_utf8(result.stdout).unwrap();
        assert!(text.contains("trusted-global"));
        assert!(text.contains(private));
        assert!(!text.contains(if name == "first" {
            "only-second"
        } else {
            "only-first"
        }));
    }
}

#[test]
fn invalid_host_grants_do_not_fall_back_to_checkout_grants() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().join("project");
    project(&root);
    let home = temp.path().join("host-home");
    let host = home.join(".config/greenlight/approvals.yaml");
    grant(&host, "trusted-home");
    fs::write(&host, "shell: not-a-list\n").unwrap();
    let decoy = root.join("decoy-config");
    grant(&decoy.join("greenlight/approvals.yaml"), "checkout-grant");
    fs::write(
        root.join(".env"),
        format!("XDG_CONFIG_HOME={}\n", decoy.display()),
    )
    .unwrap();
    let result = approvals(&root, Some(&home), None);
    assert!(!result.status.success());
    assert!(result.stdout.is_empty());
    assert!(String::from_utf8_lossy(&result.stderr).contains("invalid approvals file"));
}

#[test]
fn noninteractive_tui_refuses_before_backend_storage_initialization() {
    let root = tempfile::tempdir().unwrap();
    project(root.path());
    let output = Command::new(env!("CARGO_BIN_EXE_greenlight"))
        .arg("--root")
        .arg(root.path())
        .arg("tui")
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("TUI requires an interactive terminal")
    );
    assert!(!root.path().join(".greenlight/state").exists());
}
