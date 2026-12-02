use std::fmt;
use std::str::FromStr;

use sha2::Digest;
use thiserror::Error;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
/// Supported checksum algorithms.
pub enum ChecksumAlgorithm {
    Md5,
    Sha1,
    Sha256,
    Sha512,
}

impl ChecksumAlgorithm {
    /// Returns the canonical algorithm name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Md5 => "md5",
            Self::Sha1 => "sha1",
            Self::Sha256 => "sha256",
            Self::Sha512 => "sha512",
        }
    }

    /// Returns the expected digest length in bytes.
    pub fn digest_len(self) -> usize {
        match self {
            Self::Md5 => 16,
            Self::Sha1 => 20,
            Self::Sha256 => 32,
            Self::Sha512 => 64,
        }
    }
}

impl fmt::Display for ChecksumAlgorithm {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ChecksumAlgorithm {
    type Err = ChecksumError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.to_ascii_lowercase().as_str() {
            "md5" => Ok(Self::Md5),
            "sha1" | "sha" => Ok(Self::Sha1),
            "sha256" => Ok(Self::Sha256),
            "sha512" => Ok(Self::Sha512),
            _ => Err(ChecksumError::UnknownAlgorithm(value.to_owned())),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
/// A parsed algorithm and digest.
pub struct Checksum {
    pub algorithm: ChecksumAlgorithm,
    pub digest: Vec<u8>,
}

#[derive(Debug, Error)]
/// Errors produced while parsing or verifying checksums.
pub enum ChecksumError {
    #[error("invalid checksum format: {value}")]
    InvalidFormat { value: String },

    #[error("unknown checksum algorithm: {0}")]
    UnknownAlgorithm(String),

    #[error("invalid hex digest: {0}")]
    InvalidHex(#[from] hex::FromHexError),

    #[error("wrong digest length for {algorithm}: expected {expected}, got {actual}")]
    WrongLength {
        algorithm: ChecksumAlgorithm,
        expected: usize,
        actual: usize,
    },

    #[error("checksum mismatch for {algorithm}")]
    Mismatch { algorithm: ChecksumAlgorithm },
}

impl Checksum {
    /// Parses `<algorithm>:<hex>` into a checksum.
    pub fn parse(value: &str) -> Result<Self, ChecksumError> {
        let (algorithm, hex_digest) =
            value
                .split_once(':')
                .ok_or_else(|| ChecksumError::InvalidFormat {
                    value: value.to_owned(),
                })?;

        let algorithm = ChecksumAlgorithm::from_str(algorithm)?;
        let digest = hex::decode(hex_digest)?;

        if digest.len() != algorithm.digest_len() {
            return Err(ChecksumError::WrongLength {
                algorithm,
                expected: algorithm.digest_len(),
                actual: digest.len(),
            });
        }

        Ok(Self { algorithm, digest })
    }

    /// Computes the digest of `bytes` and compares it with this checksum.
    pub fn verify(&self, bytes: &[u8]) -> Result<(), ChecksumError> {
        let actual = match self.algorithm {
            ChecksumAlgorithm::Md5 => md5::Md5::digest(bytes).to_vec(),
            ChecksumAlgorithm::Sha1 => sha1::Sha1::digest(bytes).to_vec(),
            ChecksumAlgorithm::Sha256 => sha2::Sha256::digest(bytes).to_vec(),
            ChecksumAlgorithm::Sha512 => sha2::Sha512::digest(bytes).to_vec(),
        };

        if actual == self.digest {
            Ok(())
        } else {
            Err(ChecksumError::Mismatch {
                algorithm: self.algorithm,
            })
        }
    }
}

impl FromStr for Checksum {
    type Err = ChecksumError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHA256_HELLO: &str = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";

    fn checksum(algorithm: ChecksumAlgorithm, hex_digest: &str) -> Checksum {
        Checksum {
            algorithm,
            digest: hex::decode(hex_digest).expect("valid test hex"),
        }
    }

    #[test]
    fn parses_sha256() {
        let parsed = Checksum::parse(&format!("sha256:{SHA256_HELLO}")).expect("valid checksum");
        assert_eq!(parsed.algorithm, ChecksumAlgorithm::Sha256);
        assert_eq!(parsed.digest.len(), 32);
        assert_eq!(parsed, checksum(ChecksumAlgorithm::Sha256, SHA256_HELLO));
    }

    #[test]
    fn parses_sha1_and_md5_aliases() {
        let sha1 =
            Checksum::parse("sha1:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa").expect("valid sha1");
        assert_eq!(sha1.algorithm, ChecksumAlgorithm::Sha1);

        let md5 = Checksum::parse("md5:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa").expect("valid md5");
        assert_eq!(md5.algorithm, ChecksumAlgorithm::Md5);
    }

    #[test]
    fn rejects_unknown_algorithm() {
        assert!(matches!(
            Checksum::parse("sha3:abcd"),
            Err(ChecksumError::UnknownAlgorithm(_))
        ));
    }

    #[test]
    fn rejects_invalid_hex() {
        assert!(matches!(
            Checksum::parse("sha256:zzzz"),
            Err(ChecksumError::InvalidHex(_))
        ));
    }

    #[test]
    fn rejects_wrong_length() {
        assert!(matches!(
            Checksum::parse("sha256:abcd"),
            Err(ChecksumError::WrongLength { .. })
        ));
    }

    #[test]
    fn rejects_missing_separator() {
        assert!(matches!(
            Checksum::parse("sha256"),
            Err(ChecksumError::InvalidFormat { .. })
        ));
    }

    #[test]
    fn verifies_sha256() {
        let checksum = checksum(ChecksumAlgorithm::Sha256, SHA256_HELLO);
        assert!(checksum.verify(b"hello").is_ok());
    }

    #[test]
    fn rejects_mismatch() {
        let checksum = checksum(ChecksumAlgorithm::Sha256, SHA256_HELLO);
        assert!(matches!(
            checksum.verify(b"world"),
            Err(ChecksumError::Mismatch {
                algorithm: ChecksumAlgorithm::Sha256
            })
        ));
    }
}
