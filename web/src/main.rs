mod activities;
mod google;
mod planner;
mod points;
mod scores;
mod strava;
mod world;
use argon2::{password_hash::SaltString, Argon2, PasswordHash, PasswordHasher, PasswordVerifier};
use axum::{
    body::Bytes,
    extract::{DefaultBodyLimit, Path, State},
    http::{header, HeaderMap, StatusCode},
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, post},
    Json, Router,
};
use rand::{rngs::OsRng, RngCore};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    io::Write,
    process::{Command, Stdio},
    sync::{Arc, Mutex},
    time::Instant,
};
use tower_http::services::ServeDir;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
type Limits = Arc<Mutex<HashMap<(String, bool), (Instant, u32)>>>;
fn db() -> Result<Connection> {
    let c = Connection::open("tiles.sqlite")?;
    c.execute_batch("PRAGMA foreign_keys=ON; PRAGMA busy_timeout=5000;")?;
    Ok(c)
}
fn hash(s: &str) -> String {
    format!("{:x}", Sha256::digest(s))
}
fn secret() -> String {
    let mut b = [0; 32];
    OsRng.fill_bytes(&mut b);
    b.iter().map(|x| format!("{x:02x}")).collect()
}
fn fail(n: u16, s: &str) -> Response {
    (StatusCode::from_u16(n).unwrap(), Json(json!({"error":s}))).into_response()
}
fn cookie(t: &str, age: u32) -> Response {
    ([(header::SET_COOKIE,format!("__Secure-tilerun={t}; Secure; HttpOnly; SameSite=Strict; Path=/tilerun/; Max-Age={age}"))],Json(json!({"ok":true}))).into_response()
}
fn issue_session(c: &Connection, u: i64) -> Result<Response> {
    let t = secret();
    c.execute(
        "INSERT INTO sessions VALUES(?,?,unixepoch()+2592000)",
        params![hash(&t), u],
    )?;
    Ok(cookie(&t, 2592000))
}
fn cookie_value<'a>(h: &'a HeaderMap, prefix: &str) -> &'a str {
    header_str(h, "cookie")
        .split(';')
        .find_map(|p| p.trim().strip_prefix(prefix))
        .unwrap_or("")
}
fn arg<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or_default()
}
fn header_str<'a>(h: &'a HeaderMap, k: &str) -> &'a str {
    h.get(k).and_then(|s| s.to_str().ok()).unwrap_or_default()
}
fn insert(c: &mut Connection, u: i64, keys: &Value) -> Result<usize> {
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let count = merge_cells(&tx, u, keys)?;
    tx.commit()?;
    Ok(count)
}

