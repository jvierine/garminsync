//! One encrypted refresh grant per athlete. Keep only the simplified replay path in private history.
use super::*;
use reqwest::blocking::Client;
use std::collections::HashSet;
use std::time::Duration;

pub const SCHEMA:&str="CREATE TABLE IF NOT EXISTS strava_states(state TEXT PRIMARY KEY,session TEXT REFERENCES sessions(token) ON DELETE CASCADE,expires INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS strava_links(
 uid INTEGER PRIMARY KEY REFERENCES users ON DELETE CASCADE,
 athlete INTEGER UNIQUE NOT NULL, grant BLOB NOT NULL,
 due INTEGER NOT NULL DEFAULT 0, synced INTEGER, runs INTEGER DEFAULT 0,
 added INTEGER DEFAULT 0, error TEXT);
CREATE TABLE IF NOT EXISTS strava_seen(
 uid INTEGER REFERENCES strava_links(uid) ON DELETE CASCADE,
 activity INTEGER, PRIMARY KEY(uid,activity));
CREATE TABLE IF NOT EXISTS strava_restore(
 uid INTEGER REFERENCES strava_links(uid) ON DELETE CASCADE,
 activity INTEGER, PRIMARY KEY(uid,activity));";
fn setting(name: &str) -> Option<String> {
    if let Ok(dir) = std::env::var("CREDENTIALS_DIRECTORY") {
        let path = std::path::Path::new(&dir).join("strava");
        if path.exists() {
            let values: Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
            return values[name].as_str().map(String::from);
        }
    }
    std::env::var(name).ok()
}
fn config() -> Option<(String, String)> {
    let id = setting("PIKOS_STRAVA_CLIENT_ID")?;
    let key = setting("PIKOS_STRAVA_CLIENT_SECRET")?;
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) || key.is_empty() {
        return None;
    }
    Some((id, key))
}
pub fn enabled() -> bool {
    config().is_some() && vault_key().is_ok()
}
fn hits(points: &[Value], keys: &mut HashSet<String>) {
    for p in points {
        let (Some(lat), Some(lon)) = (p[0].as_f64(), p[1].as_f64()) else {
            continue;
        };
        if lat.abs() >= 85.0511 || lon.abs() >= 180.0 || lat == 0.0 && lon == 0.0 {
            continue;
        }
        let x = ((lon + 180.0) * 131072.0 / 360.0).floor() as u32;
        let y = ((1.0 - lat.to_radians().tan().asinh() / std::f64::consts::PI) * 65536.0).floor()
            as u32;
        keys.insert(format!("{x}/{y}"));
        keys.insert(format!("p{}/{}", x / 8 * 8, y / 8 * 8));
    }
}

