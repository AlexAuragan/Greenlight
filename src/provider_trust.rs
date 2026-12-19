//! Host TLS trust is frozen before checkout dotenv, never selected by project data.
use anyhow::{bail, Context, Result};
use reqwest::{Certificate, ClientBuilder};
use std::{ffi::OsString, io::Read, os::unix::fs::OpenOptionsExt, path::PathBuf, sync::OnceLock};

const MAX_BUNDLE_BYTES: u64 = 1024 * 1024;
static HOST_ROOTS: OnceLock<std::result::Result<Vec<Certificate>, String>> = OnceLock::new();

pub(crate) fn capture_environment() {
    HOST_ROOTS.get_or_init(|| {
        read_bundle(std::env::var_os("SSL_CERT_FILE")).map_err(|error| format!("{error:#}"))
    });
}

fn read_bundle(value: Option<OsString>) -> Result<Vec<Certificate>> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let path = PathBuf::from(value);
    if !path.is_absolute() {
        bail!("Host SSL_CERT_FILE must be an absolute path; restart with a valid host bundle or unset it");
    }
    // Host-selected symlinks are allowed. Nonblocking open prevents a replaced
    // FIFO from hanging startup; the opened object must still be a regular file.
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(path)
        .context("Host SSL_CERT_FILE bundle unavailable")?;
    if !file.metadata()?.is_file() {
        bail!("Host SSL_CERT_FILE must name a regular PEM bundle");
    }
    let mut pem = Vec::new();
    file.take(MAX_BUNDLE_BYTES + 1)
        .read_to_end(&mut pem)
        .context("Reading host SSL_CERT_FILE bundle")?;
    if pem.len() as u64 > MAX_BUNDLE_BYTES {
        bail!("Host SSL_CERT_FILE bundle exceeds 1 MiB");
    }
    let certificates = Certificate::from_pem_bundle(&pem)
        .context("Host SSL_CERT_FILE bundle has invalid PEM certificates")?;
    if certificates.is_empty() {
        bail!("Host SSL_CERT_FILE bundle contains no certificates");
    }
    Ok(certificates)
}

pub(crate) fn apply(mut builder: ClientBuilder) -> Result<ClientBuilder> {
    // Embeddings that skipped startup capture cannot use later ambient/project
    // variables to establish trust. The built-in public roots remain available.
    if let Some(snapshot) = HOST_ROOTS.get() {
        let certificates = snapshot
            .as_ref()
            .map_err(|error| anyhow::anyhow!("{error}"))?;
        for certificate in certificates {
            builder = builder.add_root_certificate(certificate.clone());
        }
    }
    Ok(builder)
}

#[cfg(test)]
#[path = "provider_trust_tests.rs"]
mod tests;
