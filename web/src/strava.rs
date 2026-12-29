//! Explicit, one-shot import. Provider tokens never enter SQLite or the browser.
use super::*;
use reqwest::blocking::Client;
use std::collections::HashSet;
use std::time::Duration;

pub const SCHEMA:&str="CREATE TABLE IF NOT EXISTS strava_states(state TEXT PRIMARY KEY,session TEXT REFERENCES sessions(token) ON DELETE CASCADE,expires INTEGER NOT NULL);";
fn config() -> Option<(String, String)> {
    let id = std::env::var("PIKOS_STRAVA_CLIENT_ID").ok()?;
    let key = std::env::var("PIKOS_STRAVA_CLIENT_SECRET").ok()?;
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) || key.is_empty() {
        return None;
    }
    Some((id, key))
}
pub fn enabled() -> bool {
    config().is_some()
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
fn fetch(id: String, key: String, code: &str) -> Result<(usize, Value)> {
    let client = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(12))
        .build()?;
    let reply: Value = client
        .post("https://www.strava.com/oauth/token")
        .form(&[
            ("client_id", id.as_str()),
            ("client_secret", key.as_str()),
            ("code", code),
            ("grant_type", "authorization_code"),
        ])
        .send()?
        .error_for_status()?
        .json()?;
    let token = reply["access_token"].as_str().ok_or("missing grant")?;
    let list: Value = client
        .get("https://www.strava.com/api/v3/athlete/activities?per_page=100")
        .bearer_auth(token)
        .send()?
        .error_for_status()?
        .json()?;
    let mut keys = HashSet::new();
    let mut count = 0;
    for a in list
        .as_array()
        .ok_or("activities")?
        .iter()
        .filter(|a| {
            matches!(arg(a, "sport_type"), "Run" | "TrailRun" | "VirtualRun")
                && a["start_latlng"].is_array()
        })
        .take(10)
    {
        let activity = a["id"].as_u64().ok_or("activity")?;
        let r=client.get(format!("https://www.strava.com/api/v3/activities/{activity}/streams?keys=latlng&key_by_type=true")).bearer_auth(token).send()?;
        if r.status().as_u16() == 404 {
            continue;
        }
        let data: Value = r.error_for_status()?.json()?;
        if let Some(points) = data["latlng"]["data"].as_array() {
            hits(points, &mut keys);
            count += 1;
        }
    }
    Ok((count, json!(keys)))
}
pub fn handle(
    c: &mut Connection,
    u: i64,
    session: &str,
    action: &str,
    v: &Value,
) -> Result<Response> {
    let Some((id, key)) = config() else {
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
            .any(|s| s == "activity:read" || s == "activity:read_all")
        || arg(v, "code").is_empty()
    {
        return Ok(fail(400, "Strava authorization declined or expired"));
    }
    let Ok((runs, keys)) = fetch(id, key, arg(v, "code")) else {
        return Ok(fail(
            502,
            "Unable to retrieve Strava activities. Retry later.",
        ));
    };
    let added = insert(c, u, &keys)?;
    Ok(Json(json!({"added":added,"runs":runs})).into_response())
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
