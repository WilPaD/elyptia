//! Notificaciones push web (RFC 8030): cifrado del mensaje (RFC 8291, «aes128gcm») y
//! autenticación del servidor con VAPID (RFC 8292). Criptografía en Rust puro (RustCrypto).
//!
//! El navegador entrega una suscripción (dirección del servicio de push + clave pública + secreto);
//! el servidor cifra cada aviso para ese navegador y lo envía firmado con su clave VAPID.

use std::time::Duration;

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes128Gcm, Nonce};
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use base64::Engine;
use hkdf::Hkdf;
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use p256::elliptic_curve::sec1::ToEncodedPoint;
use p256::{PublicKey, SecretKey};
use rand_core::{OsRng, RngCore};
use serde_json::json;
use sha2::Sha256;

/// Clave VAPID del servidor (se genera una vez y se guarda en la base de datos).
#[derive(Clone)]
pub struct Vapid {
    key: SigningKey,
}

impl Vapid {
    pub fn generate() -> Self {
        Vapid { key: SigningKey::random(&mut OsRng) }
    }

    /// Desde los 32 bytes de la clave privada en base64url.
    pub fn from_private(b64: &str) -> Option<Self> {
        let bytes = B64.decode(b64.trim()).ok()?;
        SigningKey::from_slice(&bytes).ok().map(|key| Vapid { key })
    }

    pub fn private_b64(&self) -> String {
        B64.encode(self.key.to_bytes())
    }

    /// Clave pública (punto sin comprimir, 65 bytes) en base64url: la `applicationServerKey`.
    pub fn public_b64(&self) -> String {
        B64.encode(self.key.verifying_key().to_encoded_point(false).as_bytes())
    }

