use super::*;

pub const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS trips(
 id INTEGER PRIMARY KEY AUTOINCREMENT, uid INTEGER REFERENCES users ON DELETE CASCADE,
 title TEXT NOT NULL, points TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS plans(
 uid INTEGER REFERENCES users ON DELETE CASCADE, sport TEXT, x INTEGER, y INTEGER,
 trip INTEGER REFERENCES trips ON DELETE SET NULL, terrain INTEGER, PRIMARY KEY(uid,sport));
CREATE TABLE IF NOT EXISTS spots(
 id INTEGER PRIMARY KEY AUTOINCREMENT, uid INTEGER REFERENCES users ON DELETE CASCADE,
 x INTEGER,y INTEGER,kind INTEGER,created INTEGER DEFAULT(unixepoch()));
CREATE TABLE IF NOT EXISTS votes(
 uid INTEGER REFERENCES users ON DELETE CASCADE, spot INTEGER REFERENCES spots ON DELETE CASCADE,
 vote INTEGER,PRIMARY KEY(uid,spot));
CREATE INDEX IF NOT EXISTS spot_area ON spots(x,y);";

fn sport(v: &Value) -> &'static str {
    if arg(v, "sport") == "mountain" {
        "mountain"
    } else if arg(v, "sport") == "ski" {
        "ski"
    } else {
        "run"
    }
}
fn origin(n: &Value) -> Option<i64> {
    n.as_i64()
        .filter(|n| (0..=130976).contains(n) && n % 8 == 0)
}
fn point(n: &Value) -> Option<i64> {
    n.as_i64().filter(|n| (0..131072 * 256).contains(n))
}
fn bounds(v: &Value) -> Option<(i64, i64)> {
    Some((origin(&v["x"])?, origin(&v["y"])?))
}
fn selected(c: &Connection, u: i64, s: &str) -> Result<Value> {
    Ok(c.query_row("SELECT x,y,trip,terrain FROM plans WHERE uid=? AND sport=?",params![u,s],|r|Ok(json!({"x":r.get::<_,Option<i64>>(0)?,"y":r.get::<_,Option<i64>>(1)?,"trip":r.get::<_,Option<i64>>(2)?,"terrain":r.get::<_,i64>(3)?}))).optional()?.unwrap_or(json!({})))
}
fn spots(c: &Connection, u: i64, x: i64, y: i64, watch: bool) -> Result<Vec<Value>> {
    let mut q=c.prepare("SELECT s.id,s.x,s.y,s.kind,s.created,s.uid=?1,
 coalesce(sum(v.vote=1),0),coalesce(sum(v.vote=-1),0),coalesce(max(CASE WHEN v.uid=?1 THEN v.vote END),0),s.permanent
 FROM spots s LEFT JOIN votes v ON s.id=v.spot
 WHERE s.x>=?2 AND s.x<?2+24576 AND s.y>=?3 AND s.y<?3+24576
 AND (s.permanent=1 OR s.created>unixepoch()-2592000) GROUP BY s.id ORDER BY s.created DESC,s.id DESC LIMIT ?4")?;
    let mut out = vec![];
    let mut rows = q.query(params![u, x * 256, y * 256, if watch { 100 } else { -1 }])?;
    while let Some(r) = rows.next()? {
        let p: [i64; 10] = [
            r.get(0)?,
            r.get(1)?,
            r.get(2)?,
            r.get(3)?,
            r.get(4)?,
            r.get(5)?,
            r.get(6)?,
            r.get(7)?,
            r.get(8)?,
            r.get(9)?,
        ];
        if watch {
            out.push(json!([p[1] - x * 256, p[2] - y * 256, p[3], p[7] > 0]));
        } else {
            out.push(json!(p));
        }
    }
    Ok(out)
}
fn trip(c: &Connection, u: i64, id: i64) -> Result<Option<Value>> {
    let data: Option<String> = c
        .query_row(
            "SELECT points FROM trips WHERE uid=? AND id=?",
            params![u, id],
            |r| r.get(0),
        )
        .optional()?;
    data.map(|s| Ok(serde_json::from_str(&s)?)).transpose()
}
pub fn watch(c: &Connection, u: i64, v: &Value) -> Result<Response> {
    let s = sport(v);
    let plan = selected(c, u, s)?;
    // Watch origins are snapped to 8-cell boundaries, 48 cells behind GPS.
    // Keep the saved area for preloading. A run away from it follows GPS.
    let live = bounds(v);
    let pinned = bounds(&plan).filter(|&(x, y)| {
        s != "run"
            || live.is_none_or(|(a, b)| {
                (x..x + 96).contains(&(a + 48)) && (y..y + 96).contains(&(b + 48))
            })
    });
    let world = if s == "run" {
        Some(world::count(c, u)?)
    } else {
        None
    };
    let Some((x, y)) = pinned.or(live) else {
        return Ok(Json(json!({"status":"gps","world":world})).into_response());
    };
    let mut guide =
        json!({"status":"plan","world":world,"x":x,"y":y,"pinned":pinned.is_some(),"terrain":0});
    if s == "ski" {
        build_map("contours", x, y);
    }
    if s != "run" {
        guide["terrain"] = json!(plan["terrain"].as_i64().unwrap_or(2));
        guide["spots"] = json!(spots(c, u, x, y, true)?);
        if let Some(id) = plan["trip"].as_i64() {
            if let Some(Value::Array(points)) = trip(c, u, id)? {
                let path: Vec<_> = points
                    .iter()
                    .map(|p| {
                        json!([
                            p[0].as_i64().unwrap() - x * 256,
                            p[1].as_i64().unwrap() - y * 256
                        ])
                    })
                    .collect();
                guide["path"] = json!(path);
            }
        }
    }
    Ok(Json(guide).into_response())
}
pub fn browser(c: &Connection, u: i64, action: &str, v: &Value) -> Result<Response> {
    let invalid = || fail(400, "Invalid selection or limit reached");
    let id = v["id"].as_i64().unwrap_or(-1);
    let result = match action {
        "planner" => {
            let trips = c
                .prepare("SELECT id,title FROM trips WHERE uid=? ORDER BY id DESC")?
                .query_map([u], |r| {
                    Ok(json!([r.get::<_, i64>(0)?, r.get::<_, String>(1)?]))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            json!({"mountain":selected(c,u,"mountain")?,"run":selected(c,u,"run")?,"ski":selected(c,u,"ski")?,"trips":trips})
        }
        "map-size" => {
            let Some((x, y)) = bounds(v) else {
                return Ok(invalid());
            };
            let mut layers = vec!["roads"];
            if sport(v) == "ski" {
                layers.push("contours");
            }
            if sport(v) != "run" {
                match v["terrain"].as_i64() {
                    Some(1) => layers.push("vterrain"),
                    Some(2) => layers.push("vdem"),
                    _ => (),
                }
            }
            let mut bytes = 0;
            let mut largest = 0;
            let mut partial = false;
            let mut pages = 0;
            for layer in layers {
                let prefix = if layer == "roads" {
                    String::new()
                } else {
                    format!("{layer}-")
                };
                for page in 0..=576 {
                    let Ok(data) = std::fs::read(format!("cache/{prefix}{x}-{y}/{page}.json"))
                    else {
                        build_map(layer, x, y);
                        return Ok(Json(json!({"waiting":true})).into_response());
                    };
                    let packet: Value = serde_json::from_slice(&data)?;
                    partial |= packet["partial"] == true;
                    pages += 1;
                    largest = largest.max(data.len());
                    for row in packet["rows"].as_array().ok_or("map data")? {
                        bytes += row[1].as_str().ok_or("shape data")?.len();
                    }
                    if packet["more"] != true {
                        break;
                    }
                }
            }
            let watches=c.prepare("SELECT model,remaining,capacity,seen FROM watch_status JOIN devices USING(token) WHERE uid=? AND sport=? ORDER BY seen DESC")?
                .query_map(params![u,sport(v)],|r|Ok(json!({"model":r.get::<_,String>(0)?,"free":r.get::<_,i64>(1)?,"capacity":r.get::<_,i64>(2)?,"seen":r.get::<_,i64>(3)?})))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            json!({"bytes":bytes,"maxPage":largest,"pages":pages,"partial":partial,"watches":watches})
        }
        "preview" => {
            let Some((x, y)) = bounds(v) else {
                return Ok(invalid());
            };
            let kind = if v["terrain"] == 1 {
                "vterrain"
            } else {
                "vdem"
            };
            if let Ok(bytes) = std::fs::read(format!("cache/{kind}-{x}-{y}/preview.json")) {
                return Ok(([(header::CONTENT_TYPE, "application/json")], bytes).into_response());
            }
            build_map(kind, x, y);
            json!({"waiting":true})
        }
        "plan" => {
            let s = sport(v);
            let xy = bounds(v);
            if xy.is_none() && (!v["x"].is_null() || !v["y"].is_null()) {
                return Ok(invalid());
            }
            let route = v["trip"].as_i64();
            if let Some(t) = route {
                let Some(Value::Array(points)) = trip(c, u, t)? else {
                    return Ok(invalid());
                };
                let Some((x, y)) = xy else {
                    return Ok(invalid());
                };
                if s == "run"
                    || points.iter().any(|p| {
                        !(x * 256..(x + 96) * 256).contains(&p[0].as_i64().unwrap())
                            || !(y * 256..(y + 96) * 256).contains(&p[1].as_i64().unwrap())
                    })
                {
                    return Ok(fail(
                        400,
                        "The entire GPX must fit inside the watch area. Choose a shorter segment.",
                    ));
                }
            }
            c.execute(
                "INSERT OR REPLACE INTO plans VALUES(?,?,?,?,?,?)",
                params![
                    u,
                    s,
                    xy.map(|p| p.0),
                    xy.map(|p| p.1),
                    route,
                    if s == "run" {
                        0
                    } else {
                        v["terrain"].as_i64().unwrap_or(0).clamp(0, 2)
                    }
                ],
            )?;
            if let Some((x, y)) = xy {
                build_map("roads", x, y);
            }
            json!({"ok":true})
        }
        "trip-add" => {
            let title = arg(v, "title").trim();
            let Some(a) = v["points"].as_array() else {
                return Ok(invalid());
            };
            if title.is_empty()
                || title.chars().count() > 80
                || !(2..=240).contains(&a.len())
                || a.iter().any(|p| {
                    p.as_array().map(Vec::len) != Some(2)
                        || point(&p[0]).is_none()
                        || point(&p[1]).is_none()
                })
            {
                return Ok(invalid());
            }
            if c.execute("INSERT INTO trips(uid,title,points) SELECT ?1,?2,?3 WHERE (SELECT count(*) FROM trips WHERE uid=?1)<100",params![u,title,v["points"].to_string()])?==0{return Ok(invalid())}
            json!({"id":c.last_insert_rowid()})
        }
        "trip" => json!({"points":trip(c,u,id)?}),
        "trip-remove" => {
            c.execute("DELETE FROM trips WHERE uid=? AND id=?", params![u, id])?;
            json!({})
        }
        "spots" => {
            let Some((x, y)) = bounds(v) else {
                return Ok(invalid());
            };
            json!({"spots":spots(c,u,x,y,false)?})
        }
        "spot-add" => {
            let (Some(x), Some(y), Some(kind)) = (
                point(&v["x"]),
                point(&v["y"]),
                v["kind"].as_i64().filter(|k| (1..=4).contains(k)),
            ) else {
                return Ok(invalid());
            };
            if c.execute("INSERT INTO spots(uid,x,y,kind,permanent) SELECT ?1,?2,?3,?4,?5 WHERE (SELECT count(*) FROM spots WHERE uid=?1 AND created>unixepoch()-86400)<15",params![u,x,y,kind,sport(v)=="ski"])?==0{return Ok(invalid())}
            json!({"id":c.last_insert_rowid()})
        }
        "spot-remove" => {
            c.execute("DELETE FROM spots WHERE uid=? AND id=?", params![u, id])?;
            json!({})
        }
        "vote" => {
            let Some(n) = v["vote"].as_i64().filter(|n| *n == 1 || *n == -1) else {
                return Ok(invalid());
            };
            c.execute(
                "INSERT OR REPLACE INTO votes SELECT ?1,id,?3 FROM spots WHERE id=?2 AND uid<>?1",
                params![u, id, n],
            )?;
            json!({})
        }
        _ => return Ok(fail(404, "Not found")),
    };
    Ok(Json(result).into_response())
}

pub fn build_map(kind: &str, x: i64, y: i64) {
    if std::env::var_os("TILERUN_ROADS").is_none() {
        return;
    }
    let prefix = match kind {
        "vterrain" => "vterrain-",
        "contours" => "contours-",
        "vdem" => "vdem-",
        "terrain" => "terrain-",
        "dem" => "dem-",
        _ => "",
    };
    if std::path::Path::new(&format!("cache/{prefix}{x}-{y}/0.json")).exists() {
        return;
    }
    if let Ok(mut p) = Command::new("flock")
        .args([
            "-n",
            &format!("cache/{kind}.lock"),
            "timeout",
            "170",
            ".venv/bin/python",
            "worker.py",
            kind,
            &x.to_string(),
            &y.to_string(),
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        std::thread::spawn(move || p.wait());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn community_lifecycle() -> Result<()> {
        let c = Connection::open_in_memory()?;
        initialize(&c)?;
        c.execute_batch(
            "PRAGMA foreign_keys=ON;INSERT INTO users(name) VALUES('first'),('second');",
        )?;
        let _ = browser(&c, 1, "spot-add", &json!({"x":2051,"y":2052,"kind":1}))?;
        assert_eq!(spots(&c, 1, 8, 8, true)?, vec![json!([3, 4, 1, false])]);
        assert!(spots(&c, 2, 104, 104, true)?.is_empty());
        let _ = browser(&c, 2, "spot-remove", &json!({"id":1}))?;
        let _ = browser(&c, 2, "vote", &json!({"id":1,"vote":-1}))?;
        assert_eq!(spots(&c, 1, 8, 8, true)?, vec![json!([3, 4, 1, true])]);
        let _ = browser(&c, 2, "vote", &json!({"id":1,"vote":1}))?;
        assert_eq!(spots(&c, 1, 8, 8, true)?, vec![json!([3, 4, 1, false])]);
        let _ = browser(
            &c,
            1,
            "spot-add",
            &json!({"sport":"ski","x":2055,"y":2056,"kind":2}),
        )?;
        let _ = browser(&c, 2, "vote", &json!({"id":2,"vote":-1}))?;
        c.execute_batch("UPDATE spots SET created=unixepoch()-315360000;")?;
        c.execute_batch(CLEANUP)?;
        assert_eq!(spots(&c, 2, 8, 8, true)?, vec![json!([7, 8, 2, true])]);
        let web = spots(&c, 2, 8, 8, false)?;
        assert_eq!(web.len(), 1);
        assert_eq!(web[0][9], 1);
        let _ = browser(&c, 1, "spot-remove", &json!({"id":2}))?;
        assert!(spots(&c, 1, 8, 8, true)?.is_empty());
        c.execute_batch(CLEANUP)?;
        assert_eq!(
            c.query_row("select count(*) from votes", [], |r| r.get::<_, i64>(0))?,
            0
        );
        Ok(())
    }
}
