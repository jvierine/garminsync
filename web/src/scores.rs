use super::*;

// Login identifiers are private, including those created by Google sign-in.
pub const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS activity_bests(
 uid INTEGER REFERENCES users ON DELETE CASCADE, week INTEGER,
 tiles INTEGER, minis INTEGER, side INTEGER, tile_side INTEGER NOT NULL DEFAULT 0, PRIMARY KEY(uid,week));
CREATE TABLE IF NOT EXISTS run_chunks(
 token TEXT REFERENCES devices(token) ON DELETE CASCADE, started INTEGER,
 pos INTEGER,cells TEXT,stamp INTEGER, PRIMARY KEY(token,started,pos));
CREATE TABLE IF NOT EXISTS score_profiles(
 uid INTEGER PRIMARY KEY REFERENCES users ON DELETE CASCADE,
 display_name TEXT NOT NULL, listed INTEGER NOT NULL DEFAULT 1);
CREATE TRIGGER IF NOT EXISTS new_score_profile AFTER INSERT ON users BEGIN
 INSERT INTO score_profiles(uid,display_name) VALUES(new.id,'Runner '||hex(randomblob(4)));
END;
INSERT OR IGNORE INTO score_profiles(uid,display_name)
 SELECT id,'Runner '||hex(randomblob(4)) FROM users;";

pub fn profile(c: &Connection, u: i64) -> Result<Value> {
    Ok(c.query_row(
        "SELECT display_name,listed FROM score_profiles WHERE uid=?",
        [u],
        |r| Ok(json!({"name":r.get::<_,String>(0)?,"listed":r.get::<_,bool>(1)?})),
    )?)
}

pub fn save(c: &Connection, u: i64, v: &Value) -> Result<Response> {
    let name = arg(v, "name").trim();
    let Some(listed) = v["listed"].as_bool() else {
        return Ok(fail(400, "Choose whether to appear in high scores."));
    };
    if name.chars().count() > 30
        || !name.chars().any(char::is_alphanumeric)
        || !name
            .chars()
            .all(|ch| ch.is_alphanumeric() || " ._-'’".contains(ch))
    {
        return Ok(fail(400,"Use 1–30 characters with letters or numbers. Spaces, periods, underscores, hyphens and apostrophes are allowed."));
    }
    c.execute(
        "UPDATE score_profiles SET display_name=?,listed=? WHERE uid=?",
        params![name, listed, u],
    )?;
    Ok(Json(profile(c, u)?).into_response())
}

// Week starts at 00:00 UTC on Monday. The first Monday after Unix epoch was Jan 5.
fn week(t: i64) -> i64 {
    (t - 345600).div_euclid(604800)
}
pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

// At each occupied cell the largest square ending there extends the smallest
// of the three adjacent squares. Missing neighbours contribute zero.
fn square(points: &mut Vec<(u32, u32)>) -> usize {
    points.sort_unstable();
    points.dedup();
    let mut best = 0;
    let mut prev = HashMap::new();
    let mut col = HashMap::new();
    let mut last = None;
    for &(x, y) in points.iter() {
        if last != Some(x) {
            std::mem::swap(&mut prev, &mut col);
            col.clear();
            if last != x.checked_sub(1) {
                prev.clear();
            }
            last = Some(x);
        }
        let up = y.wrapping_sub(1);
        let n = 1 + *prev
            .get(&y)
            .unwrap_or(&0)
            .min(prev.get(&up).unwrap_or(&0))
            .min(col.get(&up).unwrap_or(&0));
        col.insert(y, n);
        best = best.max(n);
    }
    best
}

