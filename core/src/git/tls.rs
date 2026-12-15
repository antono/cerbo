//! Trusted certificates for https remotes where OpenSSL finds none.
//!
//! libgit2 is built with a vendored OpenSSL, which looks for certificates in
//! the paths of a Linux distribution. Android keeps its own in
//! `/apex/com.android.conscrypt/cacerts` (Android 14 and later) or
//! `/system/etc/security/cacerts`, one PEM file per certificate. Without them
//! every https clone failed with "the SSL certificate is invalid" before the
//! server could ask for credentials.
//!
//! OpenSSL for Android is built with `no-stdio`, so it cannot open a
//! certificate file or folder itself. [`add_ca_dir`] reads the files in Rust
//! and hands each certificate to libgit2 in memory
//! (`GIT_OPT_ADD_SSL_X509_CERT`).

use std::os::raw::c_int;
use std::path::{Path, PathBuf};

/// Android's certificate folders, newest first.
pub const ANDROID_CA_DIRS: &[&str] = &["/apex/com.android.conscrypt/cacerts", "/system/etc/security/cacerts"];

const BEGIN: &str = "-----BEGIN CERTIFICATE-----";
const END: &str = "-----END CERTIFICATE-----";

/// Make libgit2 trust the certificates of the first of `dirs` that has any.
/// Returns the folder used and how many certificates were added.
pub fn add_ca_dir(dirs: &[&Path]) -> Result<(PathBuf, usize), String> {
    let (dir, blocks) = dirs
        .iter()
        .find_map(|dir| {
            let blocks = pem_blocks(dir);
            (!blocks.is_empty()).then(|| (dir.to_path_buf(), blocks))
        })
        .ok_or_else(|| format!("no certificates in {}", join(dirs)))?;
    libgit2_sys::init();
    let added = blocks.iter().filter(|pem| add_cert(pem)).count();
    if added == 0 {
        return Err(format!("libgit2 took none of the {} certificates in {}", blocks.len(), dir.display()));
    }
    Ok((dir, added))
}

/// Parse one PEM certificate and add it to libgit2's trust store.
fn add_cert(pem: &str) -> bool {
    let Ok(len) = c_int::try_from(pem.len()) else { return false };
    // SAFETY: the BIO reads `pem` only within this call and is freed here;
    // libgit2 takes its own reference to the certificate (X509_STORE_add_cert),
    // so ours is freed after the call. Runs at startup, before git operations.
    unsafe {
        let bio = openssl_sys::BIO_new_mem_buf(pem.as_ptr().cast(), len);
        if bio.is_null() {
            return false;
        }
        let cert = openssl_sys::PEM_read_bio_X509(bio, std::ptr::null_mut(), None, std::ptr::null_mut());
        openssl_sys::BIO_free_all(bio);
        if cert.is_null() {
            openssl_sys::ERR_clear_error();
            return false;
        }
        let rc = libgit2_sys::git_libgit2_opts(libgit2_sys::GIT_OPT_ADD_SSL_X509_CERT as c_int, cert);
        openssl_sys::X509_free(cert);
        rc == 0
    }
}

/// The certificate blocks of every file in `dir`, in file-name order. Android
/// appends a text dump after each block; only the blocks are kept.
fn pem_blocks(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    let mut blocks = Vec::new();
    for path in paths {
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        let mut rest = text.as_str();
        while let Some(start) = rest.find(BEGIN) {
            let Some(len) = rest[start..].find(END) else { break };
            let end = start + len + END.len();
            blocks.push(format!("{}\n", &rest[start..end]));
            rest = &rest[end..];
        }
    }
    blocks
}

fn join(dirs: &[&Path]) -> String {
    dirs.iter().map(|d| d.display().to_string()).collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cert(n: u32) -> String {
        format!("{BEGIN}\nMIIB{n}\n{END}\n")
    }

    #[test]
    fn keeps_only_the_certificate_blocks() {
        let tmp = tempfile::tempdir().unwrap();
        // Android's format: the block, then a text dump of the certificate.
        std::fs::write(tmp.path().join("5ed36f99.0"), format!("{}Certificate:\n    Data: 137\n", cert(1))).unwrap();
        std::fs::write(tmp.path().join("01419da9.0"), cert(2)).unwrap();
        std::fs::write(tmp.path().join("notes.txt"), "no certificate here").unwrap();
        assert_eq!(pem_blocks(tmp.path()), vec![cert(2), cert(1)]);
        assert!(pem_blocks(&tmp.path().join("missing")).is_empty());
    }

    #[test]
    fn no_certificates_anywhere_is_an_error() {
        let tmp = tempfile::tempdir().unwrap();
        let err = add_ca_dir(&[&tmp.path().join("missing"), tmp.path()]).unwrap_err();
        assert!(err.contains("no certificates"), "{err}");
    }

    #[test]
    fn broken_blocks_are_skipped_and_none_valid_is_an_error() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("a.0"), cert(137)).unwrap();
        let err = add_ca_dir(&[tmp.path()]).unwrap_err();
        assert!(err.contains("took none of the 1"), "{err}");
    }

    /// Real certificates parse and reach libgit2 (the system bundle of the
    /// machine running the tests, when it has one).
    #[test]
    fn real_certificates_are_added() {
        let bundle = Path::new("/etc/ssl/certs/ca-bundle.crt");
        if !bundle.exists() {
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        std::fs::copy(bundle, tmp.path().join("bundle.0")).unwrap();
        let (dir, added) = add_ca_dir(&[tmp.path()]).unwrap();
        assert_eq!(dir, tmp.path());
        assert_eq!(added, pem_blocks(tmp.path()).len());
    }
}