fn merge_cells(tx: &Connection, u: i64, keys: &Value) -> Result<usize> {
    merge_run(tx, u, keys, 0)
}
fn merge_run(tx: &Connection, u: i64, keys: &Value, start: i64) -> Result<usize> {
    let mut discovered = 0;
    let a = keys.as_array().ok_or("invalid list")?;
    if a.len() > 500000 {
        return Err("too many tiles".into());
    }
    let mut count = 0;
    {
        let mut q = tx.prepare("INSERT OR IGNORE INTO cells VALUES(?,?,?,?)")?;
        for k in a {
            let key = k.as_str().ok_or("invalid cell")?;
            let big = key.starts_with('p');
            let (x, y) = key
                .strip_prefix('p')
                .unwrap_or(key)
                .split_once('/')
                .ok_or("invalid cell")?;
            let (x, y) = (x.parse::<u32>()?, y.parse::<u32>()?);
            if x >= 131072 || y >= 131072 || big && (x % 8 != 0 || y % 8 != 0) {
                return Err("invalid coordinate".into());
            }
            let inserted = q.execute(params![u, big, x, y])?;
            if inserted > 0 && start > 0 {
                tx.prepare_cached("INSERT OR IGNORE INTO first_seen VALUES(?,?,?,?,?,0)")?
                    .execute(params![u, big, x, y, start])?;
            }
            count += inserted;
            if big {
                discovered += inserted;
            }
        }
        if start > 0 && count > 0 {
            tx.execute("INSERT INTO discoveries VALUES(?,?,?,?) ON CONFLICT(uid,started) DO UPDATE SET tiles=tiles+excluded.tiles,minis=minis+excluded.minis",params![u,start,discovered,count-discovered])?;
        }
    }
    if tx.query_row("SELECT count(*) FROM cells WHERE uid=?", [u], |r| {
        r.get::<_, i64>(0)
    })? > 500000
    {
        return Err("limit".into());
    }
    Ok(count)
}
fn worker(mode: &str, data: &[u8]) -> Result<Value> {
    let mut child = Command::new("timeout")
        .args(["40", ".venv/bin/python", "worker.py", mode])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let written = child.stdin.take().unwrap().write_all(data);
    let out = child.wait_with_output()?;
    written?;
    if !out.status.success() {
        return Err("bad file".into());
    }
    Ok(serde_json::from_slice(&out.stdout)?)
}
fn device(mut c: Connection, v: &Value) -> Result<Response> {
    let op = arg(v, "op");
    if op == "pair" {
        let token = secret();
        let code = format!("{:08X}", OsRng.next_u32());
        c.execute(
            "INSERT INTO devices(token,code,expires) VALUES(?,?,unixepoch()+600)",
            params![hash(&token), hash(&code)],
        )?;
        return Ok(Json(json!({"token":token,"code":code})).into_response());
    }
    let t = hash(arg(v, "token"));
    let uid: Option<Option<i64>> = c
        .query_row(
            "SELECT uid FROM devices WHERE token=? AND ((uid IS NOT NULL AND expires IS NULL) OR expires>unixepoch())",
            [&t],
            |r| r.get(0),
        )
        .optional()?;
    let u = match uid {
        Some(Some(u)) => u,
        Some(None) => return Ok(Json(json!({"status":"pending"})).into_response()),
        None => return Ok(Json(json!({"status":"expired"})).into_response()),
    };
    if let Some(ack) = v.get("cached") {
        planner::acknowledge(&c, &t, ack)?;
    }
    if let Some(r) = v.get("report") {
        let model = r["model"].as_str().unwrap_or_default();
        let sport = r["sport"].as_str().unwrap_or_default();
        let state = r["state"].as_str().unwrap_or_default();
        let number = |k: &str| r[k].as_i64().unwrap_or(-1);
        let (capacity, used, left, ram) = (
            number("capacity"),
            number("used"),
            number("left"),
            number("ram"),
        );
        if !matches!(sport, "run" | "ski" | "mountain")
            || !(matches!(state, "pending" | "full" | "partial" | "cached")
                || (sport == "run" && state == "tiles"))
            || model.is_empty()
            || model.len() > 32
            || !model.bytes().all(|b| b.is_ascii_alphanumeric())
            || !(1..=1 << 30).contains(&capacity)
            || !(0..=capacity).contains(&used)
            || !(0..=capacity - used).contains(&left)
            || !(0..=1 << 30).contains(&ram)
        {
            return Ok(fail(400, "Invalid watch report"));
        }
        c.execute("INSERT OR REPLACE INTO watch_status(token,sport,model,state,capacity,used,remaining,ram,seen) VALUES(?,?,?,?,?,?,?,?,unixepoch())",params![t,sport,model,state,capacity,used,left,ram])?;
        if sport == "run" {
            if let Some(n) = v["worldCount"]
                .as_i64()
                .filter(|n| (-1..=500000).contains(n))
            {
                c.execute(
                    "INSERT OR REPLACE INTO world_status VALUES(?,?)",
                    params![t, n],
                )?;
            }
        }
        if op == "report" && sport == "run" {
            // Old builds request roads only after committing both grids.
            // New builds also echo a per-transfer ID after local storage succeeds.
            c.execute("UPDATE deliveries SET received=COALESCE(received,unixepoch()),roads=?2 WHERE token=?1 AND (receipt=?3 OR (?3='' AND received IS NOT NULL))",params![t,state,arg(v,"receipt")])?;
        }
        if op == "report" {
            return Ok(Json(json!({"status":"reported"})).into_response());
        }
    }
    if op == "check" {
        return Ok(Json(json!({"status":"linked"})).into_response());
    }
    if op == "world" {
        return Ok(Json(world::page(&c, u, v)?).into_response());
    }
    if op == "plan" {
        return planner::watch(&c, u, v);
    }
    if op == "push" {
        if scores::push(&mut c, u, &t, v).is_err() {
            return Ok(fail(400, "Invalid tiles or account limit reached"));
        }
        c.execute("UPDATE devices SET synced=unixepoch() WHERE token=?", [&t])?;
        return Ok(Json(json!({"status":"saved"})).into_response());
    }
    let coord = |k: &str| {
        v[k].as_i64()
            .filter(|n| (0..=130976).contains(n) && n % 8 == 0)
    };
    let (Some(x), Some(y)) = (coord("x"), coord("y")) else {
        return Ok(fail(400, "Invalid region"));
    };
    if matches!(
        op,
        "roads" | "terrain" | "dem" | "vterrain" | "vdem" | "contours"
    ) {
        let prefix = planner::cache_prefix(op, planner::side(v));
        if op == "roads" {
            c.execute("UPDATE deliveries SET received=unixepoch() WHERE token=? AND x=? AND y=? AND received IS NULL",params![t,x,y])?;
        }
        let page = v["page"].as_u64().unwrap_or(0);
        let path = format!("cache/{prefix}{x}-{y}/{page}.json");
        if let Ok(bytes) = std::fs::read(path) {
            if planner::side(v) < 96 {
                let mut data: Value = serde_json::from_slice(&bytes)?;
                planner::crop(&mut data, op, planner::side(v));
                return Ok(Json(data).into_response());
            }
            return Ok(([(header::CONTENT_TYPE, "application/json")], bytes).into_response());
        }
        if page == 0 {
            planner::build_map(op, x, y, planner::side(v));
        }
        return Ok(Json(json!({"status":"building"})).into_response());
    }
    if op != "pull" {
        return Ok(fail(400, "Invalid operation"));
    }
    let mut grids = [vec![vec![b'0'; 96]; 96], vec![vec![b'0'; 12]; 12]];
    let mut q=c.prepare("SELECT big,x-?2,y-?3 FROM cells WHERE uid=?1 AND x BETWEEN ?2 AND ?2+95 AND y BETWEEN ?3 AND ?3+95")?;
    let mut rows = q.query(params![u, x, y])?;
    while let Some(r) = rows.next()? {
        let b: usize = r.get(0)?;
        let s = if b == 1 { 8 } else { 1 };
        grids[b][r.get::<_, usize>(2)? / s][r.get::<_, usize>(1)? / s] = b'1';
    }
    let [mini, big] = grids
        .each_ref()
        .map(|g| g.iter().flatten().filter(|&&cell| cell == b'1').count());

    let receipt = secret()[..16].to_owned();
    c.execute("INSERT OR REPLACE INTO deliveries(token,x,y,big,mini,receipt,roads) VALUES(?,?,?,?,?,?,'pending')",params![t,x,y,big,mini,receipt])?;
    c.execute("UPDATE devices SET synced=unixepoch() WHERE token=?", [t])?;
    if v["packed"] == true {
        use base64::{engine::general_purpose::STANDARD, Engine};
        let mut data = [0_u8; 1170];
        for (i, &cell) in grids.iter().flatten().flatten().enumerate() {
            if cell == b'1' {
                data[i / 8] |= 1 << (i % 8);
            }
        }
        return Ok(Json(json!({"status":"ok","x":x,"y":y,"packed":STANDARD.encode(data),"bigCount":big,"miniCount":mini,"receipt":receipt})).into_response());
    }
    let [bits, large] = grids.map(|a| {
        a.into_iter()
            .map(|r| String::from_utf8(r).unwrap())
            .collect::<Vec<_>>()
    });
    Ok(Json(json!({"status":"ok","x":x,"y":y,"bits":bits,"large":large,"bigCount":big,"miniCount":mini,"receipt":receipt})).into_response())
}
fn handle(action: &str, h: HeaderMap, data: Bytes) -> Result<Response> {
    let mut c = db()?;
    let import = matches!(action, "fit" | "gpx" | "kml");
    let v = if import {
        Value::Null
    } else {
        if data.len() > 65536
            || header_str(&h, "content-type").split(';').next() != Some("application/json")
        {
            return Ok(fail(400, "Expected JSON"));
        }
        let Ok(v) = serde_json::from_slice(&data) else {
            return Ok(fail(400, "Invalid JSON"));
        };
        v
    };
    if action == "device" {
        return device(c, &v);
    }
    if header_str(&h, "origin") != "https://pikos.org" {
        return Ok(fail(403, "Invalid origin"));
    }
    if action == "register" || action == "login" {
        let name = arg(&v, "name").trim().to_ascii_lowercase();
        let pw = arg(&v, "password");
        if !(3..=32).contains(&name.len())
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
            || !(12..=256).contains(&pw.len())
        {
            return Ok(fail(
                400,
                "Use 3–32 letters, digits, _ or - and a password of 12–256 characters",
            ));
        }
        let a = Argon2::default();
        let u = if action == "register" {
            let digest = a
                .hash_password(pw.as_bytes(), &SaltString::generate(&mut OsRng))
                .map_err(|_| "password")?
                .to_string();
            if c.execute(
                "INSERT OR IGNORE INTO users(name,digest) VALUES(?,?)",
                params![name, digest],
            )? == 0
            {
                return Ok(fail(409, "Username unavailable"));
            }
            c.last_insert_rowid()
        } else {
            let row = c
                .query_row(
                    "SELECT id,digest FROM users WHERE name=? AND digest IS NOT NULL",
                    [name],
                    |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)),
                )
                .optional()?;
            let denied = || fail(401, "Check your username and password");
            let Some((id, digest)) = row else {
                return Ok(denied());
            };
            if a.verify_password(
                pw.as_bytes(),
                &PasswordHash::new(&digest).map_err(|_| "password")?,
            )
            .is_err()
            {
                return Ok(denied());
            }
            id
        };
        return issue_session(&c, u);
    }
    let t = hash(cookie_value(&h, "__Secure-tilerun="));
    if matches!(action, "google-start" | "google") {
        return google::handle(&mut c, &h, action, &v, &t);
    }
    let Some(u) = c
        .query_row(
            "SELECT uid FROM sessions WHERE token=? AND expires>unixepoch()",
            [&t],
            |r| r.get::<_, i64>(0),
        )
        .optional()?
    else {
        return Ok(fail(401, "Sign in first"));
    };
    let result = match action {
        "activities" => activities::list(&c, u, &v)?,
        "replay" => return activities::route(&c, u, &v),
        "activity-remove" => {
            c.execute(
                "DELETE FROM activities WHERE uid=? AND id=?",
                params![u, v["id"].as_i64().unwrap_or(-1)],
            )?;
            json!({})
        }
        "scores" => scores::lists(&c, u)?,
        "profile" => return scores::save(&c, u, &v),
        "strava-start" | "strava-import" | "strava-disconnect" => {
            return strava::handle(&mut c, u, &t, action, &v)
        }
        "logout" => {
            c.execute("DELETE FROM sessions WHERE token=?", [t])?;
            return Ok(cookie("", 0));
        }
        "delete" => {
            c.execute("DELETE FROM users WHERE id=?", [u])?;
            return Ok(cookie("", 0));
        }
        "pair" => {
            let code = hash(&arg(&v, "code").trim().to_ascii_uppercase());
            if c.execute("UPDATE devices SET uid=?,code=NULL,expires=NULL WHERE code=? AND uid IS NULL AND expires>unixepoch()",params![u,code])?!=1{return Ok(fail(400,"Invalid or expired code"))}
            json!({"ok":true})
        }
        "revoke" => {
            c.execute(
                "DELETE FROM devices WHERE uid=? AND id=?",
                params![u, v["id"].as_i64()],
            )?;
            json!({"ok":true})
        }
        "delivery" => {
            let mut q = c.prepare(
                "SELECT d.id,w.model,p.x,p.y,a.x,a.y,a.big,a.mini,a.received,a.roads,h.visits
                FROM devices d JOIN watch_status w USING(token)
                LEFT JOIN world_status h USING(token)
                LEFT JOIN deliveries a USING(token)
                LEFT JOIN plans p ON p.uid=d.uid AND p.sport='run'
                WHERE d.uid=? AND w.sport='run' ORDER BY w.seen DESC",
            )?;
            let mut rows = q.query([u])?;
            let mut watches = vec![];
            while let Some(r) = rows.next()? {
                let n = |i: usize| r.get::<_, Option<i64>>(i);
                let (px, py, x, y) = (n(2)?, n(3)?, n(4)?, n(5)?);
                let (big,mini):(i64,i64)=c.query_row(
                    "SELECT coalesce(sum(big),0),coalesce(sum(1-big),0) FROM cells WHERE uid=?1 AND x BETWEEN ?2 AND ?2+95 AND y BETWEEN ?3 AND ?3+95",
                    params![u,px.or(x),py.or(y)],|row|Ok((row.get(0)?,row.get(1)?)))?;
                let area = n(8)?.map(|_| json!({"x":x,"y":y}));
                watches.push(json!({"area":area,"world":n(10)?,"id":n(0)?,"model":r.get::<_,String>(1)?,"fixed":px.is_some(),"matches":x.is_some()&&(px.is_none()||(px==x&&py==y)),
                    "big":n(6)?,"mini":n(7)?,"received":n(8)?,"roads":r.get::<_,Option<String>>(9)?,"expectedBig":big,"expectedMini":mini}));
            }
            json!({"watches":watches,"total":world::count(&c,u)?})
        }
        "me" | "watch-status" => {
            let devices = c
                .prepare("SELECT id,synced,sport,model,state,capacity,used,remaining,ram,seen FROM devices LEFT JOIN watch_status USING(token) WHERE uid=? AND expires IS NULL")?
                .query_map([u], |r| {
                    let report=if let Some(sport)=r.get::<_,Option<String>>(2)? {
                        Some(json!({"sport":sport,"model":r.get::<_,String>(3)?,"state":r.get::<_,String>(4)?,"capacity":r.get::<_,i64>(5)?,"used":r.get::<_,i64>(6)?,"left":r.get::<_,i64>(7)?,"ram":r.get::<_,i64>(8)?,"seen":r.get::<_,i64>(9)?}))
                    } else {None};
                    Ok((r.get::<_,i64>(0)?,r.get::<_,i64>(1)?,report))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            if action == "watch-status" {
                return Ok(Json(json!({"devices":devices})).into_response());
            }
            let name: String =
                c.query_row("SELECT name FROM users WHERE id=?", [u], |r| r.get(0))?;
            let cells = c
                .prepare("SELECT big,x,y FROM cells WHERE uid=?")?
                .query_map([u], |r| Ok([r.get::<_, u32>(0)?, r.get(1)?, r.get(2)?]))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            let google: bool = c.query_row(
                "SELECT EXISTS(SELECT 1 FROM google_accounts WHERE uid=?)",
                [u],
                |r| r.get(0),
            )?;
            json!({"profile":scores::profile(&c,u)?,"name":name,"devices":devices,"cells":cells,"google":google,"strava":strava::enabled(),"stravaLink":strava::status(&c,u)?})
        }
        _ if import => {
            let Ok(keys) = worker(action, &data) else {
                return Ok(fail(
                    400,
                    "Could not read coverage. Check the format and GPS data.",
                ));
            };
            let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
            let groups = keys.as_array().ok_or("invalid import")?;
            let mut n = 0;
            for g in groups {
                let start = g["started"].as_i64().unwrap_or(0);
                let Ok(added) = merge_run(&tx, u, &g["cells"], start) else {
                    return Ok(fail(400, "Invalid coverage or 500,000 tile limit reached"));
                };
                n += added;
                if matches!(action, "fit" | "gpx") {
                    scores::record(&tx, u, start, &g["cells"])?;
                    activities::save(
                        &tx,
                        u,
                        if action == "fit" { "FIT" } else { "GPX" },
                        start,
                        &g["cells"],
                        &g["track"],
                        None,
                    )?;
                }
            }
            tx.commit()?;
            json!({"added":n})
        }
        _ => return planner::browser(&c, u, action, &v),
    };
    Ok(Json(result).into_response())
}
static JOBS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(6);
async fn api(
    State(limits): State<Limits>,
    Path(a): Path<String>,
    h: HeaderMap,
    data: Bytes,
) -> Response {
    let strict = matches!(
        a.as_str(),
        "register" | "login" | "pair" | "google" | "google-start"
    ) || (a == "device"
        && data.len() <= 65536
        && serde_json::from_slice::<Value>(&data).is_ok_and(|v| v["op"] == "pair"));
    let ip = header_str(&h, "x-forwarded-for")
        .rsplit(',')
        .next()
        .unwrap_or("")
        .trim()
        .to_owned();
    {
        let mut l = limits.lock().unwrap();
        l.retain(|_, (at, _)| at.elapsed().as_secs() < 60);
        let (_, n) = l.entry((ip, strict)).or_insert((Instant::now(), 0));
        *n += 1;
        if *n > if strict { 20 } else { 240 } {
            return fail(429, "Try again in a minute");
        }
    }
    let Ok(slot) = JOBS.try_acquire() else {
        return fail(503, "Busy, retry shortly");
    };
    let mut r = tokio::task::spawn_blocking(move || {
        let _guard = slot;
        handle(&a, h, data)
    })
    .await
    .ok()
    .and_then(|r| r.ok())
    .unwrap_or_else(|| fail(500, "Request failed"));
    r.headers_mut()
        .insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    r
}
async fn home(uri: axum::http::Uri) -> impl IntoResponse {
    let link = std::env::var("TILERUN_DONATE_URL")
        .ok()
        .filter(|s| {
            [
                "https://github.com/sponsors/",
                "https://ko-fi.com/",
                "https://www.paypal.com/donate/",
                "https://buy.stripe.com/",
            ]
            .iter()
            .any(|p| s.starts_with(p))
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b":/._-?=&".contains(&b))
        })
        .map(|s| format!(r#"<a class="donate" href="{s}" rel="noreferrer">♡ Donate</a>"#))
        .unwrap_or_default();
    let (slug,title,tag,description)=match uri.path().trim_matches('/') {
        "skimo"=>("skimo","Skimo","Ski touring","See your fastest speed in the last five minutes, vertical rate and slope bands. Check hazards and Norwegian avalanche runout zones. Pause for your overall peak speed."),
        "mountainrun"=>("mountainrun","Mountain Run","Trail running","Take your route onto the trail. See the next turn, your total ascent and how fast you’re climbing."),
        "garmin"=>("garmin","Garmin accessories","",""),
        _=>("tilerun","Tile Run","GPS running","Find the nearest unvisited tile. Follow the yellow square and watch your coverage grow with each run."),
    };
    let page = if slug == "garmin" {
        include_str!("../accessories.html")
    } else {
        include_str!("../index.html")
    };
    let html = page
        .replace("@readyHint", if slug=="tilerun" {"Start anytime. Tile counting begins after GPS lock."} else {"Check GPS and map status before starting."})
        .replace("@mapHint", if slug=="tilerun" {"Switch between red Tiles and yellow Tileinhos."} else {"Read climb (+) or descent (−) in m/h above the map. Yellow triangles mark reported hazards."})
        .replace("@savedHint", if slug=="tilerun" {"Check your new Tiles, Tileinhos and sync status."} else {"Review distance, total climb, descent and peak speed."})
        .replace("@demoNote", match slug {
            "skimo"=>"NVE slope and runout layer. Blue shows modelled runout. Hazard markers and route are fictional examples, unsuitable for navigation.",
            "mountainrun"=>"Estimated slopes from Mapzen elevation. Hazard markers and route are fictional examples, unsuitable for navigation.",
            _=>"",
        })
        .replace("@reportDuration", if slug=="skimo" {"Skimo reports stay shared indefinitely unless you withdraw them or delete your account."} else {"Mountain Run reports expire after 30 days."})
        .replace("<!--ski-planner-->", if slug=="skimo" {include_str!("../ski-planner.html")} else {""})
        .replace("<!--run-models-->", if slug=="tilerun" {include_str!("../run-models.html")} else {""})
        .replace("<!--kml-->", if slug=="tilerun" {include_str!("../kml.html")} else {""})
        .replace("<!--setup-->", if slug=="tilerun" {include_str!("../setup.html")} else {""})
        .replace("@install", if slug=="tilerun" {"#phone"} else {"#download"})
        .replace("@watchName", title)
        .replace("@slug", slug)
        .replace("@title", title)
        .replace("@tag", tag)
        .replace("@description", description)
        .replace(
            "<!--history-->",
            if slug == "tilerun" {
                include_str!("../history.html")
            } else {
                ""
            },
        )
        .replace(
            "<!--coverage-->",
            if slug == "tilerun" {
                include_str!("../coverage.html")
            } else {
                ""
            },
        )
        .replace("<!--donate-->", &link);
    ([(header::HeaderName::from_static("cross-origin-opener-policy"),"same-origin-allow-popups"),(header::CONTENT_SECURITY_POLICY,"default-src 'self'; script-src 'self' 'wasm-unsafe-eval' https://accounts.google.com/gsi/client; frame-src https://accounts.google.com/gsi/; connect-src 'self' https://accounts.google.com/gsi/; frame-ancestors 'none'; object-src 'none'; media-src 'self' blob:; img-src 'self' data: https://gis3.nve.no https://tile.openstreetmap.org https://elevation-tiles-prod.s3.amazonaws.com https://cache.kartverket.no https://cyberjapandata.gsi.go.jp; style-src 'self' 'unsafe-inline' https://accounts.google.com/gsi/style; base-uri 'none'; form-action 'self'"),(header::REFERRER_POLICY,"strict-origin-when-cross-origin")],Html(html))
}

#[tokio::main]
async fn main() -> Result<()> {
    initialize(&db()?)?;
    strava::start();
    tokio::spawn(async {
        loop {
            let _ = db().and_then(|c| Ok(c.execute_batch(CLEANUP)?));
            tokio::time::sleep(std::time::Duration::from_secs(600)).await;
        }
    });
    let app = Router::new()
        .route(
            "/tilerun",
            get(|| async { Redirect::permanent("/tilerun/") }),
        )
        .route("/tilerun/", get(home))
        .route("/skimo", get(home))
        .route("/skimo/", get(home))
        .route("/mountainrun", get(home))
        .route("/mountainrun/", get(home))
        .route("/garmin", get(home))
        .route("/garmin/", get(home))
        .nest_service("/tilerun/assets", ServeDir::new("assets"))
        .nest_service("/tilerun/downloads", ServeDir::new("downloads"))
        .route("/tilerun/api/{action}", post(api))
        .layer(DefaultBodyLimit::max(16 * 1024 * 1024))
        .with_state(Limits::default());
    axum::serve(tokio::net::TcpListener::bind("127.0.0.1:18774").await?, app).await?;
    Ok(())
}

const CLEANUP:&str="DELETE FROM run_chunks WHERE stamp<unixepoch()-2592000;DELETE FROM pending_coverage WHERE expires<=unixepoch();DELETE FROM strava_states WHERE expires<=unixepoch();DELETE FROM spots WHERE permanent=0 AND created<=unixepoch()-2592000;DELETE FROM google_challenges WHERE expires<=unixepoch();DELETE FROM devices WHERE expires<=unixepoch();DELETE FROM sessions WHERE expires<=unixepoch();";
fn initialize(c: &Connection) -> Result<()> {
    c.execute_batch("PRAGMA journal_mode=WAL;
 CREATE TABLE IF NOT EXISTS users(id INTEGER PRIMARY KEY AUTOINCREMENT,name TEXT UNIQUE,digest TEXT);
 CREATE TABLE IF NOT EXISTS sessions(token TEXT PRIMARY KEY,uid INTEGER REFERENCES users ON DELETE CASCADE,expires INTEGER);
 CREATE TABLE IF NOT EXISTS devices(id INTEGER PRIMARY KEY AUTOINCREMENT,token TEXT UNIQUE,uid INTEGER REFERENCES users ON DELETE CASCADE,code TEXT UNIQUE,expires INTEGER,synced INTEGER DEFAULT 0);
 CREATE TABLE IF NOT EXISTS world_status(token TEXT PRIMARY KEY REFERENCES devices(token) ON DELETE CASCADE,visits INTEGER);
 CREATE TABLE IF NOT EXISTS deliveries(token TEXT PRIMARY KEY REFERENCES devices(token) ON DELETE CASCADE, x INTEGER,y INTEGER,big INTEGER,mini INTEGER,receipt TEXT,received INTEGER,roads TEXT);
 CREATE TABLE IF NOT EXISTS watch_status(token TEXT PRIMARY KEY REFERENCES devices(token) ON DELETE CASCADE,sport TEXT,model TEXT,state TEXT,capacity INTEGER,used INTEGER,remaining INTEGER,ram INTEGER,seen INTEGER);
 CREATE TABLE IF NOT EXISTS cells(uid INTEGER REFERENCES users ON DELETE CASCADE,big INTEGER,x INTEGER,y INTEGER,PRIMARY KEY(uid,big,x,y)) WITHOUT ROWID;")?;

    c.execute_batch("CREATE INDEX IF NOT EXISTS cell_world ON cells(uid,(y/8)*16384+x/8)")?;
    c.execute_batch(google::SCHEMA)?;
    c.execute_batch(scores::SCHEMA)?;
    c.execute_batch(activities::SCHEMA)?;
    let migration = c.unchecked_transaction()?;
    points::migrate(&migration)?;
    migration.commit()?;
    if !c
        .prepare("SELECT * FROM activity_bests LIMIT 0")?
        .column_names()
        .contains(&"tile_side")
    {
        c.execute_batch(
            "ALTER TABLE activity_bests ADD COLUMN tile_side INTEGER NOT NULL DEFAULT 0",
        )?;
    }
    c.execute_batch(planner::SCHEMA)?;
    // Older clients promised a 30-day lifetime when publishing.
    if !c
        .prepare("SELECT * FROM spots LIMIT 0")?
        .column_names()
        .contains(&"permanent")
    {
        c.execute_batch("ALTER TABLE spots ADD COLUMN permanent INTEGER NOT NULL DEFAULT 0")?;
    }
    c.execute_batch(strava::SCHEMA)?;
    // Upgrade active legacy links without reactivating expired credentials.
    c.execute(
        "UPDATE devices SET expires=NULL WHERE uid IS NOT NULL AND expires>unixepoch()",
        [],
    )?;
    Ok(())
}

#[test]
fn permanent_watch_links() -> Result<()> {
    let c = Connection::open_in_memory()?;
    initialize(&c)?;
    c.execute_batch("INSERT INTO users(name) VALUES('runner');
      INSERT INTO devices(uid,expires) VALUES(1,unixepoch()+60),(1,unixepoch()-1),(NULL,unixepoch()+600),(NULL,unixepoch()-1);")?;
    initialize(&c)?;
    c.execute_batch(CLEANUP)?;
    let links = c
        .prepare("SELECT uid IS NOT NULL,expires IS NULL FROM devices ORDER BY id")?
        .query_map([], |r| Ok((r.get::<_, bool>(0)?, r.get::<_, bool>(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    assert_eq!(links, vec![(true, true), (false, false)]);
    Ok(())
}
