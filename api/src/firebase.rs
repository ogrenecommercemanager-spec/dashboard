// Only the explicitly selected loopback emulator accepts unsigned test tokens.
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use jsonwebtoken::{decode, decode_header, jwk::JwkSet, Algorithm, DecodingKey, Validation};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::Mutex;
use Failure::*;

const DEMO: &str = "demo-oem-031";
const KEYS: &str =
    "https://www.googleapis.com/service_accounts/v1/jwk/securetoken@system.gserviceaccount.com";
#[derive(Clone)]
pub struct Verifier {
    client: reqwest::Client,
    project: String,
    cache: Arc<Mutex<Option<(Instant, JwkSet)>>>,
}
#[derive(Debug)]
pub(crate) enum Failure {
    Invalid,
    Unavailable,
}
#[derive(serde::Deserialize)]
struct Claims {
    sub: String,
    iss: String,
    aud: String,
    exp: u64,
    iat: u64,
    auth_time: u64,
    email: Option<String>,
    #[serde(default)]
    email_verified: bool,
}

impl Verifier {
    pub fn new(project: String) -> Result<Self, &'static str> {
        if project.is_empty()
            || !project
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        {
            return Err("invalid Firebase project");
        }
        let client = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(4))
            .build()
            .map_err(|_| "HTTP initialization failed")?;
        Ok(Self {
            client,
            project,
            cache: Default::default(),
        })
    }
    async fn key(&self, kid: &str) -> Result<DecodingKey, Failure> {
        let mut cache = self.cache.lock().await;
        if cache
            .as_ref()
            .is_none_or(|(until, _)| Instant::now() >= *until)
        {
            let _timer = crate::telemetry::stage(crate::telemetry::Stage::External);
            let response = self
                .client
                .get(KEYS)
                .send()
                .await
                .and_then(|r| r.error_for_status())
                .map_err(|_| Unavailable)?;
            let seconds = response
                .headers()
                .get("cache-control")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| {
                    v.split(',')
                        .find_map(|s| s.trim().strip_prefix("max-age=")?.parse::<u64>().ok())
                })
                .unwrap_or(0);
            let keys = response.json::<JwkSet>().await.map_err(|_| Unavailable)?;
            *cache = Some((
                Instant::now() + Duration::from_secs(seconds.min(3600)),
                keys,
            ));
        }
        let key = cache
            .as_ref()
            .and_then(|(_, keys)| keys.find(kid))
            .ok_or(Invalid)?;
        DecodingKey::from_jwk(key).map_err(|_| Invalid)
    }
    pub(crate) async fn verify(
        &self,
        token: &str,
    ) -> Result<(String, &'static str, Option<String>, bool), Failure> {
        let issuer = format!("https://securetoken.google.com/{}", self.project);
        let demo = self.project == DEMO;
        let claims: Claims = if demo {
            let mut parts = token.split('.');
            let decode_part = |part: &str| URL_SAFE_NO_PAD.decode(part).map_err(|_| Invalid);
            let header: serde_json::Value =
                serde_json::from_slice(&decode_part(parts.next().ok_or(Invalid)?)?)
                    .map_err(|_| Invalid)?;
            if header["alg"] != "none" {
                return Err(Invalid);
            }
            let payload = decode_part(parts.next().ok_or(Invalid)?)?;
            if parts.next() != Some("") || parts.next().is_some() {
                return Err(Invalid);
            }
            serde_json::from_slice(&payload).map_err(|_| Invalid)?
        } else {
            let header = decode_header(token).map_err(|_| Invalid)?;
            if header.alg != Algorithm::RS256 {
                return Err(Invalid);
            }
            let key = self.key(&header.kid.ok_or(Invalid)?).await?;
            let mut rules = Validation::new(Algorithm::RS256);
            rules.set_audience(&[&self.project]);
            rules.set_issuer(&[&issuer]);
            rules.leeway = 0;
            decode::<Claims>(token, &key, &rules)
                .map_err(|_| Invalid)?
                .claims
        };
        let now = jsonwebtoken::get_current_timestamp();
        if claims.iss != issuer
            || claims.aud != self.project
            || claims.exp <= now
            || claims.iat > now
            || claims.auth_time > now
            || claims.sub.is_empty()
            || claims.sub.len() > 128
            || claims.sub.contains('\0')
        {
            return Err(Invalid);
        }
        if demo {
            let _timer = crate::telemetry::stage(crate::telemetry::Stage::External);
            let endpoint = "http://127.0.0.1:19099/identitytoolkit.googleapis.com/v1/accounts:lookup?key=demo-only";
            let res = self
                .client
                .post(endpoint)
                .json(&serde_json::json!({"idToken":token}))
                .send()
                .await
                .map_err(|_| Unavailable)?;
            if res.status().is_server_error() {
                return Err(Unavailable);
            }
            if !res.status().is_success() {
                return Err(Invalid);
            }
            let data = res
                .json::<serde_json::Value>()
                .await
                .map_err(|_| Unavailable)?;
            if (claims.email_verified && data["users"][0]["emailVerified"] != true)
                || data["users"][0]["email"].as_str() != claims.email.as_deref()
            {
                return Err(Invalid);
            }
            if data["users"][0]["localId"] != claims.sub || data["users"][0]["disabled"] == true {
                return Err(Invalid);
            }
        }
        Ok((
            if demo {
                claims.sub
            } else {
                format!("{}:{}", self.project, claims.sub)
            },
            if demo {
                "firebase-emulator"
            } else {
                "firebase"
            },
            claims.email.map(|e| e.trim().to_ascii_lowercase()),
            claims.email_verified,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jsonwebtoken::{encode, EncodingKey, Header};
    use serde_json::json;
    use std::io::Write;
    use std::process::{Command, Stdio};

    #[tokio::test]
    async fn signed_identity_requires_trusted_key_project_and_current_claims() {
        let verifier = Verifier::new("synthetic-project".into()).unwrap();
        // Generate a disposable key in memory. genrsa defaults to exponent 65537.
        let key = Command::new("openssl")
            .args(["genrsa", "2048"])
            .output()
            .expect("the Firebase signature test requires openssl on PATH");
        assert!(key.status.success());
        let mut rsa = Command::new("openssl")
            .args(["rsa", "-noout", "-modulus"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        rsa.stdin.take().unwrap().write_all(&key.stdout).unwrap();
        let output = rsa.wait_with_output().unwrap();
        assert!(output.status.success());
        let hex = std::str::from_utf8(&output.stdout)
            .unwrap()
            .trim()
            .strip_prefix("Modulus=")
            .unwrap();
        assert_eq!(hex.len(), 512);
        let modulus: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect();
        let public = json!({"keys":[{
            "kty":"RSA","kid":"test","alg":"RS256","use":"sig",
            "n":URL_SAFE_NO_PAD.encode(modulus),
            "e":URL_SAFE_NO_PAD.encode([1, 0, 1])
        }]});
        *verifier.cache.lock().await = Some((
            Instant::now() + Duration::from_secs(60),
            serde_json::from_value(public).unwrap(),
        ));
        let signing = EncodingKey::from_rsa_pem(&key.stdout).unwrap();
        let mut header = Header::new(Algorithm::RS256);
        header.kid = Some("test".into());
        let now = jsonwebtoken::get_current_timestamp();
        let claims = json!({"iss":"https://securetoken.google.com/synthetic-project",
            "aud":"synthetic-project","sub":"test-owner","exp":now+300,"iat":now,"auth_time":now});
        let signed = encode(&header, &claims, &signing).unwrap();
        let verified = verifier.verify(&signed).await.unwrap();
        assert_eq!(
            verified,
            (
                "synthetic-project:test-owner".into(),
                "firebase",
                None,
                false
            )
        );
        for (field, value) in [
            ("exp", json!(now - 1)),
            ("aud", json!("foreign")),
            ("iss", json!("wrong")),
            ("iat", json!(now + 60)),
            ("auth_time", json!(now + 60)),
            ("sub", json!("")),
        ] {
            let mut bad = claims.clone();
            bad[field] = value;
            assert!(matches!(
                verifier
                    .verify(&encode(&header, &bad, &signing).unwrap())
                    .await,
                Err(Invalid)
            ));
        }
        let mut parts: Vec<_> = signed.split('.').collect();
        parts[2] = "AA";
        assert!(matches!(
            verifier.verify(&parts.join(".")).await,
            Err(Invalid)
        ));
        assert!(matches!(
            verifier.verify("eyJhbGciOiJub25lIn0.e30.").await,
            Err(Invalid)
        ));
        header.kid = Some("unknown".into());
        assert!(matches!(
            verifier
                .verify(&encode(&header, &claims, &signing).unwrap())
                .await,
            Err(Invalid)
        ));
    }
}
