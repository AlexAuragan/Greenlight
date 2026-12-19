use super::*;

const CA: &[u8] = include_bytes!("../tests/fixtures/provider-tls/ca.pem");

#[test]
fn bundle_loading_is_bounded_regular_absolute_and_nonempty() {
    assert!(read_bundle(None).unwrap().is_empty());
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("bundle.pem");
    for value in [
        OsString::new(),
        OsString::from("relative.pem"),
        directory.path().as_os_str().to_owned(),
        path.as_os_str().to_owned(),
    ] {
        assert!(read_bundle(Some(value)).is_err());
    }
    for bytes in [
        vec![],
        b"not a PEM certificate".to_vec(),
        b"-----BEGIN CERTIFICATE-----\ninvalid%%\n-----END CERTIFICATE-----".to_vec(),
        vec![b'x'; MAX_BUNDLE_BYTES as usize + 1],
    ] {
        std::fs::write(&path, bytes).unwrap();
        assert!(read_bundle(Some(path.as_os_str().to_owned())).is_err());
    }
    std::fs::write(&path, CA).unwrap();
    assert_eq!(
        read_bundle(Some(path.as_os_str().to_owned()))
            .unwrap()
            .len(),
        1
    );
    for prefix in [Vec::new(), CA.to_vec()] {
        let mut bytes = prefix;
        bytes.extend_from_slice(b"-----BEGIN CERTIFICATE-----\nAQID\n-----END CERTIFICATE-----\n");
        std::fs::write(&path, bytes).unwrap();
        let mut builder = reqwest::Client::builder();
        for cert in read_bundle(Some(path.as_os_str().to_owned())).unwrap() {
            builder = builder.add_root_certificate(cert);
        }
        assert!(
            builder.build().is_err(),
            "Invalid DER cannot be ignored even alongside a valid CA"
        );
    }
    std::fs::write(&path, CA).unwrap();
    let alias = directory.path().join("host-alias.pem");
    std::os::unix::fs::symlink(&path, &alias).unwrap();
    assert_eq!(read_bundle(Some(alias.into_os_string())).unwrap().len(), 1);
    let fifo = directory.path().join("fifo");
    let cpath = std::ffi::CString::new(fifo.as_os_str().as_encoded_bytes()).unwrap();
    assert_eq!(unsafe { libc::mkfifo(cpath.as_ptr(), 0o600) }, 0);
    assert!(read_bundle(Some(fifo.into_os_string())).is_err());
}

#[test]
fn startup_snapshot_survives_dotenv_file_changes_and_recapture() {
    const MODE: &str = "GREENLIGHT_TRUST_TEST_MODE";
    if let Ok(mode) = std::env::var(MODE) {
        let root = PathBuf::from(std::env::var_os("GREENLIGHT_TRUST_TEST_ROOT").unwrap());
        if mode != "implicit" {
            capture_environment();
        }
        crate::config::load_dotenv(&root.join(".env")).unwrap();
        let host = root.join("host.pem");
        if mode == "host" {
            std::fs::remove_file(host).unwrap();
        } else if mode == "invalid" {
            std::fs::write(host, CA).unwrap();
        }
        capture_environment();
        let cfg =
            serde_json::from_value(serde_json::json!({"model":"unused","auth":"none"})).unwrap();
        let result = crate::provider::Provider::new(cfg);
        if mode == "invalid" {
            assert!(result.is_err());
            assert!(HOST_ROOTS.get().unwrap().is_err());
        } else {
            assert!(result.is_ok());
            assert_eq!(
                HOST_ROOTS.get().unwrap().as_ref().unwrap().len(),
                usize::from(mode == "host")
            );
        }
        return;
    }
    for mode in ["absent", "implicit", "host", "invalid"] {
        let root = tempfile::tempdir().unwrap();
        let host = root.path().join("host.pem");
        let checkout = root.path().join("checkout.pem");
        std::fs::write(
            &host,
            if mode == "invalid" {
                b"invalid".as_slice()
            } else {
                CA
            },
        )
        .unwrap();
        std::fs::write(&checkout, CA).unwrap();
        std::fs::write(
            root.path().join(".env"),
            format!("SSL_CERT_FILE={}\n", checkout.display()),
        )
        .unwrap();
        let mut command = std::process::Command::new(std::env::current_exe().unwrap());
        command.args(["--exact", "provider_trust::tests::startup_snapshot_survives_dotenv_file_changes_and_recapture", "--nocapture"])
            .env(MODE, mode).env("GREENLIGHT_TRUST_TEST_ROOT", root.path()).env_remove("SSL_CERT_FILE");
        if matches!(mode, "host" | "invalid") {
            command.env("SSL_CERT_FILE", &host);
        }
        let output = command.output().unwrap();
        assert!(
            output.status.success(),
            "{mode}: {} {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}
