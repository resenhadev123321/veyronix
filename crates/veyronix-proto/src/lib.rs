use anyhow::{anyhow, Result};
use argon2::{
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use chacha20poly1305::{
    aead::{Aead, KeyInit},
    ChaCha20Poly1305, Nonce,
};
use ed25519_dalek::{Signature, Signer, SigningKey, Verifier, VerifyingKey};
use rand::rngs::OsRng;
use serde::{Deserialize, Serialize};
use x25519_dalek::{EphemeralSecret, PublicKey as X25519PublicKey};

/// Default TCP/QUIC session port (aligned with remote-desktop conventions).
pub const DEFAULT_PORT: u16 = 7070;
/// Default UDP LAN discovery broadcast/multicast port.
pub const DISCOVERY_PORT: u16 = 6568;
/// Protocol version tag.
pub const PROTOCOL_VERSION: u16 = 1;

/// Access level granted by the host user in the accept popup.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum AccessLevel {
    Denied,
    Normal,
    Admin,
}

/// Granular session permissions.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct SessionPermissions {
    pub allow_control: bool,
    pub allow_clipboard: bool,
    pub allow_file_transfer: bool,
    pub allow_audio: bool,
    pub allow_window_mgmt: bool,
    pub admin_access: bool,
}

impl Default for SessionPermissions {
    fn default() -> Self {
        Self {
            allow_control: true,
            allow_clipboard: true,
            allow_file_transfer: true,
            allow_audio: true,
            allow_window_mgmt: true,
            admin_access: false,
        }
    }
}

/// Persistent Ed25519 node identity.
#[derive(Clone)]
pub struct NodeIdentity {
    pub signing_key: SigningKey,
    pub veyronix_id: String,
    pub fingerprint: String,
}

impl NodeIdentity {
    /// Generate a fresh random Ed25519 identity.
    pub fn generate() -> Self {
        let signing_key = SigningKey::generate(&mut OsRng);
        Self::from_signing_key(signing_key)
    }

    /// Load from 32-byte secret key seed.
    pub fn from_seed(seed: [u8; 32]) -> Self {
        let signing_key = SigningKey::from_bytes(&seed);
        Self::from_signing_key(signing_key)
    }

    fn from_signing_key(signing_key: SigningKey) -> Self {
        let verifying = signing_key.verifying_key();
        let hash = blake3::hash(verifying.as_bytes());
        let bytes = hash.as_bytes();
        // Derive a deterministic 9-digit human-friendly ID (100_000_000 .. 999_999_999).
        let raw = u64::from_le_bytes(bytes[0..8].try_into().unwrap());
        let id_num = 100_000_000 + (raw % 900_000_000);
        let veyronix_id = format!("{:09}", id_num);
        let fingerprint = hex::encode(&bytes[0..8]);
        Self {
            signing_key,
            veyronix_id,
            fingerprint,
        }
    }

    pub fn verifying_key_bytes(&self) -> [u8; 32] {
        self.signing_key.verifying_key().to_bytes()
    }

    pub fn formatted_id(&self) -> String {
        let b = self.veyronix_id.as_bytes();
        if b.len() == 9 {
            format!(
                "{} {} {}",
                &self.veyronix_id[0..3],
                &self.veyronix_id[3..6],
                &self.veyronix_id[6..9]
            )
        } else {
            self.veyronix_id.clone()
        }
    }
}

/// Hash an unattended-access password using Argon2id.
pub fn hash_password(password: &str) -> Result<String> {
    let salt = SaltString::generate(&mut OsRng);
    let argon2 = Argon2::default();
    let hash = argon2
        .hash_password(password.as_bytes(), &salt)
        .map_err(|e| anyhow!("argon2 hash error: {e}"))?;
    Ok(hash.to_string())
}