use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
fn vault_key() -> Result<LessSafeKey> {
    use base64::{engine::general_purpose::STANDARD, Engine};
    let bytes = STANDARD.decode(setting("PIKOS_STRAVA_KEY").ok_or("missing key")?)?;
    Ok(LessSafeKey::new(
        UnboundKey::new(&AES_256_GCM, &bytes).map_err(|_| "key")?,
    ))
}
fn seal(k: &LessSafeKey, u: i64, grant: &str) -> Result<Vec<u8>> {
    let mut nonce = [0; 12];
    OsRng.fill_bytes(&mut nonce);
    let mut b = grant.as_bytes().to_vec();
    k.seal_in_place_append_tag(
        Nonce::assume_unique_for_key(nonce),
        Aad::from(u.to_be_bytes()),
        &mut b,
    )
    .map_err(|_| "seal")?;
    b.extend(nonce);
    Ok(b)
}
fn open(k: &LessSafeKey, u: i64, mut b: Vec<u8>) -> Result<String> {
    let cut = b.len().checked_sub(12).ok_or("grant")?;
    let (buf, n) = b.split_at_mut(cut);
    let raw = k
        .open_in_place(
            Nonce::try_assume_unique_for_key(n).map_err(|_| "nonce")?,
            Aad::from(u.to_be_bytes()),
            buf,
        )
        .map_err(|_| "grant")?;
    Ok(String::from_utf8(raw.to_vec())?)
}
pub fn status(c: &Connection, u: i64) -> Result<Option<Value>> {
    Ok(c.query_row("SELECT synced,runs,added,error FROM strava_links WHERE uid=?",[u],|r|Ok(json!({"synced":r.get::<_,Option<i64>>(0)?,"runs":r.get::<_,i64>(1)?,"added":r.get::<_,i64>(2)?,"error":r.get::<_,Option<String>>(3)?}))).optional()?)
}
fn client() -> Result<Client> {
    Ok(Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(12))
        .build()?)
}
fn refresh(reply: &Value) -> Result<&str> {
    reply["refresh_token"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or("missing refresh grant".into())
}
pub fn handle(
    c: &mut Connection,
    u: i64,
    session: &str,
    action: &str,
    v: &Value,
) -> Result<Response> {
    if action == "strava-disconnect" {
        let tx = c.transaction()?;
        tx.execute(
            "DELETE FROM activities WHERE uid=? AND source='Strava'",
            [u],
        )?;
        tx.execute("DELETE FROM strava_links WHERE uid=?", [u])?;
        tx.execute(
            "DELETE FROM strava_states WHERE session IN (SELECT token FROM sessions WHERE uid=?)",
            [u],
        )?;
        tx.commit()?;
        return Ok(Json(json!({"ok":true})).into_response());
    }
    let (Some((id, key)), Ok(k)) = (config(), vault_key()) else {
        return Ok(fail(503, "Strava is not configured"));
    };
    if action == "strava-start" {
        let state = secret();
        c.execute(
            "INSERT INTO strava_states VALUES(?,?,unixepoch()+600)",
            params![hash(&state), session],
        )?;
        return Ok(Json(json!({"url":format!("https://www.strava.com/oauth/authorize?client_id={id}&redirect_uri=https%3A%2F%2Fpikos.org%2Ftilerun%2F&response_type=code&scope=activity%3Aread&state={state}")})).into_response());
    }
    let n = c.execute(
        "DELETE FROM strava_states WHERE state=? AND session=? AND expires>unixepoch()",
        params![hash(arg(v, "state")), session],
    )?;
    if n != 1
        || !arg(v, "scope")
            .split(',')
            .any(|s| matches!(s, "activity:read" | "activity:read_all"))
        || arg(v, "code").is_empty()
    {
        return Ok(fail(400, "Strava authorization declined or expired"));
    }
    let reply: Value = client()?
        .post("https://www.strava.com/oauth/token")
        .form(&[
            ("client_id", id.as_str()),
            ("client_secret", &key),
            ("code", arg(v, "code")),
            ("grant_type", "authorization_code"),
        ])
        .send()?
        .error_for_status()?
        .json()?;
    let athlete = reply["athlete"]["id"].as_i64().ok_or("athlete")?;
    let grant = seal(&k, u, refresh(&reply)?)?;
    let linked=c.execute("INSERT OR IGNORE INTO strava_links(uid,athlete,grant) VALUES(?,?,?) ON CONFLICT(uid) DO UPDATE SET grant=excluded.grant,due=0,error=NULL WHERE athlete=excluded.athlete",params![u,athlete,grant])?;
    if linked != 1 {
        return Ok(fail(
            409,
            "This athlete or Pikos account already has another connection. Disconnect it first.",
        ));
    }
    Ok(Json(json!({"ok":true})).into_response())
}

// One worker, no write lock during network requests. The grant is also a
// generation check so a disconnected account cannot receive in-flight data.
fn sync(c: &mut Connection, k: &LessSafeKey, id: &str, key: &str, base: &str) -> Result<()> {
    let Some((u, old)) = c
        .query_row(
            "SELECT uid,grant FROM strava_links WHERE due<=unixepoch() ORDER BY due LIMIT 1",
            [],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Vec<u8>>(1)?)),
        )
        .optional()?
    else {
        return Ok(());
    };
    c.execute(
        "UPDATE strava_links SET due=unixepoch()+1800,error=NULL WHERE uid=? AND grant=?",
        params![u, old],
    )?;
    let outcome = sync_grant(c, k, id, key, base, u, old);
    if outcome.is_err() {
        c.execute("UPDATE strava_links SET error='Sync delayed. Retrying automatically.' WHERE uid=? AND due>unixepoch() AND error IS NULL",[u])?;
    }
    outcome
}
fn sync_grant(
    c: &mut Connection,
    k: &LessSafeKey,
    id: &str,
    key: &str,
    base: &str,
    u: i64,
    old: Vec<u8>,
) -> Result<()> {
    let http = client()?;
    let res = http
        .post(format!("{base}/oauth/token"))
        .form(&[
            ("client_id", id),
            ("client_secret", key),
            ("refresh_token", &open(k, u, old.clone())?),
            ("grant_type", "refresh_token"),
        ])
        .send()?;
    if matches!(res.status().as_u16(), 400 | 401) {
        c.execute("UPDATE strava_links SET due=9223372036854775807,error='Reconnect to authorize Strava again.' WHERE uid=? AND grant=?",params![u,old])?;
        return Ok(());
    }
    let reply: Value = res.error_for_status()?.json()?;
    let grant = seal(k, u, refresh(&reply)?)?;
    if c.execute(
        "UPDATE strava_links SET grant=? WHERE uid=? AND grant=?",
        params![grant, u, old],
    )? != 1
    {
        return Ok(());
    }
    let token = reply["access_token"].as_str().ok_or("access grant")?;
    // Explicit one-time restoration. Never rescan removed history on normal polls.
    let restore = c
        .prepare("SELECT activity FROM strava_restore WHERE uid=?")?
        .query_map([u], |r| r.get::<_, i64>(0))?
        .collect::<rusqlite::Result<HashSet<_>>>()?;
    let limit = if restore.is_empty() { 100 } else { 200 };
    let list: Value = http
        .get(format!("{base}/api/v3/athlete/activities?per_page={limit}"))
        .bearer_auth(token)
        .send()?
        .error_for_status()?
        .json()?;
    let mut activities = Vec::new();
    let mut ids = Vec::new();
    let mut runs = 0;
    let mut delay = 7200;
    for (index, a) in list
        .as_array()
        .ok_or("activities")?
        .iter()
        .enumerate()
        .filter(|(_, a)| {
            matches!(arg(a, "sport_type"), "Run" | "TrailRun" | "VirtualRun")
                && a["start_latlng"].as_array().is_some_and(|p| p.len() == 2)
        })
    {
        let activity = a["id"].as_i64().ok_or("activity")?;
        let restoring = restore.contains(&activity);
        if !restoring
            && (index >= 100
                || c.query_row(
                    "SELECT EXISTS(SELECT 1 FROM strava_seen WHERE uid=? AND activity=?)",
                    params![u, activity],
                    |r| r.get::<_, bool>(0),
                )?)
        {
            continue;
        }
        let r = http
            .get(format!(
                "{base}/api/v3/activities/{activity}/streams?keys=latlng&key_by_type=true"
            ))
            .bearer_auth(token)
            .send()?;
        if r.status().as_u16() == 429 {
            delay = 960;
            break;
        }
        let quota = |key: &str| {
            r.headers()
                .get(key)?
                .to_str()
                .ok()?
                .split(',')
                .next()?
                .parse::<i64>()
                .ok()
        };
        let low = quota("x-readratelimit-limit")
            .zip(quota("x-readratelimit-usage"))
            .is_some_and(|(l, n)| l - n <= 8);
        if r.status().as_u16() != 404 {
            let data: Value = r.error_for_status()?.json()?;
            if let Some(points) = data["latlng"]["data"].as_array() {
                let mut keys = HashSet::new();
                hits(points, &mut keys);
                let started: i64 = c.query_row(
                    "SELECT coalesce(unixepoch(?),0)",
                    [arg(a, "start_date")],
                    |r| r.get(0),
                )?;
                activities.push((
                    started,
                    json!(keys),
                    data,
                    a["distance"].as_f64().map(|n| n.round() as i64),
                ));
                if !restoring {
                    runs += 1;
                }
            }
        }
        ids.push(activity);
        if low {
            delay = 960;
            break;
        }
        if ids.len() == if restore.is_empty() { 10 } else { 20 } {
            delay = if restore.is_empty() { 1800 } else { 30 };
            break;
        }
    }
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;

    let changed=tx.execute("UPDATE strava_links SET due=unixepoch()+?,synced=unixepoch(),runs=runs+?,error=NULL WHERE uid=? AND grant=?",params![delay,runs,u,grant])?;
    if changed == 1 {
        let mut added = 0;
        for (started, keys, data, metres) in activities.into_iter().rev() {
            added += merge_run(&tx, u, &keys, started)?;
            activities::save(
                &tx,
                u,
                "Strava",
                started,
                &keys,
                &data["latlng"]["data"],
                metres,
            )?;

            scores::record(&tx, u, started, &keys)?;
        }
        tx.execute(
            "UPDATE strava_links SET added=added+? WHERE uid=?",
            params![added, u],
        )?;
        if delay == 7200 && !restore.is_empty() {
            tx.execute("DELETE FROM strava_restore WHERE uid=?", [u])?;
        }
        for activity in ids {
            tx.execute(
                "DELETE FROM strava_restore WHERE uid=? AND activity=?",
                params![u, activity],
            )?;
            tx.execute(
                "INSERT OR IGNORE INTO strava_seen VALUES(?,?)",
                params![u, activity],
            )?;
        }
        tx.commit()?;
    }
    Ok(())
}
pub fn start() {
    if let (Some((id, key)), Ok(k)) = (config(), vault_key()) {
        std::thread::spawn(move || loop {
            if db()
                .and_then(|mut c| sync(&mut c, &k, &id, &key, "https://www.strava.com"))
                .is_err()
            {
                eprintln!("Strava sync deferred");
            }
            std::thread::sleep(Duration::from_secs(30));
        });
    }
}
#[test]
fn point_hits_only() {
    let mut set = HashSet::new();
    hits(
        &[
            json!([45, 22.5]),
            json!([45, 22.5]),
            json!([45, 23.5]),
            json!([0, 0]),
        ],
        &mut set,
    );
    assert_eq!(set.len(), 4);
    assert!(set.contains("73728/47149"));
}