// The keys have already passed merge_cells validation. Only independent
// weekly maxima are persisted, so re-importing an activity is harmless.
pub fn record(c: &Connection, u: i64, started: i64, keys: &Value) -> Result<()> {
    if started > now() || started < 0 {
        return Ok(());
    }
    let mut tiles = vec![];
    let mut minis = vec![];
    for item in keys.as_array().ok_or("keys")? {
        let key = item.as_str().ok_or("key")?;
        let (x, y) = key.trim_start_matches('p').split_once('/').ok_or("cell")?;
        let pt = (x.parse::<u32>()?, y.parse::<u32>()?);
        if key.starts_with('p') {
            // Parent origins use zoom-17 coordinates, eight cells apart.
            tiles.push((pt.0 / 8, pt.1 / 8));
        } else {
            minis.push(pt);
        }
    }
    let side = square(&mut minis);
    let tile_side = square(&mut tiles);
    let bucket = if started == 0 { -1 } else { week(started) };
    c.execute(
        "INSERT INTO activity_bests(uid,week,tiles,minis,side,tile_side) VALUES(?,?,?,?,?,?)
      ON CONFLICT(uid,week) DO UPDATE SET tiles=max(tiles,excluded.tiles),
      minis=max(minis,excluded.minis),side=max(side,excluded.side),
      tile_side=max(tile_side,excluded.tile_side)",
        params![u, bucket, tiles.len(), minis.len(), side, tile_side],
    )?;
    Ok(())
}

pub fn push(c: &mut Connection, u: i64, token: &str, v: &Value) -> Result<()> {
    let started = v["started"].as_i64().unwrap_or(0);
    if started <= 0 {
        insert(c, u, &v["keys"])?;
        return Ok(());
    }
    let tx = c.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    merge_run(&tx, u, &v["keys"], started)?;
    let offset = v["offset"].as_u64().ok_or("offset")?;
    let last = v["last"].as_bool().ok_or("last")?;
    let batch = v["keys"].as_array().ok_or("keys")?;
    if (batch.is_empty() && (!last || offset != 0)) || batch.len() > 70 || offset > 500000 {
        return Err("invalid batch".into());
    }
    // Keep incomplete uploads separate per device. A retry replaces the same chunk.
    tx.execute(
        "INSERT OR REPLACE INTO run_chunks VALUES(?,?,?,?,unixepoch())",
        params![token, started, offset, v["keys"].to_string()],
    )?;
    if last {
        let mut keys = vec![];
        let mut q = tx
            .prepare("SELECT pos,cells FROM run_chunks WHERE token=? AND started=? ORDER BY pos")?;
        let mut rows = q.query(params![token, started])?;
        let mut complete = true;
        while let Some(row) = rows.next()? {
            if row.get::<_, usize>(0)? != keys.len() {
                complete = false;
                break;
            }
            keys.extend(serde_json::from_str::<Vec<Value>>(
                &row.get::<_, String>(1)?,
            )?);
        }
        if complete && keys.len() == offset as usize + batch.len() {
            let keys = Value::Array(keys);
            record(&tx, u, started, &keys)?;
            activities::save(
                &tx,
                u,
                "Tile Run",
                started,
                &keys,
                &v["track"],
                v["metres"].as_i64(),
            )?;
        }
        drop(rows);
        drop(q);
        tx.execute(
            "DELETE FROM run_chunks WHERE token=? AND started=?",
            params![token, started],
        )?;
    }
    tx.commit()?;
    Ok(())
}

#[derive(Default)]
struct Runner {
    name: String,
    me: bool,
    points: [usize; 2],
    totals: [usize; 4],
    best: [usize; 4],
    weekly: [usize; 4],
}
fn boards<const N: usize>(
    runners: &[Runner],
    select: fn(&Runner) -> [usize; N],
    keys: [&str; N],
) -> Value {
    let mut out = json!({});
    for (i, key) in keys.iter().enumerate() {
        let mut rows: Vec<_> = runners
            .iter()
            .map(|r| (select(r)[i], r))
            .filter(|(n, _)| *n > 0)
            .collect();
        rows.sort_by_key(|(n, _)| std::cmp::Reverse(*n));
        let (mut rank, mut last) = (0, 0);
        out[*key] = Value::Array(
            rows.into_iter()
                .enumerate()
                .map(|(idx, (n, r))| {
                    if last != n {
                        last = n;
                        rank = idx + 1;
                    }
                    json!({"name":r.name,"points":n,"me":r.me,"rank":rank})
                })
                .collect(),
        );
    }
    out
}

