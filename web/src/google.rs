use super::*;
use jsonwebtoken::{decode, decode_header, jwk::JwkSet, Algorithm, DecodingKey, Validation};
use std::time::Duration;

pub const SCHEMA:&str="
 CREATE TABLE IF NOT EXISTS pending_coverage(
   recipient TEXT PRIMARY KEY, cells TEXT NOT NULL, expires INTEGER NOT NULL);
 CREATE TABLE IF NOT EXISTS google_accounts(
   subject TEXT PRIMARY KEY, uid INTEGER UNIQUE NOT NULL REFERENCES users ON DELETE CASCADE);
 CREATE TABLE IF NOT EXISTS google_challenges(
   nonce TEXT PRIMARY KEY, browser TEXT NOT NULL, session TEXT NOT NULL, expires INTEGER NOT NULL);";

fn client() -> Option<String> {
    std::env::var("TILERUN_GOOGLE_CLIENT_ID")
        .ok()
        .filter(|id| id.ends_with(".apps.googleusercontent.com"))
}

fn start(c: &Connection, session: &str, link: bool) -> Result<Response> {
    let Some(id) = client() else {
        return Ok(fail(503, "Google sign-in is unavailable"));
    };
    let browser = secret();
    let nonce = secret();
    c.execute(
        "INSERT INTO google_challenges VALUES(?,?,?,unixepoch()+600)",
        params![nonce, hash(&browser), if link { session } else { "" }],
    )?;
    Ok(([(header::SET_COOKIE,format!("__Secure-tr-google={browser}; Secure; HttpOnly; SameSite=Strict; Path=/tilerun/api/; Max-Age=600"))],Json(json!({"client":id,"nonce":nonce}))).into_response())
}

// Cache only Google's public keys. Never take a key URL from a token.
fn key(kid: &str) -> Result<DecodingKey> {
    static KEYS: Mutex<Option<(Instant, JwkSet)>> = Mutex::new(None);
    let mut cache = KEYS.lock().map_err(|_| "keys")?;
    if cache
        .as_ref()
        .is_none_or(|(until, _)| *until <= Instant::now())
    {
        let response = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(6))
            .build()?
            .get("https://www.googleapis.com/oauth2/v3/certs")
            .send()?
            .error_for_status()?;
        let age = header_str(response.headers(), "cache-control")
            .split(',')
            .find_map(|p| p.trim().strip_prefix("max-age=")?.parse::<u64>().ok())
            .unwrap_or(300)
            .min(3600);
        *cache = Some((Instant::now() + Duration::from_secs(age), response.json()?));
    }
    let jwk = cache
        .as_ref()
        .and_then(|(_, set)| set.find(kid))
        .ok_or("key")?;
    Ok(DecodingKey::from_jwk(jwk)?)
}
fn verify(token: &str, nonce: &str) -> Result<(String, Option<String>)> {
    let id = client().ok_or("disabled")?;
    let header = decode_header(token)?;
    if header.alg != Algorithm::RS256 {
        return Err("algorithm".into());
    }
    let public = key(header.kid.as_deref().ok_or("key id")?)?;
    verify_with_key(token, nonce, &id, &public)
}

fn verify_with_key(
    token: &str,
    nonce: &str,
    id: &str,
    public: &DecodingKey,
) -> Result<(String, Option<String>)> {
    let mut policy = Validation::new(Algorithm::RS256);
    policy.set_audience(&[&id]);
    policy.set_issuer(&["accounts.google.com", "https://accounts.google.com"]);
    policy.set_required_spec_claims(&["exp", "aud", "iss", "sub"]);
    policy.leeway = 0;
    let claims = decode::<Value>(token, public, &policy)?.claims;
    let sub = arg(&claims, "sub");
    if sub.is_empty()
        || claims["nonce"] != nonce
        || claims["aud"] != id
        || (!claims["azp"].is_null() && claims["azp"] != id)
    {
        return Err("claims".into());
    }
    // Only Google-hosted Gmail addresses can claim an admin-staged import.
    // Account identity always remains the stable Google subject.
    let email = arg(&claims, "email").to_ascii_lowercase();
    let recipient = (claims["email_verified"] == true && email.ends_with("@gmail.com"))
        .then(|| hash(&format!("coverage:{email}")));
    Ok((hash(&format!("google:{sub}")), recipient))
}

fn claim(tx: &rusqlite::Transaction, u: i64, recipient: &str) -> Result<()> {
    let cells: Option<String> = tx.query_row(
        "DELETE FROM pending_coverage WHERE recipient=? AND expires>unixepoch() RETURNING cells",
        [recipient], |r| r.get(0)
    ).optional()?;
    if let Some(data) = cells {
        merge_cells(tx, u, &serde_json::from_str(&data)?)?;
    }
    Ok(())
}

fn resolve(c: &Connection, subject: &str, link: Option<i64>) -> Result<Option<i64>> {
    let found = c
        .query_row(
            "SELECT uid FROM google_accounts WHERE subject=?",
            [subject],
            |r| r.get::<_, i64>(0),
        )
        .optional()?;
    if let Some(u) = found {
        return Ok(if link.is_none_or(|id| id == u) {
            Some(u)
        } else {
            None
        });
    }
    let u = match link {
        Some(u) => u,
        None => {
            // A reserved namespace prevents collision with password usernames.
            c.execute(
                "INSERT INTO users(name,digest) VALUES(?,NULL)",
                [format!("runner.{}", &secret()[..12])],
            )?;
            c.last_insert_rowid()
        }
    };
    let added = c.execute(
        "INSERT OR IGNORE INTO google_accounts VALUES(?,?)",
        params![subject, u],
    )?;
    Ok((added == 1).then_some(u))
}

