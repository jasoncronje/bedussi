//! The hub's TLS identity: a self-signed P-256 certificate made on first start.
//!
//! The app does not trust it through a CA. It pins the certificate's SHA-256,
//! which it gets from the pairing QR code (PRD 5.11).

use std::fs;
use std::io;
use std::path::Path;
use std::sync::Arc;

use ring::digest;
use rustls::ServerConfig;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};

pub struct Identity {
    pub cert: Vec<u8>,
    key: Vec<u8>,
    spki: Vec<u8>,
}

impl Identity {
    /// Loads `dir/tls/{cert,key,spki}.der`, or makes and saves a new identity.
    pub fn load_or_create(dir: &Path, name: &str) -> io::Result<Identity> {
        let tls = dir.join("tls");
        let read = |f: &str| fs::read(tls.join(f));
        if let (Ok(cert), Ok(key), Ok(spki)) = (read("cert.der"), read("key.der"), read("spki.der")) {
            return Ok(Identity { cert, key, spki });
        }
        let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256)
            .map_err(io::Error::other)?;
        let mut params = rcgen::CertificateParams::new(vec![name.to_owned(), "bedussi.local".into()])
            .map_err(io::Error::other)?;
        params
            .distinguished_name
            .push(rcgen::DnType::CommonName, format!("Bedussi hub {name}"));
        let cert = params.self_signed(&key).map_err(io::Error::other)?;
        let id = Identity {
            cert: cert.der().to_vec(),
            key: key.serialize_der(),
            spki: key.public_key_der(),
        };
        fs::create_dir_all(&tls)?;
        crate::files::write_private(&tls.join("key.der"), &id.key)?;
        crate::files::write_atomic(&tls.join("spki.der"), &id.spki)?;
        crate::files::write_atomic(&tls.join("cert.der"), &id.cert)?;
        eprintln!("bedussi-hub: created a new TLS identity in {}", tls.display());
        Ok(id)
    }

    /// SHA-256 of the certificate, lowercase hex. What the app pins.
    #[must_use]
    pub fn fingerprint(&self) -> String {
        crate::files::hex(digest::digest(&digest::SHA256, &self.cert).as_ref())
    }

    /// SHA-256 of the public key, base64: the form `curl --pinnedpubkey` takes.
    #[must_use]
    pub fn spki_pin(&self) -> String {
        crate::files::base64(digest::digest(&digest::SHA256, &self.spki).as_ref())
    }

    pub fn server_config(&self) -> io::Result<Arc<ServerConfig>> {
        // ring, not aws-lc-rs: ring cross-builds for the hub with the Mac's
        // clang. It lacks post-quantum key exchange, which is why rustls marks
        // it deprecated; P-256/X25519 ECDHE is what iOS uses anyway.
        #[allow(deprecated)]
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let cfg = ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(io::Error::other)?
            .with_no_client_auth()
            .with_single_cert(
                vec![CertificateDer::from(self.cert.clone())],
                PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(self.key.clone())),
            )
            .map_err(io::Error::other)?;
        Ok(Arc::new(cfg))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_then_reloads_the_same_identity() {
        let dir = crate::files::test_dir("tls");
        let a = Identity::load_or_create(&dir, "pod").unwrap();
        let b = Identity::load_or_create(&dir, "pod").unwrap();
        assert_eq!(a.fingerprint(), b.fingerprint());
        assert_eq!(a.fingerprint().len(), 64);
        assert!(a.server_config().is_ok());
        assert_eq!(b.spki_pin().len(), 44);
    }
}