#[test]
fn sync_twice_and_disconnect() -> Result<()> {
    use std::io::Read;
    let mut c = Connection::open_in_memory()?;
    initialize(&c)?;
    c.execute("INSERT INTO users(id,name) VALUES(1,'runner')", [])?;
    let key = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, &[9; 32]).unwrap());
    let encrypted = seal(&key, 1, "first")?;
    assert!(open(&key, 2, encrypted.clone()).is_err());
    c.execute(
        "INSERT INTO strava_links(uid,athlete,grant) VALUES(1,25,?)",
        [encrypted],
    )?;
    let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
    let base = format!("http://{}", listener.local_addr()?);
    let fixture = std::thread::spawn(move || {
        for i in 0..5 {
            let (mut stream, _) = listener.accept().unwrap();
            let mut data = [0; 8192];
            let mut len = 0;
            let req = loop {
                let n = stream.read(&mut data[len..]).unwrap();
                assert!(n > 0);
                len += n;
                let req = std::str::from_utf8(&data[..len]).unwrap();
                if let Some((head, body)) = req.split_once("\r\n\r\n") {
                    let need = head
                        .lines()
                        .find_map(|l| l.strip_prefix("content-length: "))
                        .unwrap_or("0")
                        .parse::<usize>()
                        .unwrap();
                    if body.len() >= need {
                        break req;
                    }
                }
            };
            let body=match i{
 0|3=>{assert!(req.contains(if i==0{"refresh_token=first"}else{"refresh_token=second"}));json!({"access_token":"access","refresh_token":"second"})}
 1|4=>{assert!(req.contains("athlete/activities"));json!([{"id":42,"sport_type":"TrailRun","start_latlng":[44,44]},{"id":43,"sport_type":"Ride","start_latlng":[44,44]}])}
 _=>{assert!(req.contains("activities/42/streams"));json!({"latlng":{"data":[[44,44],[44,44]]}})}
 }.to_string();
            write!(stream,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",body.len(),body).unwrap();
        }
    });
    for _ in 0..2 {
        c.execute("UPDATE strava_links SET due=0", [])?;
        sync(&mut c, &key, "client", "test", &base)?;
        let state = status(&c, 1)?.unwrap();
        assert_eq!(state["runs"], 1);
        assert_eq!(state["added"], 2);
        assert_eq!(scores::lists(&c, 1)?["best"]["minis"][0]["points"], 1);
    }
    fixture.join().unwrap();
    handle(&mut c, 1, "", "strava-disconnect", &json!({}))?;
    assert!(status(&c, 1)?.is_none());
    assert_eq!(world::count(&c, 1)?, 2);
    assert_eq!(
        c.query_row("SELECT count(*) FROM strava_seen", [], |r| r
            .get::<_, i64>(0))?,
        0
    );
    Ok(())
}
