use super::*;

pub const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS trips(
 id INTEGER PRIMARY KEY AUTOINCREMENT, uid INTEGER REFERENCES users ON DELETE CASCADE,
 title TEXT NOT NULL, points TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS shared_ski_routes(
 trip INTEGER PRIMARY KEY REFERENCES trips ON DELETE CASCADE);
CREATE TABLE IF NOT EXISTS plans(
 uid INTEGER REFERENCES users ON DELETE CASCADE, sport TEXT, x INTEGER, y INTEGER,
 trip INTEGER REFERENCES trips ON DELETE SET NULL, terrain INTEGER, PRIMARY KEY(uid,sport));
CREATE TABLE IF NOT EXISTS ski_sizes(uid INTEGER PRIMARY KEY REFERENCES users ON DELETE CASCADE,side INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS ski_maps(token TEXT PRIMARY KEY REFERENCES devices(token) ON DELETE CASCADE, sent TEXT, received TEXT, stamp INTEGER);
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
    Ok(c.query_row("SELECT x,y,trip,terrain,coalesce((SELECT side FROM ski_sizes WHERE uid=plans.uid AND plans.sport='ski'),96) FROM plans WHERE uid=? AND sport=?",params![u,s],|r|Ok(json!({"x":r.get::<_,Option<i64>>(0)?,"y":r.get::<_,Option<i64>>(1)?,"trip":r.get::<_,Option<i64>>(2)?,"terrain":r.get::<_,i64>(3)?,"side":r.get::<_,i64>(4)?}))).optional()?.unwrap_or(json!({})))
}
pub fn side(v: &Value) -> i64 {
    v["side"]
        .as_i64()
        .filter(|n| matches!(n, 32 | 64 | 768))
        .unwrap_or(96)
}
// Keep the original 12 x 12 tile indices, cropping both roads and terrain to
// the same centred footprint. Estimates and actual transfers use this filter.
pub fn crop(packet: &mut Value, kind: &str, width: i64) {
    if width >= 96 {
        return;
    }
    let n = if matches!(kind, "vterrain" | "vdem") {
        24
    } else {
        12
    };
    let start = (96 - width) * n / 192;
    let range = start..n - start;
    if let Some(rows) = packet["rows"].as_array_mut() {
        rows.retain(|r| {
            r[0].as_i64()
                .is_some_and(|i| range.contains(&(i % n)) && range.contains(&(i / n)))
        });
    }
}
fn spots(c: &Connection, u: i64, x: i64, y: i64, watch: bool) -> Result<Vec<Value>> {
    region_spots(c, u, x, y, watch, 96)
}
// The watch renderer uses 96 local units even for the 8x regional overview.
fn local(value: i64, origin: i64, width: i64) -> i64 {
    if width == 768 {
        (value - (origin - 336) * 256) / 8
    } else {
        value - origin * 256
    }
}
fn region_spots(
    c: &Connection,
    u: i64,
    x: i64,
    y: i64,
    watch: bool,
    width: i64,
) -> Result<Vec<Value>> {
    let margin = (96 - width) / 2;
    let left = (x + margin) * 256;
    let top = (y + margin) * 256;
    query_spots(
        c,
        u,
        [left, top, left + width * 256, top + width * 256],
        watch.then_some((x, y, width)),
    )
}
fn query_spots(
    c: &Connection,
    u: i64,
    [left, top, right, bottom]: [i64; 4],
    origin: Option<(i64, i64, i64)>,
) -> Result<Vec<Value>> {
    let mut q=c.prepare("SELECT s.id,s.x,s.y,s.kind,s.created,s.uid=?1,
 coalesce(sum(v.vote=1),0),coalesce(sum(v.vote=-1),0),coalesce(max(CASE WHEN v.uid=?1 THEN v.vote END),0),s.permanent
 FROM spots s LEFT JOIN votes v ON s.id=v.spot
 WHERE ((?2<=?5 AND s.x>=?2 AND s.x<?5) OR (?2>?5 AND (s.x>=?2 OR s.x<?5))) AND s.y>=?3 AND s.y<?6
 AND (s.permanent=1 OR s.created>unixepoch()-2592000) GROUP BY s.id ORDER BY s.created DESC,s.id DESC LIMIT ?4")?;
    let mut out = vec![];
    let mut rows = q.query(params![
        u,
        left,
        top,
        if origin.is_some() { 100 } else { 500 },
        right,
        bottom
    ])?;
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
        if let Some((x, y, width)) = origin {
            out.push(json!([
                local(p[1], x, width),
                local(p[2], y, width),
                p[3],
                p[7] > 0
            ]));
        } else {
            out.push(json!(p));
        }
    }
    Ok(out)
}
fn trip(c: &Connection, u: i64, id: i64, ski: bool) -> Result<Option<Value>> {
    let data: Option<String> = c
        .query_row(
            "SELECT points FROM trips WHERE id=? AND (uid=? OR (? AND id IN (SELECT trip FROM shared_ski_routes)))",
            params![id,u,ski],
            |r| r.get(0),
        )
        .optional()?;
    data.map(|s| Ok(serde_json::from_str(&s)?)).transpose()
}
pub fn watch(c: &Connection, u: i64, v: &Value) -> Result<Response> {
    let s = sport(v);
    let plan = selected(c, u, s)?;
    // Preload the selection until GPS moves close to or beyond its edge.
    // Origins use the same 8-cell grid for every map size.
    let compact = s == "run" && side(v) == 32;
    let width = if compact { 32 } else { side(&plan) };
    let live = bounds(v);
    let inset = if width == 32 {
        6
    } else if width == 768 {
        80
    } else {
        10
    };
    let limit = width / 2 - inset;
    let pinned = bounds(&plan).filter(|&(x, y)| {
        live.is_none_or(|(a, b)| {
            // GPS can be up to eight cells east or south of its snapped position.
            (a - x).abs() + 8 <= limit && (b - y).abs() + 8 <= limit
        })
    });
    let world = if s == "run" && !compact {
        Some(world::count(c, u)?)
    } else {
        None
    };
    let Some((x, y)) = pinned.or(live) else {
        return Ok(Json(json!({"status":"gps","world":world})).into_response());
    };
    if width == 768 && v["regional"] != true {
        return Ok(fail(400, "Update Skimo for regional maps"));
    }
    let (x, y) = if width == 768 {
        (x.clamp(336, 130640), y.clamp(336, 130640))
    } else {
        (x, y)
    };
    let mut guide =
        json!({"status":"plan","world":world,"x":x,"y":y,"pinned":pinned.is_some(),"terrain":0});
    if compact {
        guide["side"] = json!(width);
    }
    if s == "ski" {
        build_map("contours", x, y, width);
        if width == 768 {
            build_map("roads", x, y, width);
        }
    }
    if s != "run" {
        guide["terrain"] = json!(plan["terrain"].as_i64().unwrap_or(2));

        guide["spots"] = json!(region_spots(c, u, x, y, true, width)?);
        if s == "ski" {
            guide["side"] = json!(width);
            let info = manifest(c, u, &plan, x, y, &guide["spots"])?;
            guide["mapId"] = info["id"].clone();
            c.execute("INSERT INTO ski_maps(token,sent) SELECT token,?1 FROM devices WHERE uid=?2 AND token=?3 ON CONFLICT(token) DO UPDATE SET sent=excluded.sent",params![info.to_string(),u,hash(arg(v,"token"))])?;
        }
        if let Some(id) = nearby_trip(&plan, x, y) {
            if let Some(Value::Array(points)) = trip(c, u, id, s == "ski")? {
                let path: Vec<_> = points
                    .iter()
                    .map(|p| {
                        json!([
                            local(p[0].as_i64().unwrap(), x, width),
                            local(p[1].as_i64().unwrap(), y, width)
                        ])
                    })
                    .collect();
                guide["path"] = json!(path);
            }
        }
    }
    Ok(Json(guide).into_response())
}
fn nearby_trip(plan: &Value, x: i64, y: i64) -> Option<i64> {
    let (a, b) = bounds(plan)?;
    let width = side(plan);
    plan["trip"]
        .as_i64()
        .filter(|_| (a - x).abs() < width && (b - y).abs() < width)
}
fn manifest(c: &Connection, u: i64, plan: &Value, x: i64, y: i64, spots: &Value) -> Result<Value> {
    let title: Option<String> = c
        .query_row(
            "SELECT title FROM trips WHERE (uid=? OR id IN (SELECT trip FROM shared_ski_routes)) AND id=?",
            params![u, nearby_trip(plan, x, y)],
            |r| r.get(0),
        )
        .optional()?;
    let id = hash(&json!([plan, x, y, spots]).to_string());
    Ok(
        json!({"id":&id[..20],"x":x,"y":y,"side":side(plan),"terrain":plan["terrain"].as_i64().unwrap_or(2),"automatic":bounds(plan)!=Some((x,y)),"route":title,"hazards":spots.as_array().map(Vec::len)}),
    )
}
pub fn acknowledge(c: &Connection, t: &str, ack: &Value) -> Result<()> {
    let Some(id) = ack["id"].as_str() else {
        return Ok(());
    };
    if !["roads", "terrain", "contours"].iter().all(|k| {
        matches!(
            arg(ack, k),
            "pending" | "ready" | "partial" | "failed" | "off"
        )
    }) {
        return Ok(());
    }
    c.execute("UPDATE ski_maps SET received=json_set(sent,'$.layers',json_object('roads',?1,'terrain',?2,'contours',?3)),stamp=unixepoch() WHERE token=?4 AND json_extract(sent,'$.id')=?5",params![arg(ack,"roads"),arg(ack,"terrain"),arg(ack,"contours"),t,id])?;
    Ok(())
}
fn ski_status(c: &Connection, u: i64) -> Result<Value> {
    let plan = selected(c, u, "ski")?;
    let mut q=c.prepare("SELECT w.model,w.state,w.seen,w.remaining,w.capacity,m.received,m.stamp FROM devices d JOIN watch_status w USING(token) LEFT JOIN ski_maps m USING(token) WHERE d.uid=? AND w.sport='ski' ORDER BY w.seen DESC")?;
    let mut rows = q.query([u])?;
    let mut watches = Vec::new();
    while let Some(row) = rows.next()? {
        let mut area = Value::Null;
        if let Some(raw) = row.get::<_, Option<String>>(5)? {
            area = serde_json::from_str(&raw)?;
            if let Some((x, y)) = bounds(&area) {
                let markers = json!(region_spots(c, u, x, y, true, side(&plan))?);
                let current = manifest(c, u, &plan, x, y, &markers)?;
                area["matches"] = json!(area["id"] == current["id"]);
            }
        }
        watches.push(json!({"model":row.get::<_,String>(0)?,"state":row.get::<_,String>(1)?,"seen":row.get::<_,i64>(2)?,"free":row.get::<_,i64>(3)?,"capacity":row.get::<_,i64>(4)?,"area":area,"stamp":row.get::<_,Option<i64>>(6)?}));
    }
    Ok(json!({"watches":watches,"plan":plan}))
}
pub fn browser(c: &Connection, u: i64, action: &str, v: &Value) -> Result<Response> {
    let invalid = || fail(400, "Invalid selection or limit reached");
    let id = v["id"].as_i64().unwrap_or(-1);
    if side(v) == 768
        && bounds(v)
            .is_some_and(|(x, y)| !(336..=130640).contains(&x) || !(336..=130640).contains(&y))
    {
        return Ok(invalid());
    }
    let result = match action {
        "ski-status" => ski_status(c, u)?,
        "planner" => {
            let trips = c
                .prepare("SELECT id,title FROM trips WHERE uid=? ORDER BY id DESC")?
                .query_map([u], |r| {
                    Ok(json!([r.get::<_, i64>(0)?, r.get::<_, String>(1)?]))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            let shared = if sport(v) == "ski" {
                c.prepare("SELECT t.id,t.title,t.uid=? FROM shared_ski_routes r JOIN trips t ON r.trip=t.id ORDER BY t.id DESC")?
                    .query_map([u],|r| Ok(json!([r.get::<_,i64>(0)?,r.get::<_,String>(1)?,r.get::<_,bool>(2)?])))?
                    .collect::<rusqlite::Result<Vec<_>>>()?
            } else {
                vec![]
            };
            json!({"shared":shared,"mountain":selected(c,u,"mountain")?,"run":selected(c,u,"run")?,"ski":selected(c,u,"ski")?,"trips":trips})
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
            let mut compact_bytes = 0;
            let mut largest = 0;
            let mut partial = false;
            let mut pages = 0;
            for layer in layers {
                let prefix = cache_prefix(layer, side(v));
                for page in 0..=576 {
                    let Ok(data) = std::fs::read(format!("cache/{prefix}{x}-{y}/{page}.json"))
                    else {
                        build_map(layer, x, y, side(v));
                        return Ok(Json(json!({"waiting":true})).into_response());
                    };
                    let mut packet: Value = serde_json::from_slice(&data)?;
                    if sport(v) == "ski" {
                        crop(&mut packet, layer, side(v));
                    }
                    partial |= packet["partial"] == true;
                    pages += 1;
                    largest = largest.max(serde_json::to_vec(&packet)?.len());
                    for row in packet["rows"].as_array().ok_or("map data")? {
                        let size = row[1].as_str().ok_or("shape data")?.len();
                        bytes += size;
                        if sport(v) == "run"
                            && row[0].as_u64().is_some_and(|id| {
                                (4..8).contains(&(id % 12)) && (4..8).contains(&(id / 12))
                            })
                        {
                            compact_bytes += size;
                        }
                    }
                    if packet["more"] != true {
                        break;
                    }
                }
            }
            let watches=c.prepare("SELECT model,remaining,capacity,seen FROM watch_status JOIN devices USING(token) WHERE uid=? AND sport=? ORDER BY seen DESC")?
                .query_map(params![u,sport(v)],|r|Ok(json!({"model":r.get::<_,String>(0)?,"free":r.get::<_,i64>(1)?,"capacity":r.get::<_,i64>(2)?,"seen":r.get::<_,i64>(3)?})))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            json!({"bytes":bytes,"compactBytes":compact_bytes,"maxPage":largest,"pages":pages,"partial":partial,"watches":watches})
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
            let prefix = cache_prefix(kind, side(v));
            if let Ok(bytes) = std::fs::read(format!("cache/{prefix}{x}-{y}/preview.json")) {
                return Ok(([(header::CONTENT_TYPE, "application/json")], bytes).into_response());
            }
            build_map(kind, x, y, side(v));
            json!({"waiting":true})
        }
        "plan" => {
            let s = sport(v);
            let xy = bounds(v);
            if xy.is_none() && (!v["x"].is_null() || !v["y"].is_null()) {
                return Ok(invalid());
            }
            if s == "ski" && !v["side"].is_null() && v["side"].as_i64() != Some(side(v)) {
                return Ok(invalid());
            }
            let margin = if s == "ski" { (96 - side(v)) / 2 } else { 0 };
            let tx = c.unchecked_transaction()?;
            let route = v["trip"].as_i64();
            if let Some(t) = route {
                let Some(Value::Array(points)) = trip(c, u, t, s == "ski")? else {
                    return Ok(invalid());
                };
                let Some((x, y)) = xy else {
                    return Ok(invalid());
                };
                if s == "run"
                    || points.iter().any(|p| {
                        !((x + margin) * 256..(x + 96 - margin) * 256)
                            .contains(&p[0].as_i64().unwrap())
                            || !((y + margin) * 256..(y + 96 - margin) * 256)
                                .contains(&p[1].as_i64().unwrap())
                    })
                {
                    return Ok(fail(
                        400,
                        "The entire route must fit inside the watch area. Choose a larger area or shorter segment.",
                    ));
                }
            }
            if s == "ski" {
                tx.execute(
                    "INSERT OR REPLACE INTO ski_sizes VALUES(?,?)",
                    params![u, side(v)],
                )?;
            }
            tx.execute(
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
            tx.commit()?;
            if let Some((x, y)) = xy {
                build_map("roads", x, y, side(v));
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
        "trip-share" if sport(v) == "ski" => {
            let Some(share) = v["share"].as_bool() else {
                return Ok(invalid());
            };
            let tx = c.unchecked_transaction()?;
            if !tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM trips WHERE id=? AND uid=?)",
                params![id, u],
                |r| r.get::<_, bool>(0),
            )? {
                return Ok(fail(403, "Only the route owner can change sharing."));
            }
            if share {
                tx.execute("INSERT OR IGNORE INTO shared_ski_routes VALUES(?)", [id])?;
            } else {
                tx.execute("DELETE FROM shared_ski_routes WHERE trip=?", [id])?;
                tx.execute(
                    "UPDATE plans SET trip=NULL WHERE trip=? AND uid<>?",
                    params![id, u],
                )?;
            }
            tx.commit()?;
            json!({"shared":share})
        }
        "trip" => json!({"points":trip(c,u,id,sport(v)=="ski")?}),
        "trip-remove" => {
            c.execute("DELETE FROM trips WHERE uid=? AND id=?", params![u, id])?;
            json!({})
        }
        "spots" if v.get("view").is_some() => {
            let view = &v["view"];
            let edge = |n: &Value| n.as_i64().filter(|n| (0..=131072 * 256).contains(n));
            let (Some(l), Some(t), Some(r), Some(b)) = (
                edge(&view[0]),
                edge(&view[1]),
                edge(&view[2]),
                edge(&view[3]),
            ) else {
                return Ok(invalid());
            };
            json!({"spots":query_spots(c,u,[l,t,r,b],None)?})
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

pub fn cache_prefix(kind: &str, width: i64) -> String {
    if width == 768 {
        format!("region-{kind}-")
    } else if kind == "roads" {
        String::new()
    } else {
        format!("{kind}-")
    }
}
pub fn build_map(kind: &str, x: i64, y: i64, width: i64) {
    if std::env::var_os("TILERUN_ROADS").is_none() {
        return;
    }
    let prefix = cache_prefix(kind, width);
    let worker = if width == 768 {
        format!("region-{kind}")
    } else {
        kind.to_owned()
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
            &worker,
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
    fn regional_geometry() -> Result<()> {
        let c = Connection::open_in_memory()?;
        initialize(&c)?;
        c.execute_batch("INSERT INTO users(name) VALUES ('a');")?;
        let (x, y) = (72392, 29624);
        let plan = json!({"sport":"ski","side":768,"x":x,"y":y,"terrain":1});
        assert_eq!(browser(&c, 1, "plan", &plan)?.status(), 200);
        assert_eq!(side(&selected(&c, 1, "ski")?), 768);
        assert_eq!(watch(&c, 1, &json!({"sport":"ski"}))?.status(), 400);
        let _ = browser(
            &c,
            1,
            "spot-add",
            &json!({"sport":"ski","x":(x+368)*256,"y":(y+48)*256,"kind":1}),
        )?;
        assert!(region_spots(&c, 1, x, y, true, 96)?.is_empty());
        assert_eq!(
            region_spots(&c, 1, x, y, true, 768)?,
            vec![json!([88 * 256, 48 * 256, 1, false])]
        );
        assert_eq!(local((x - 336) * 256, x, 768), 0);
        assert_eq!(local((x + 432) * 256 - 1, x, 768), 96 * 256 - 1);
        assert_ne!(cache_prefix("roads", 96), cache_prefix("roads", 768));
        Ok(())
    }
    #[test]
    fn compact_maps_and_independent_viewport() -> Result<()> {
        for (kind, n) in [
            ("roads", 12),
            ("contours", 12),
            ("vterrain", 24),
            ("vdem", 24),
        ] {
            let mut data = json!({"rows":(0..n*n).map(|i|json!([i,"data"])).collect::<Vec<_>>()});
            crop(&mut data, kind, 32);
            assert_eq!(data["rows"].as_array().unwrap().len(), n * n / 9);
        }
        let c = Connection::open_in_memory()?;
        initialize(&c)?;
        c.execute_batch("INSERT INTO users(name) VALUES ('a');")?;
        let _ = browser(
            &c,
            1,
            "plan",
            &json!({"sport":"ski","x":8,"y":8,"side":32,"terrain":0}),
        )?;
        let _ = browser(
            &c,
            1,
            "spot-add",
            &json!({"sport":"ski","x":30000,"y":31000,"kind":2}),
        )?;
        assert!(region_spots(&c, 1, 8, 8, true, 32)?.is_empty());
        assert_eq!(
            query_spots(&c, 1, [29000, 30000, 32000, 32000], None)?.len(),
            1
        );
        assert_eq!(
            query_spots(&c, 1, [33000000, 30000, 32000, 32000], None)?.len(),
            1
        );
        assert_eq!(region_spots(&c, 1, 72, 72, true, 32)?.len(), 1);
        Ok(())
    }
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
    #[tokio::test]
    async fn share_and_withdraw_ski_route() -> Result<()> {
        async fn payload(r: Response) -> Result<Value> {
            let bytes = axum::body::to_bytes(r.into_body(), 65536).await?;
            Ok(serde_json::from_slice(&bytes)?)
        }
        let c = Connection::open_in_memory()?;
        initialize(&c)?;
        c.execute_batch("PRAGMA foreign_keys=ON;INSERT INTO users(name) VALUES ('a'),('b');")?;
        let points = json!([[2200, 2200], [2300, 2370]]);
        let add = json!({"title":"Summit","sport":"ski","points":points});
        assert_eq!(browser(&c, 1, "trip-add", &add)?.status(), 200);
        let plan = json!({"trip":1,"sport":"ski","x":8,"y":8});
        let share = json!({"sport":"ski","id":1,"share":true});
        assert!(trip(&c, 2, 1, true)?.is_none());
        assert_eq!(browser(&c, 2, "trip-share", &share)?.status(), 403);
        assert_eq!(browser(&c, 2, "plan", &plan)?.status(), 400);
        assert_eq!(browser(&c, 1, "trip-share", &share)?.status(), 200);
        assert_eq!(trip(&c, 2, 1, true)?, Some(points));
        let ski = json!({"sport":"ski"});
        assert_eq!(
            payload(browser(&c, 2, "planner", &ski)?).await?["shared"],
            json!([[1, "Summit", false]])
        );
        assert!(trip(&c, 2, 1, false)?.is_none());
        assert_eq!(browser(&c, 2, "plan", &plan)?.status(), 200);
        assert_eq!(browser(&c, 1, "plan", &plan)?.status(), 200);
        assert_eq!(
            payload(watch(&c, 2, &ski)?).await?["path"],
            json!([[152, 152], [252, 322]])
        );
        assert_eq!(
            manifest(&c, 2, &selected(&c, 2, "ski")?, 8, 8, &json!([]))?["route"],
            "Summit"
        );
        assert_eq!(
            browser(
                &c,
                1,
                "trip-share",
                &json!({"sport":"ski","id":1,"share":false})
            )?
            .status(),
            200
        );
        assert!(selected(&c, 2, "ski")?["trip"].is_null());
        assert!(payload(watch(&c, 2, &ski)?).await?["path"].is_null());
        assert_eq!(
            payload(browser(&c, 2, "planner", &ski)?).await?["shared"],
            json!([])
        );
        assert_eq!(selected(&c, 1, "ski")?["trip"], 1);
        assert!(trip(&c, 2, 1, true)?.is_none());
        assert_eq!(browser(&c, 1, "trip-share", &share)?.status(), 200);
        assert_eq!(
            browser(&c, 1, "trip-remove", &json!({"id":1}))?.status(),
            200
        );
        assert_eq!(
            c.query_row("SELECT count(*) FROM shared_ski_routes", [], |r| r
                .get::<_, usize>(0))?,
            0
        );
        Ok(())
    }
}
