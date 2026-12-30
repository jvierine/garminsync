// Private history. A replay is rendered only for its owner and never published.
use super::*;

pub const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS activities(
 id INTEGER PRIMARY KEY AUTOINCREMENT, uid INTEGER NOT NULL REFERENCES users ON DELETE CASCADE,
 identity TEXT NOT NULL, started INTEGER NOT NULL, source TEXT NOT NULL,
 metres INTEGER NOT NULL, tiles INTEGER NOT NULL, minis INTEGER NOT NULL,
 trace TEXT NOT NULL, UNIQUE(uid,identity));
CREATE INDEX IF NOT EXISTS recent_runs ON activities(uid,started DESC,id DESC);";

fn distance(a: [f64; 2], b: [f64; 2]) -> f64 {
    let dx = (b[1] - a[1]).to_radians() * ((a[0] + b[0]) / 2.).to_radians().cos();
    let dy = (b[0] - a[0]).to_radians();
    dx.hypot(dy) * 6371000.
}

pub fn save(
    c: &Connection,
    u: i64,
    source: &str,
    started: i64,
    keys: &Value,
    track: &Value,
    metres: Option<i64>,
) -> Result<()> {
    let cells = keys.as_array().ok_or("missing cells")?;
    let mut distinct = std::collections::BTreeSet::new();
    for k in cells {
        distinct.insert(k.as_str().ok_or("key")?);
    }
    let big = distinct.iter().filter(|k| k.starts_with('p')).count();
    let mut path: Vec<[f64; 2]> = Vec::new();
    let mut length = 0.;
    // Watch and file codecs send alternating E5 coordinates. Strava streams
    // are already pairs in degrees. No provider metadata goes into the film.
    let mut append = |lat: f64, lon: f64| {
        if lat.abs() >= 85.0511 || lon.abs() >= 180. {
            return;
        }
        let p = [(lat * 1e5).round() / 1e5, (lon * 1e5).round() / 1e5];
        if let Some(&prev) = path.last() {
            if prev == p {
                return;
            }
            length += distance(prev, p);
        }
        path.push(p);
    };
    if let Some(pts) = track.as_array() {
        if source == "Strava" {
            for p in pts {
                if let (Some(a), Some(b)) = (p[0].as_f64(), p[1].as_f64()) {
                    append(a, b);
                }
            }
        } else {
            for p in pts.as_chunks::<2>().0 {
                if let (Some(a), Some(b)) = (p[0].as_i64(), p[1].as_i64()) {
                    append(a as f64 / 1e5, b as f64 / 1e5);
                }
            }
        }
    }
    if path.len() > 1500 {
        path = (0..1500)
            .map(|i| path[i * (path.len() - 1) / 1499])
            .collect();
    }
    if path.len() < 2 {
        path.clear();
    }
    if distinct.is_empty() && path.is_empty() {
        return Ok(());
    }
    let metres = metres
        .filter(|d| *d > 0 && *d < 10_000_000)
        .unwrap_or(length.round() as i64);
    let trace = serde_json::to_string(&path)?;
    let identity = if started > 0 {
        format!("time:{started}")
    } else {
        hash(&format!("{trace}{distinct:?}"))
    };
    points::award(c, u, &identity, started, big, distinct.len() - big, &path)?;
    c.execute("INSERT INTO activities(uid,identity,started,source,metres,tiles,minis,trace)
      VALUES(?,?,?,?,?,?,?,?) ON CONFLICT(uid,identity) DO UPDATE SET
      source=excluded.source, metres=excluded.metres,tiles=excluded.tiles,minis=excluded.minis,trace=excluded.trace
      WHERE length(excluded.trace)>length(trace) AND (excluded.source<>'Strava' OR source='Strava')",
      params![u,identity,started,source,metres,big,distinct.len()-big,trace])?;
    Ok(())
}

pub fn list(c: &Connection, u: i64, v: &Value) -> Result<Value> {
    let offset = v["offset"].as_u64().unwrap_or(0).min(1000000);
    let mut q = c.prepare(
        "SELECT id,started,source,metres,tiles,minis,trace!='[]',coalesce(base+bonus,0) FROM activities LEFT JOIN awards USING(uid,identity,started)
        WHERE uid=? ORDER BY started DESC,id DESC LIMIT 26 OFFSET ?",
    )?;
    let mut runs=q.query_map(params![u,offset],|r|Ok(json!({
        "id":r.get::<_,i64>(0)?,"started":r.get::<_,i64>(1)?,"source":r.get::<_,String>(2)?,
        "metres":r.get::<_,i64>(3)?,"tiles":r.get::<_,usize>(4)?,"minis":r.get::<_,usize>(5)?,
        "replay":r.get::<_,bool>(6)?,"points":r.get::<_,usize>(7)?
    })))?.collect::<rusqlite::Result<Vec<_>>>()?;
    let more = runs.len() > 25;
    runs.truncate(25);
    Ok(json!({"runs":runs,"more":more}))
}