    /// Cabecera `Authorization: vapid t=<JWT>, k=<clave pública>` para un servicio de push.
    pub fn authorization(&self, endpoint: &str, subject: &str) -> Result<String, String> {
        let url = url_origin(endpoint).ok_or("dirección de suscripción no válida")?;
        let header = B64.encode(br#"{"typ":"JWT","alg":"ES256"}"#);
        let exp = chrono::Utc::now().timestamp() + 12 * 3600;
        let claims = B64.encode(json!({ "aud": url, "exp": exp, "sub": subject }).to_string());
        let signing_input = format!("{header}.{claims}");
        let sig: Signature = self.key.sign(signing_input.as_bytes());
        Ok(format!("vapid t={signing_input}.{}, k={}", B64.encode(sig.to_bytes()), self.public_b64()))
    }
}

/// «https://push.example.net» a partir de la dirección completa.
fn url_origin(endpoint: &str) -> Option<String> {
    let (scheme, rest) = endpoint.split_once("://")?;
    let host = rest.split('/').next().filter(|h| !h.is_empty())?;
    Some(format!("{scheme}://{host}"))
}

/// Cifra un mensaje para una suscripción (RFC 8291). `ua_public`: clave `p256dh` del navegador
/// (65 bytes); `auth`: su secreto de 16 bytes. Devuelve el cuerpo listo para enviar.
pub fn encrypt(ua_public: &[u8], auth: &[u8], plaintext: &[u8]) -> Result<Vec<u8>, String> {
    let as_secret = SecretKey::random(&mut OsRng);
    let mut salt = [0u8; 16];
    OsRng.fill_bytes(&mut salt);
    encrypt_with(ua_public, auth, plaintext, &as_secret, &salt)
}

fn encrypt_with(ua_public: &[u8], auth: &[u8], plaintext: &[u8], as_secret: &SecretKey, salt: &[u8; 16]) -> Result<Vec<u8>, String> {
    if auth.len() != 16 {
        return Err("secreto de la suscripción no válido".into());
    }
    // Comprueba que la clave del navegador es un punto de P-256 (RFC 8291 §7).
    let ua_key = PublicKey::from_sec1_bytes(ua_public).map_err(|_| "clave de la suscripción no válida")?;
    if plaintext.len() > 3993 {
        return Err("mensaje demasiado largo".into());
    }
    let as_public = as_secret.public_key().to_encoded_point(false);
    let shared = p256::ecdh::diffie_hellman(as_secret.to_nonzero_scalar(), ua_key.as_affine());

    // IKM = HKDF(salt = auth, ikm = ecdh, info = "WebPush: info\0" || ua_public || as_public)
    let mut key_info = b"WebPush: info\0".to_vec();
    key_info.extend_from_slice(ua_public);
    key_info.extend_from_slice(as_public.as_bytes());
    let mut ikm = [0u8; 32];
    Hkdf::<Sha256>::new(Some(auth), shared.raw_secret_bytes().as_slice())
        .expand(&key_info, &mut ikm)
        .map_err(|_| "HKDF")?;

    // CEK y nonce (RFC 8188)
    let hk = Hkdf::<Sha256>::new(Some(salt), &ikm);
    let mut cek = [0u8; 16];
    let mut nonce = [0u8; 12];
    hk.expand(b"Content-Encoding: aes128gcm\0", &mut cek).map_err(|_| "HKDF")?;
    hk.expand(b"Content-Encoding: nonce\0", &mut nonce).map_err(|_| "HKDF")?;

    // Un solo registro: texto + delimitador 0x02
    let mut record = plaintext.to_vec();
    record.push(2);
    let cipher = Aes128Gcm::new_from_slice(&cek).map_err(|_| "AES")?;
    let ciphertext = cipher
        .encrypt(Nonce::from_slice(&nonce), Payload { msg: &record, aad: b"" })
        .map_err(|_| "no se pudo cifrar")?;

    // Cabecera: salt (16) || rs (4096) || idlen (65) || keyid (clave pública del servidor)
    let mut body = Vec::with_capacity(86 + ciphertext.len());
    body.extend_from_slice(salt);
    body.extend_from_slice(&4096u32.to_be_bytes());
    body.push(65);
    body.extend_from_slice(as_public.as_bytes());
    body.extend_from_slice(&ciphertext);
    Ok(body)
}

/// Resultado de un envío.
pub enum Sent {
    Ok,
    /// La suscripción ya no existe (el navegador la anuló) o no es válida: hay que borrarla.
    Gone(String),
    Failed(String),
}

/// Envía un aviso a una suscripción.
pub fn send(vapid: &Vapid, subject: &str, endpoint: &str, p256dh: &str, auth: &str, payload: &serde_json::Value) -> Sent {
    let (Ok(key), Ok(secret)) = (B64.decode(p256dh.trim_end_matches('=')), B64.decode(auth.trim_end_matches('='))) else {
        return Sent::Gone("claves de la suscripción ilegibles".into());
    };
    let body = match encrypt(&key, &secret, payload.to_string().as_bytes()) {
        Ok(b) => b,
        Err(e) => return Sent::Gone(e),
    };
    let authz = match vapid.authorization(endpoint, subject) {
        Ok(a) => a,
        Err(e) => return Sent::Failed(e),
    };
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .http_status_as_error(false)
        .build()
        .into();
    let res = agent
        .post(endpoint)
        .header("Authorization", &authz)
        .header("Content-Encoding", "aes128gcm")
        .header("Content-Type", "application/octet-stream")
        .header("TTL", "86400")
        .header("Urgency", "high")
        .send(&body[..]);
    match res {
        Ok(mut r) => match r.status().as_u16() {
            200..=299 => Sent::Ok,
            s @ (404 | 410) => Sent::Gone(format!("el servicio de push respondió {s}")),
            s => {
                let detail: String = r.body_mut().read_to_string().unwrap_or_default().chars().take(200).collect();
                Sent::Failed(format!("el servicio de push respondió {s}: {detail}"))
            }
        },
        Err(e) => Sent::Failed(e.to_string()),
    }
}

/// La dirección de una suscripción debe ser HTTPS y no apuntar a la red local (para que nadie
/// use el servidor para hacer peticiones a equipos internos).
pub fn valid_endpoint(endpoint: &str, allow_local: bool) -> bool {
    let Some(rest) = endpoint.strip_prefix("https://").or_else(|| allow_local.then(|| endpoint.strip_prefix("http://")).flatten()) else {
        return false;
    };
    let host = rest.split('/').next().unwrap_or("").split(':').next().unwrap_or("");
    if host.is_empty() {
        return false;
    }
    if allow_local {
        return true;
    }
    if host.eq_ignore_ascii_case("localhost") || host.ends_with(".local") || host.ends_with(".internal") {
        return false;
    }
    match host.trim_matches(['[', ']']).parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(ip)) => !(ip.is_private() || ip.is_loopback() || ip.is_link_local() || ip.is_unspecified()),
        Ok(std::net::IpAddr::V6(ip)) => !(ip.is_loopback() || ip.is_unspecified() || (ip.segments()[0] & 0xfe00) == 0xfc00),
        Err(_) => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::ecdsa::signature::Verifier;
    use p256::ecdsa::VerifyingKey;