pub fn handle(
    c: &mut Connection,
    h: &HeaderMap,
    action: &str,
    v: &Value,
    session: &str,
) -> Result<Response> {
    let link = v["link"] == true;
    let uid = c
        .query_row(
            "SELECT uid FROM sessions WHERE token=? AND expires>unixepoch()",
            [session],
            |r| r.get::<_, i64>(0),
        )
        .optional()?;
    if uid.is_some() != link {
        return Ok(fail(409, "Session changed. Reload this page."));
    }
    if action == "google-start" {
        return start(c, session, link);
    }
    let nonce = arg(v, "nonce");
    let browser = hash(cookie_value(h, "__Secure-tr-google="));
    let n=c.execute("DELETE FROM google_challenges WHERE nonce=? AND browser=? AND session=? AND expires>unixepoch()",params![nonce,browser,if link{session}else{""}])?;
    if n != 1 {
        return Ok(fail(401, "Google sign-in expired. Please try again."));
    }
    let Ok((subject, recipient)) = verify(arg(v, "credential"), nonce) else {
        return Ok(fail(
            401,
            "Google sign-in could not be verified. Please try again.",
        ));
    };
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let Some(u) = resolve(&tx, &subject, uid)? else {
        return Ok(fail(
            409,
            "That Google account or Tile Run account is already linked.",
        ));
    };
    if let Some(recipient) = recipient {
        claim(&tx, u, &recipient)?;
    }
    let response = issue_session(&tx, u)?;
    if link {
        tx.execute("DELETE FROM sessions WHERE token=?", [session])?;
    }
    tx.commit()?;
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn private_import() -> Result<()> {
        let mut c = Connection::open_in_memory()?;
        initialize(&c)?;
        c.execute_batch(
            r#"INSERT INTO users(id,name) VALUES(1,'one'),(2,'two');
            INSERT INTO pending_coverage VALUES('owner','["8/8","p8/8"]',unixepoch()+60);
            INSERT INTO cells VALUES(1,0,8,8);"#,
        )?;
        let tx = c.transaction()?;
        claim(&tx, 2, "other")?;
        claim(&tx, 1, "owner")?;
        claim(&tx, 2, "owner")?;
        tx.commit()?;
        assert_eq!(
            c.query_row("SELECT count(*) FROM cells WHERE uid=1", [], |r| r
                .get::<_, i64>(0))?,
            2
        );
        assert_eq!(
            c.query_row("SELECT count(*) FROM cells WHERE uid=2", [], |r| r
                .get::<_, i64>(0))?,
            0
        );
        Ok(())
    }

    #[test]
    fn signed_claims() -> Result<()> {
        use jsonwebtoken::{encode, EncodingKey, Header};
        use rsa::{
            pkcs1::{EncodeRsaPrivateKey, EncodeRsaPublicKey},
            RsaPrivateKey, RsaPublicKey,
        };
        let private = RsaPrivateKey::new(&mut OsRng, 2048)?;
        let public =
            DecodingKey::from_rsa_der(RsaPublicKey::from(&private).to_pkcs1_der()?.as_bytes());
        let key = EncodingKey::from_rsa_der(private.to_pkcs1_der()?.as_bytes());
        let sign = |claims: &Value| encode(&Header::new(Algorithm::RS256), claims, &key);
        let claims = json!({"iss":"https://accounts.google.com","sub":"123","aud":"tile","nonce":"challenge","exp":jsonwebtoken::get_current_timestamp()+600});
        let verify =
            |claims: &Value| verify_with_key(&sign(claims).unwrap(), "challenge", "tile", &public);
        assert_eq!(verify(&claims)?, (hash("google:123"), None));
        let mut verified = claims.clone();
        verified["email"] = json!("Example@gmail.com");
        assert_eq!(verify(&verified)?.1, None);
        verified["email_verified"] = json!(true);
        assert_eq!(
            verify(&verified)?.1,
            Some(hash("coverage:example@gmail.com"))
        );
        verified["email"] = json!("example@example.com");
        assert_eq!(verify(&verified)?.1, None);
        for (field, value) in [
            ("iss", json!("invalid")),
            ("aud", json!("other")),
            ("exp", json!(1)),
            ("nonce", json!("wrong")),
            ("azp", json!("other")),
            ("sub", json!("")),
        ] {
            let mut invalid = claims.clone();
            invalid[field] = value;
            assert!(verify(&invalid).is_err());
        }
        Ok(())
    }

    #[test]
    fn identity_lifecycle() -> Result<()> {
        let c = Connection::open_in_memory()?;
        c.execute_batch("PRAGMA foreign_keys=ON; CREATE TABLE users(id INTEGER PRIMARY KEY,name TEXT UNIQUE,digest TEXT);INSERT INTO users VALUES(1,'one','a'),(2,'two','b');")?;
        c.execute_batch(SCHEMA)?;
        assert_eq!(resolve(&c, "a", Some(1))?, Some(1));
        assert_eq!(resolve(&c, "a", None)?, Some(1));
        assert_eq!(resolve(&c, "a", Some(2))?, None);
        assert_eq!(resolve(&c, "b", Some(1))?, None);
        let u = resolve(&c, "b", None)?.unwrap();
        assert!(u > 2);
        assert_eq!(resolve(&c, "b", None)?, Some(u));
        c.execute("DELETE FROM users WHERE id=1", [])?;
        assert_eq!(resolve(&c, "a", Some(2))?, Some(2));
        Ok(())
    }
}