/// Verify an unattended-access password against an Argon2id PHC string.
pub fn verify_password(password: &str, phc_hash: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(phc_hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

/// Unencrypted handshake hello exchanged before switching to ChaCha20-Poly1305.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HandshakeHello {
    pub protocol_version: u16,
    pub veyronix_id: String,
    pub device_name: String,
    pub platform: String,
    pub ed25519_pubkey: [u8; 32],
    pub x25519_ephemeral: [u8; 32],
    /// Ed25519 signature over (protocol_version || veyronix_id || x25519_ephemeral).
    pub signature: Vec<u8>,
}

impl HandshakeHello {
    pub fn build(
        identity: &NodeIdentity,
        device_name: String,
        platform: String,
    ) -> (Self, EphemeralSecret) {
        let secret = EphemeralSecret::random_from_rng(OsRng);
        let pubkey = X25519PublicKey::from(&secret);
        let payload = Self::signing_payload(
            PROTOCOL_VERSION,
            &identity.veyronix_id,
            pubkey.as_bytes(),
        );
        let sig: Signature = identity.signing_key.sign(&payload);
        let hello = Self {
            protocol_version: PROTOCOL_VERSION,
            veyronix_id: identity.veyronix_id.clone(),
            device_name,
            platform,
            ed25519_pubkey: identity.verifying_key_bytes(),
            x25519_ephemeral: *pubkey.as_bytes(),
            signature: sig.to_bytes().to_vec(),
        };
        (hello, secret)
    }

    pub fn verify(&self) -> Result<()> {
        if self.protocol_version != PROTOCOL_VERSION {
            return Err(anyhow!(
                "unsupported protocol version {}",
                self.protocol_version
            ));
        }
        let vk = VerifyingKey::from_bytes(&self.ed25519_pubkey)
            .map_err(|e| anyhow!("invalid ed25519 pubkey: {e}"))?;
        let sig_bytes: [u8; 64] = self
            .signature
            .as_slice()
            .try_into()
            .map_err(|_| anyhow!("invalid signature length"))?;
        let sig = Signature::from_bytes(&sig_bytes);
        let payload = Self::signing_payload(
            self.protocol_version,
            &self.veyronix_id,
            &self.x25519_ephemeral,
        );
        vk.verify(&payload, &sig)
            .map_err(|e| anyhow!("handshake signature verification failed: {e}"))
    }

    fn signing_payload(version: u16, id: &str, x25519: &[u8; 32]) -> Vec<u8> {
        let mut out = Vec::with_capacity(2 + id.len() + 32);
        out.extend_from_slice(&version.to_le_bytes());
        out.extend_from_slice(id.as_bytes());
        out.extend_from_slice(x25519);
        out
    }
}

/// Symmetric AEAD session cipher derived from X25519 shared secret + BLAKE3 key derivation.
pub struct SessionCipher {
    cipher: ChaCha20Poly1305,
    send_counter: u64,
    recv_counter: u64,
}

impl SessionCipher {
    pub fn from_x25519(
        local_secret: EphemeralSecret,
        remote_pub: [u8; 32],
        is_initiator: bool,
    ) -> Self {
        let remote = X25519PublicKey::from(remote_pub);
        let shared = local_secret.diffie_hellman(&remote);
        let mut hasher = blake3::Hasher::new_derive_key("veyronix-session-v1");
        hasher.update(shared.as_bytes());
        let key_bytes = hasher.finalize();
        let cipher = ChaCha20Poly1305::new_from_slice(key_bytes.as_bytes()).unwrap();
        let _ = is_initiator;
        Self {
            cipher,
            send_counter: 1,
            recv_counter: 1,
        }
    }

    pub fn encrypt(&mut self, plaintext: &[u8]) -> Result<Vec<u8>> {
        let mut nonce_bytes = [0u8; 12];
        nonce_bytes[4..12].copy_from_slice(&self.send_counter.to_le_bytes());
        self.send_counter += 1;
        let nonce = Nonce::from_slice(&nonce_bytes);
        self.cipher
            .encrypt(nonce, plaintext)
            .map_err(|e| anyhow!("encrypt error: {e}"))
    }

    pub fn decrypt(&mut self, ciphertext: &[u8]) -> Result<Vec<u8>> {
        let mut nonce_bytes = [0u8; 12];
        nonce_bytes[4..12].copy_from_slice(&self.recv_counter.to_le_bytes());
        self.recv_counter += 1;
        let nonce = Nonce::from_slice(&nonce_bytes);
        self.cipher
            .decrypt(nonce, ciphertext)
            .map_err(|e| anyhow!("decrypt error: {e}"))
    }

    pub fn split(self) -> (SendCipher, RecvCipher) {
        (
            SendCipher {
                cipher: self.cipher.clone(),
                counter: self.send_counter,
            },
            RecvCipher {
                cipher: self.cipher,
                counter: self.recv_counter,
            },
        )
    }
}

pub struct SendCipher {
    cipher: ChaCha20Poly1305,
    counter: u64,
}

impl SendCipher {
    pub fn encrypt(&mut self, plaintext: &[u8]) -> Result<Vec<u8>> {
        let mut nonce_bytes = [0u8; 12];
        nonce_bytes[4..12].copy_from_slice(&self.counter.to_le_bytes());
        self.counter += 1;
        let nonce = Nonce::from_slice(&nonce_bytes);
        self.cipher
            .encrypt(nonce, plaintext)
            .map_err(|e| anyhow!("encrypt error: {e}"))
    }
}

pub struct RecvCipher {
    cipher: ChaCha20Poly1305,
    counter: u64,
}

impl RecvCipher {
    pub fn decrypt(&mut self, ciphertext: &[u8]) -> Result<Vec<u8>> {
        let mut nonce_bytes = [0u8; 12];
        nonce_bytes[4..12].copy_from_slice(&self.counter.to_le_bytes());
        self.counter += 1;
        let nonce = Nonce::from_slice(&nonce_bytes);
        self.cipher
            .decrypt(nonce, ciphertext)
            .map_err(|e| anyhow!("decrypt error: {e}"))
    }
}

/// Encrypted application-layer wire messages.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum WireMessage {
    AuthRequest {
        password: Option<String>,
        requested_permissions: SessionPermissions,
    },
    AuthResponse {
        accepted: bool,
        access_level: AccessLevel,
        reason: Option<String>,
        granted_permissions: SessionPermissions,
    },
    VideoFrame {
        width: u32,
        height: u32,
        is_keyframe: bool,
        /// Zstd-compressed RGBA8 buffer or dirty-tile stream.
        payload: Vec<u8>,
    },
    InputEvent(RemoteInputEvent),
    ClipboardText(String),
    FileChunk {
        transfer_id: u64,
        file_name: String,
        total_size: u64,
        offset: u64,
        data: Vec<u8>,
        eof: bool,
    },
    AudioChunk {
        sample_rate: u32,
        channels: u16,
        /// LZ4-compressed interleaved f32/i16 PCM samples.
        payload: Vec<u8>,
    },
    Ping(u64),
    Pong(u64),
    Disconnect(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum RemoteInputEvent {
    MouseMove { norm_x: f32, norm_y: f32 },
    MouseButton { button: MouseBtn, pressed: bool },
    MouseScroll { delta_x: i32, delta_y: i32 },
    Key { key_name: String, pressed: bool },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum MouseBtn {
    Left,
    Right,
    Middle,
}

/// UDP LAN discovery beacon.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiscoveryBeacon {
    pub veyronix_id: String,
    pub device_name: String,
    pub platform: String,
    pub port: u16,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_generates_9_digit_id_and_verifies_handshake() {
        let alice = NodeIdentity::generate();
        let bob = NodeIdentity::generate();
        assert_eq!(alice.veyronix_id.len(), 9);
        assert!(alice.veyronix_id.chars().all(|c| c.is_ascii_digit()));

        let (hello_a, sec_a) =
            HandshakeHello::build(&alice, "alice-pc".into(), "linux".into());
        let (hello_b, sec_b) =
            HandshakeHello::build(&bob, "bob-win".into(), "windows".into());

        hello_a.verify().unwrap();
        hello_b.verify().unwrap();

        let mut c_a = SessionCipher::from_x25519(sec_a, hello_b.x25519_ephemeral, true);
        let mut c_b = SessionCipher::from_x25519(sec_b, hello_a.x25519_ephemeral, false);

        let ct = c_a.encrypt(b"veyronix-test-frame").unwrap();
        let pt = c_b.decrypt(&ct).unwrap();
        assert_eq!(pt, b"veyronix-test-frame");
    }

    #[test]
    fn argon2_password_roundtrip() {
        let hash = hash_password("s3cr3t-veyronix").unwrap();
        assert!(verify_password("s3cr3t-veyronix", &hash));
        assert!(!verify_password("wrong", &hash));
    }
}