    /// Ejemplo del RFC 8291 (§5 y apéndice A).
    #[test]
    fn vector_del_rfc_8291() {
        let d = |s: &str| B64.decode(s).unwrap();
        let ua_public = d("BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4");
        let auth = d("BTBZMqHH6r4Tts7J_aSIgg");
        let as_secret = SecretKey::from_slice(&d("yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw")).unwrap();
        let salt: [u8; 16] = d("DGv6ra1nlYgDCS1FRnbzlw").try_into().unwrap();
        let body = encrypt_with(&ua_public, &auth, b"When I grow up, I want to be a watermelon", &as_secret, &salt).unwrap();
        assert_eq!(
            B64.encode(body),
            "DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIgDll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A_yl95bQpu6cVPTpK4Mqgkf1CXztLVBSt2Ks3oZwbuwXPXLWyouBWLVWGNWQexSgSxsj_Qulcy4a-fN"
        );
    }

    #[test]
    fn rechaza_claves_no_validas() {
        assert!(encrypt(&[4; 65], &[0; 16], b"x").is_err(), "no es un punto de la curva");
        let ok = Vapid::generate().key.verifying_key().to_encoded_point(false);
        assert!(encrypt(ok.as_bytes(), &[0; 10], b"x").is_err(), "secreto corto");
    }

    #[test]
    fn jwt_vapid_firmado() {
        let v = Vapid::generate();
        let again = Vapid::from_private(&v.private_b64()).unwrap();
        assert_eq!(v.public_b64(), again.public_b64());
        assert_eq!(B64.decode(v.public_b64()).unwrap().len(), 65);
        let h = v.authorization("https://fcm.googleapis.com/fcm/send/abc", "mailto:yo@example.org").unwrap();
        let (t, k) = h.strip_prefix("vapid t=").unwrap().split_once(", k=").unwrap();
        assert_eq!(k, v.public_b64());
        let parts: Vec<&str> = t.split('.').collect();
        let claims: serde_json::Value = serde_json::from_slice(&B64.decode(parts[1]).unwrap()).unwrap();
        assert_eq!(claims["aud"], "https://fcm.googleapis.com");
        let key = VerifyingKey::from_sec1_bytes(&B64.decode(k).unwrap()).unwrap();
        let sig = Signature::from_slice(&B64.decode(parts[2]).unwrap()).unwrap();
        key.verify(format!("{}.{}", parts[0], parts[1]).as_bytes(), &sig).unwrap();
    }

    #[test]
    fn direcciones_permitidas() {
        assert!(valid_endpoint("https://fcm.googleapis.com/fcm/send/x", false));
        assert!(valid_endpoint("https://updates.push.services.mozilla.com/wpush/v2/x", false));
        assert!(!valid_endpoint("http://fcm.googleapis.com/x", false));
        assert!(!valid_endpoint("https://192.168.1.10/x", false));
        assert!(!valid_endpoint("https://127.0.0.1:8080/x", false));
        assert!(!valid_endpoint("https://localhost/x", false));
        assert!(valid_endpoint("http://127.0.0.1:9/x", true));
    }
}
