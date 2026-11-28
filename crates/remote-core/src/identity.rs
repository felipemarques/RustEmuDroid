//! Who a host or a client is: a self-signed certificate made on the device,
//! known to the other side by the SHA-256 of its DER bytes.
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, pem::PemObject};
use sha2::{Digest, Sha256};
use std::fmt;

/// The SHA-256 of a certificate.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Fingerprint(pub [u8; 32]);

impl Fingerprint {
    pub fn of(certificate_der: &[u8]) -> Self {
        Self(Sha256::digest(certificate_der).into())
    }

    /// Lowercase hexadecimal, 64 characters.
    pub fn to_hex(&self) -> String {
        self.0.iter().map(|b| format!("{b:02x}")).collect()
    }

    pub fn from_hex(text: &str) -> Option<Self> {
        let text = text.trim();
        if text.len() != 64 || !text.is_ascii() {
            return None;
        }
        let mut bytes = [0; 32];
        for (i, byte) in bytes.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).ok()?;
        }
        Some(Self(bytes))
    }

    /// Groups of four hexadecimal digits, for people to compare.
    pub fn grouped(&self) -> String {
        let hex = self.to_hex().to_uppercase();
        hex.as_bytes()
            .chunks(4)
            .map(|c| std::str::from_utf8(c).unwrap())
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// A short name for a device made from its fingerprint.
    pub fn short_id(&self) -> String {
        self.to_hex()[..12].to_owned()
    }
}

impl fmt::Debug for Fingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Fingerprint({})", self.to_hex())
    }
}

impl fmt::Display for Fingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

/// The six digits both screens show while pairing: they match only when
/// each side holds the other's real certificate.
pub fn safety_number(host: &Fingerprint, client: &Fingerprint) -> String {
    let mut hash = Sha256::new();
    hash.update(b"rustemudroid remote safety number v1");
    hash.update(host.0);
    hash.update(client.0);
    let digest = hash.finalize();
    let value = u64::from_be_bytes(digest[..8].try_into().unwrap()) % 1_000_000;
    format!("{value:06}")
}

#[derive(Debug)]
pub struct IdentityError(pub String);

impl fmt::Display for IdentityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for IdentityError {}

/// A certificate and its private key.
pub struct Identity {
    certificate: CertificateDer<'static>,
    key: PrivatePkcs8KeyDer<'static>,
}

impl Clone for Identity {
    fn clone(&self) -> Self {
        Self {
            certificate: self.certificate.clone(),
            key: self.key.clone_key(),
        }
    }
}

impl Identity {
    /// A new certificate with an ECDSA P-256 key, for `name`.
    pub fn generate(name: &str) -> Result<Self, IdentityError> {
        let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256)
            .map_err(|e| IdentityError(e.to_string()))?;
        let mut params = rcgen::CertificateParams::new(vec!["rustemudroid.invalid".to_owned()])
            .map_err(|e| IdentityError(e.to_string()))?;
        params
            .distinguished_name
            .push(rcgen::DnType::CommonName, name);
        let certificate = params
            .self_signed(&key)
            .map_err(|e| IdentityError(e.to_string()))?;
        Ok(Self {
            certificate: certificate.der().clone(),
            key: PrivatePkcs8KeyDer::from(key.serialize_der()),
        })
    }

    /// The certificate and then the key, as PEM.
    pub fn to_pem(&self) -> String {
        let block = |label: &str, der: &[u8]| {
            use base64::Engine;
            let text = base64::engine::general_purpose::STANDARD.encode(der);
            let mut out = format!("-----BEGIN {label}-----\n");
            for line in text.as_bytes().chunks(64) {
                out.push_str(std::str::from_utf8(line).unwrap());
                out.push('\n');
            }
            out.push_str(&format!("-----END {label}-----\n"));
            out
        };
        block("CERTIFICATE", &self.certificate) + &block("PRIVATE KEY", self.key.secret_pkcs8_der())
    }

    pub fn from_pem(text: &str) -> Result<Self, IdentityError> {
        let certificate = CertificateDer::from_pem_slice(text.as_bytes())
            .map_err(|e| IdentityError(format!("certificate: {e}")))?;
        let key = PrivatePkcs8KeyDer::from_pem_slice(text.as_bytes())
            .map_err(|e| IdentityError(format!("private key: {e}")))?;
        // The key must belong to the certificate.
        let identity = Self { certificate, key };
        identity.check()?;
        Ok(identity)
    }

    fn check(&self) -> Result<(), IdentityError> {
        let provider = rustls::crypto::ring::default_provider();
        let signer = provider
            .key_provider
            .load_private_key(self.private_key())
            .map_err(|e| IdentityError(e.to_string()))?;
        let certified = rustls::sign::CertifiedKey::new(vec![self.certificate.clone()], signer);
        certified
            .keys_match()
            .map_err(|e| IdentityError(e.to_string()))
    }

    pub fn fingerprint(&self) -> Fingerprint {
        Fingerprint::of(&self.certificate)
    }

    pub fn certificate(&self) -> CertificateDer<'static> {
        self.certificate.clone()
    }

    pub fn private_key(&self) -> PrivateKeyDer<'static> {
        PrivateKeyDer::Pkcs8(self.key.clone_key())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_identity_survives_its_pem_and_keeps_its_fingerprint() {
        let identity = Identity::generate("Test PC").unwrap();
        let again = Identity::from_pem(&identity.to_pem()).unwrap();
        assert_eq!(again.fingerprint(), identity.fingerprint());
        assert_ne!(
            Identity::generate("Test PC").unwrap().fingerprint(),
            identity.fingerprint()
        );
    }

    #[test]
    fn a_key_of_another_certificate_is_refused() {
        let a = Identity::generate("A").unwrap();
        let b = Identity::generate("B").unwrap();
        let a_pem = a.to_pem();
        let b_pem = b.to_pem();
        let certificate = &a_pem[..a_pem.find("-----BEGIN PRIVATE KEY").unwrap()];
        let key = &b_pem[b_pem.find("-----BEGIN PRIVATE KEY").unwrap()..];
        assert!(Identity::from_pem(&format!("{certificate}{key}")).is_err());
        assert!(Identity::from_pem("nothing").is_err());
    }

    #[test]
    fn fingerprints_read_back_from_hex() {
        let fp = Fingerprint::of(b"certificate");
        assert_eq!(Fingerprint::from_hex(&fp.to_hex()), Some(fp));
        assert_eq!(Fingerprint::from_hex(&fp.to_hex().to_uppercase()), Some(fp));
        assert_eq!(Fingerprint::from_hex("abc"), None);
        assert_eq!(Fingerprint::from_hex(&"zz".repeat(32)), None);
        assert_eq!(fp.grouped().split(' ').count(), 16);
        assert_eq!(fp.short_id().len(), 12);
    }

    #[test]
    fn the_safety_number_has_six_digits_and_depends_on_both_sides() {
        let host = Fingerprint::of(b"host");
        let client = Fingerprint::of(b"client");
        let number = safety_number(&host, &client);
        assert_eq!(number.len(), 6);
        assert!(number.chars().all(|c| c.is_ascii_digit()));
        assert_eq!(safety_number(&host, &client), number);
        assert_ne!(safety_number(&client, &host), number);
        assert_ne!(safety_number(&host, &Fingerprint::of(b"other")), number);
    }
}
