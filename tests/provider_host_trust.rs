//! Real CLI startup and TLS handshakes; no external service or inference.
use std::{
    process::Command,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_rustls::{
    rustls::{
        pki_types::{pem::PemObject, CertificateDer, PrivateKeyDer},
        ServerConfig,
    },
    TlsAcceptor,
};

#[tokio::test]
async fn cli_host_ca_and_hostname_are_verified_and_checkout_cannot_select_trust() {
    let certs = CertificateDer::pem_slice_iter(include_bytes!("fixtures/provider-tls/server.pem"))
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    let key = PrivateKeyDer::from_pem_slice(include_bytes!("fixtures/provider-tls/server-key.pem"))
        .unwrap();
    let acceptor = TlsAcceptor::from(Arc::new(
        ServerConfig::builder()
            .with_no_client_auth()
            .with_single_cert(certs, key)
            .unwrap(),
    ));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let requests = Arc::new(AtomicUsize::new(0));
    let seen = requests.clone();
    let server = tokio::spawn(async move {
        loop {
            let (socket, _) = listener.accept().await.unwrap();
            let acceptor = acceptor.clone();
            let seen = seen.clone();
            tokio::spawn(async move {
                let Ok(mut tls) = acceptor.accept(socket).await else {
                    return;
                };
                let mut bytes = vec![0; 8192];
                let n = tls.read(&mut bytes).await.unwrap_or(0);
                if n == 0 {
                    return;
                }
                assert!(String::from_utf8_lossy(&bytes[..n]).starts_with("GET /v1/models "));
                seen.fetch_add(1, Ordering::SeqCst);
                let body = r#"{"data":[{"id":"fixture-model"}]}"#;
                tls.write_all(format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).as_bytes()).await.unwrap();
                let _ = tls.shutdown().await;
            });
        }
    });
    for case in [
        "host",
        "routed",
        "wrong-host",
        "checkout-root",
        "checkout-private",
        "invalid",
        "relative",
    ] {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir(root.path().join(".greenlight")).unwrap();
        let ca = root.path().join("ca.pem");
        std::fs::write(&ca, include_bytes!("fixtures/provider-tls/ca.pem")).unwrap();
        let host = if case == "wrong-host" {
            "127.0.0.1"
        } else {
            "localhost"
        };
        let provider = serde_json::json!({"base_url":format!("https://{host}:{port}/v1"),"model":"fixture-model","auth":"none","pricing_discovery":false});
        let mut config = serde_json::json!({"provider":provider});
        if case == "routed" {
            config["provider_profiles"] =
                serde_json::json!({"alternate":config["provider"].clone()});
            config["provider_profile"] = serde_json::json!("alternate");
        }
        std::fs::write(
            root.path().join("greenlight.yaml"),
            serde_json::to_string(&config).unwrap(),
        )
        .unwrap();
        let dotenv = if case == "checkout-private" {
            ".greenlight/.env"
        } else {
            ".env"
        };
        std::fs::write(
            root.path().join(dotenv),
            format!("SSL_CERT_FILE={}\n", ca.display()),
        )
        .unwrap();
        let bad = root.path().join("invalid.pem");
        std::fs::write(&bad, b"invalid").unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_greenlight"));
        command
            .arg("--root")
            .arg(root.path())
            .arg("models")
            .current_dir(root.path())
            .env_remove("SSL_CERT_FILE")
            .env("NO_PROXY", "localhost,127.0.0.1");
        match case {
            "host" | "routed" | "wrong-host" => {
                command.env("SSL_CERT_FILE", &ca);
            }
            "invalid" => {
                command.env("SSL_CERT_FILE", bad);
            }
            "relative" => {
                command.env("SSL_CERT_FILE", "ca.pem");
            }
            _ => {}
        }
        let before = requests.load(Ordering::SeqCst);
        let output = tokio::task::spawn_blocking(move || command.output().unwrap())
            .await
            .unwrap();
        let success = matches!(case, "host" | "routed");
        assert_eq!(
            output.status.success(),
            success,
            "{case}: {} {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            requests.load(Ordering::SeqCst) - before,
            usize::from(success),
            "{case}"
        );
        if success {
            assert!(String::from_utf8_lossy(&output.stdout).contains("fixture-model"));
        }
    }
    server.abort();
    let _ = server.await;
}