pub fn lists(c: &Connection, u: i64) -> Result<Value> {
    let mut runners = vec![];
    let mut users=c.prepare("SELECT uid,display_name FROM score_profiles WHERE listed=1 ORDER BY display_name COLLATE NOCASE,uid")?;
    let mut cells = c.prepare("SELECT x,y FROM cells WHERE uid=? AND big=0 ORDER BY x,y")?;
    let mut parents = c.prepare("SELECT x/8,y/8 FROM cells WHERE uid=? AND big=1 ORDER BY x,y")?;
    let mut bests =
        c.prepare("SELECT week,tiles,minis,side,tile_side FROM activity_bests WHERE uid=?")?;
    let current = week(now());
    let mut rows = users.query([])?;
    while let Some(row) = rows.next()? {
        let id = row.get::<_, i64>(0)?;
        let mut r = Runner {
            name: row.get(1)?,
            me: id == u,
            ..Default::default()
        };
        let mut pts = cells
            .query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut tiles = parents
            .query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        r.points = points::totals(c, id, tiles.len(), pts.len(), current * 604800 + 345600)?;
        r.totals = [tiles.len(), pts.len(), square(&mut pts), square(&mut tiles)];
        let mut history = bests.query([id])?;
        while let Some(h) = history.next()? {
            for i in 0..r.best.len() {
                let n = h.get(i + 1)?;
                r.best[i] = r.best[i].max(n);
                if h.get::<_, i64>(0)? == current {
                    r.weekly[i] = n;
                }
            }
        }
        runners.push(r);
    }
    let keys = ["tiles", "minis", "uber", "ubertile"];
    let mut result = boards(&runners, |r| r.totals, keys);
    result["points"] = boards(&runners, |r| r.points, ["lifetime", "week"]);
    result["best"] = boards(&runners, |r| r.best, keys);
    result["week"] = boards(&runners, |r| r.weekly, keys);
    Ok(result)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn private_logins_ties_and_visibility() -> Result<()> {
        let c = Connection::open_in_memory()?;
        initialize(&c)?;
        c.execute_batch(
            "PRAGMA foreign_keys=ON; DROP TRIGGER new_score_profile; DROP TABLE score_profiles;
          INSERT INTO users(name) VALUES('private1');
        ",
        )?;
        initialize(&c)?;
        c.execute_batch(
            "INSERT INTO users(name) VALUES('private2'),('private3'),('unused');
          INSERT OR IGNORE INTO cells VALUES(1,1,12345,67890),(1,1,12345,67890),(2,1,1,1),
          (2,0,1,1),(3,1,1,1),(3,1,2,1);",
        )?;
        let a = lists(&c, 1)?;
        assert!(!a.to_string().contains("private"));
        assert_eq!(a["tiles"].as_array().unwrap().len(), 3);
        assert_eq!(a["tiles"][0]["points"], 2);
        assert_eq!(a["tiles"][1]["rank"], 2);
        assert_eq!(a["tiles"][2]["rank"], 2);
        assert_eq!(a["minis"].as_array().unwrap().len(), 1);
        assert_eq!(a["minis"][0]["me"], false);
        assert_eq!(
            save(&c, 3, &json!({"name":"bad@email","listed":true}))?.status(),
            400
        );
        assert_eq!(
            save(&c, 3, &json!({"name":" Åse ","listed":false}))?.status(),
            200
        );
        initialize(&c)?;
        assert_eq!(profile(&c, 3)?, json!({"name":"Åse","listed":false}));
        let hidden = lists(&c, 3)?;
        assert_eq!(hidden["tiles"][0]["rank"], 1);
        assert!(!hidden.to_string().contains("Åse"));
        assert_eq!(
            save(&c, 3, &json!({"name":"Åse","listed":true}))?.status(),
            200
        );
        assert_eq!(
            lists(&c, 3)?["tiles"][0],
            json!({"name":"Åse","points":2,"rank":1,"me":true})
        );
        c.execute("DELETE FROM users WHERE id=3", [])?;
        assert!(profile(&c, 3).is_err());
        Ok(())
    }

    #[test]
    fn square_requires_every_cell() {
        let mut grid: Vec<_> = (0..8).flat_map(|x| (0..8).map(move |y| (x, y))).collect();
        assert_eq!(square(&mut grid), 8);
        grid.retain(|p| *p != (4, 4));
        grid.push((0, 0));
        assert_eq!(square(&mut grid), 4);
        assert_eq!(square(&mut vec![(0, 1), (0, 2), (2, 1), (2, 2)]), 1);
    }
    #[test]
    fn boundaries_retries_and_revisits() -> Result<()> {
        assert_eq!(week(345599), -1);
        assert_eq!(week(345600), 0);
        let mut c = Connection::open_in_memory()?;
        initialize(&c)?;
        c.execute_batch("PRAGMA foreign_keys=ON; INSERT INTO users(name) VALUES('runner'); INSERT INTO devices(token,uid) VALUES('watch',1);")?;
        let ts = now();
        push(&mut c, 1, "watch", &json!({"keys":["0/0","1/0","p0/0"]}))?;
        assert_eq!(lists(&c, 1)?["best"]["minis"], json!([]));
        let first = json!({"started":ts,"offset":0,"last":false,"keys":["0/0","1/0","p0/0"]});
        let last = json!({"started":ts,"offset":3,"last":true,"keys":["0/1","1/1","1/1"]});
        for _ in 0..2 {
            push(&mut c, 1, "watch", &first)?;
        }
        assert_eq!(lists(&c, 1)?["week"]["tiles"], json!([]));
        for _ in 0..2 {
            push(&mut c, 1, "watch", &last)?;
        }
        record(&c, 1, ts, &json!(["2/0", "2/1", "p0/0", "p8/8"]))?;
        record(&c, 1, ts - 604800, &json!(["p0/0", "p8/8", "p16/16"]))?;
        let b = lists(&c, 1)?;
        assert_eq!(b["week"]["minis"][0]["points"], 4);
        assert_eq!(b["week"]["tiles"][0]["points"], 2);
        assert_eq!(b["week"]["uber"][0]["points"], 2);
        assert_eq!(b["best"]["tiles"][0]["points"], 3);
        assert_eq!(b["uber"][0]["points"], 2);
        assert_eq!(
            c.query_row("SELECT count(*) FROM run_chunks", [], |r| r
                .get::<_, usize>(0))?,
            0
        );
        c.execute("UPDATE score_profiles SET listed=0", [])?;
        assert_eq!(lists(&c, 1)?["best"]["tiles"], json!([]));
        Ok(())
    }

    #[test]
    fn parent_squares_respect_activity_and_week_boundaries() -> Result<()> {
        let mut c = Connection::open_in_memory()?;
        c.execute_batch("CREATE TABLE activity_bests(uid INTEGER,week INTEGER,tiles INTEGER,minis INTEGER,side INTEGER,PRIMARY KEY(uid,week)); INSERT INTO activity_bests VALUES(1,-1,12,88,5);")?;
        initialize(&c)?;
        c.execute("INSERT INTO users(name) VALUES('runner')", [])?;
        let grid = json!(["p8/8", "p16/8", "p8/16", "p16/16", "p16/16"]);
        insert(&mut c, 1, &grid)?;
        let before = lists(&c, 1)?;
        assert_eq!(before["ubertile"][0]["points"], 2);
        assert_eq!(before["best"]["uber"][0]["points"], 5);
        assert_eq!(before["best"]["ubertile"], json!([]));
        let ts = now();
        record(&c, 1, ts - 604800, &grid)?;
        record(&c, 1, ts, &json!(["p8/8", "p16/8", "p8/16"]))?;
        record(&c, 1, ts, &json!(["p16/16"]))?;
        let scores = lists(&c, 1)?;
        assert_eq!(scores["best"]["ubertile"][0]["points"], 2);
        assert_eq!(scores["week"]["ubertile"][0]["points"], 1);
        assert_eq!(scores["week"]["uber"], json!([]));
        Ok(())
    }
}