// Reuse the same clipped vector pages delivered to Garmin devices. Bound
// both cache reads and response size for unusually long routes.
fn vectors(l: i32, t: i32, r: i32, b: i32) -> Vec<(i32, i32, String)> {
    let mut dirs = Vec::new();
    if let Ok(files) = std::fs::read_dir("cache") {
        for f in files.flatten() {
            let name = f.file_name();
            let Some((x, y)) = name.to_str().and_then(|s| s.split_once('-')) else {
                continue;
            };
            let (Ok(x), Ok(y)) = (x.parse::<i32>(), y.parse::<i32>()) else {
                continue;
            };
            if x < r + 12 && x + 96 > l - 12 && y < b + 12 && y + 96 > t - 12 {
                dirs.push((
                    (2 * x + 96 - r - l).abs() + (2 * y + 96 - b - t).abs(),
                    x,
                    y,
                    f.path(),
                ));
            }
        }
    }
    dirs.sort();
    let mut tiles = std::collections::BTreeMap::<_, String>::new();
    for (_, x, y, path) in dirs.into_iter().take(5) {
        for page in 0..64 {
            let Ok(data) = std::fs::read(path.join(format!("{page}.json"))) else {
                break;
            };
            let Ok(data) = serde_json::from_slice::<Value>(&data) else {
                continue;
            };
            for row in data["rows"].as_array().into_iter().flatten() {
                let (Some(index), Some(bytes)) = (row[0].as_i64(), row[1].as_str()) else {
                    continue;
                };
                let i = index as i32;
                let (a, z) = (x + (i % 12) * 8, y + (i / 12) * 8);
                if a < r + 12 && a + 8 > l - 12 && z < b + 12 && z + 8 > t - 12 {
                    let slot = tiles.entry((a, z)).or_default();
                    if bytes.len() > slot.len() {
                        *slot = bytes.to_owned();
                    }
                }
            }
        }
    }
    tiles.into_iter().map(|((x, y), d)| (x, y, d)).collect()
}

pub fn route(c: &Connection, u: i64, v: &Value) -> Result<Response> {
    let id = v["id"].as_i64().unwrap_or(-1);
    let Some((trace,score,combo,start))=c.query_row("SELECT trace,started,coalesce(base+bonus,0),coalesce(combo,1) FROM activities LEFT JOIN awards USING(uid,identity,started) WHERE uid=? AND id=? AND trace!='[]'",params![u,id],|r|Ok((r.get::<_,String>(0)?,r.get::<_,usize>(2)?,r.get::<_,usize>(3)?,r.get::<_,i64>(1)?))).optional()? else{return Ok(fail(404,"No recorded route for this activity."))};
    let path: Vec<[f64; 2]> = serde_json::from_str(&trace)?;
    let (mut l, mut t, mut r, mut b) = (131072, 131072, 0, 0);
    for &p in &path {
        let (x, y) = points::grid(p);
        l = l.min(x);
        r = r.max(x);
        t = t.min(y);
        b = b.max(y);
    }
    let roads = if v["theme"] == "dark" {
        vectors(l, t, r, b)
    } else {
        vec![]
    };
    let mut q=c.prepare("SELECT big,x,y,coalesce(started=?1,0),coalesce(estimated,0) FROM cells LEFT JOIN first_seen USING(uid,big,x,y) WHERE uid=?2 AND x BETWEEN ?3 AND ?4 AND y BETWEEN ?5 AND ?6 AND (started IS NULL OR started<=?1)")?;
    let mut cells = Vec::new();
    let mut estimated = false;
    let mut rows = q.query(params![start, u, l - 24, r + 24, t - 24, b + 24])?;
    while let Some(row) = rows.next()? {
        let (big, x, y, fresh) = (
            row.get::<_, i32>(0)?,
            row.get::<_, i32>(1)?,
            row.get::<_, i32>(2)?,
            row.get::<_, i32>(3)?,
        );
        estimated |= fresh == 1 && row.get::<_, bool>(4)?;
        cells.push([x, y, big, fresh]);
    }
    Ok(
        Json(
            json!({"roads":roads,"points":path,"score":score,"combo":combo,"cells":cells,"estimated":estimated}),
        )
        .into_response(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn isolation_and_order() -> Result<()> {
        let c = Connection::open_in_memory()?;
        initialize(&c)?;
        c.execute_batch("PRAGMA foreign_keys=ON;INSERT INTO users(name) VALUES('a'),('b')")?;
        for t in [300, 120, 300] {
            save(
                &c,
                1,
                "Tile Run",
                t,
                &json!(["p0/0", "0/0", "0/0"]),
                &json!([5000000, 1200000, 5001000, 1200000]),
                None,
            )?;
        }
        let a = list(&c, 1, &json!({}))?;
        assert_eq!(a["runs"].as_array().unwrap().len(), 2);
        let r = &a["runs"][0];
        assert_eq!(r["started"], 300);
        assert_eq!(r["minis"], 1);
        assert_eq!(r["replay"], true);
        assert_eq!(r["metres"], 1112);
        assert_eq!(list(&c, 2, &json!({}))?["runs"], json!([]));
        assert_eq!(route(&c, 2, r)?.status(), 404);
        c.execute("DELETE FROM users WHERE id=1", [])?;
        assert_eq!(list(&c, 1, &json!({}))?["runs"], json!([]));
        Ok(())
    }
}
