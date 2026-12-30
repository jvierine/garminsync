// Each award is immutable, even after the runner removes their private route.
// The deployment's point weights and tier thresholds stay outside the public repo.
use super::*;

pub const SCHEMA:&str="
CREATE TABLE IF NOT EXISTS first_seen(uid INTEGER REFERENCES users ON DELETE CASCADE,big INTEGER,x INTEGER,y INTEGER,started INTEGER,estimated INTEGER,PRIMARY KEY(uid,big,x,y)) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS first_by_date ON first_seen(uid,started);
CREATE TABLE IF NOT EXISTS discoveries(uid INTEGER REFERENCES users ON DELETE CASCADE,started INTEGER,tiles INTEGER,minis INTEGER,PRIMARY KEY(uid,started));
CREATE TABLE IF NOT EXISTS awards(uid INTEGER REFERENCES users ON DELETE CASCADE,identity TEXT,started INTEGER,base INTEGER,bonus INTEGER,combo INTEGER,PRIMARY KEY(uid,identity));
CREATE INDEX IF NOT EXISTS award_date ON awards(uid,started);";

fn rate(
    c: &Connection,
    tiles: usize,
    minis: usize,
    new_tiles: usize,
    new_minis: usize,
    chain: usize,
) -> Result<(usize, usize, usize)> {
    static RULE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let sql=RULE.get_or_init(||{
        let rule=std::fs::read_to_string("points.sql").unwrap_or_else(|_|"SELECT (tiles*10+minis)*(1+min(chain/5,4)),new_tiles*20+new_minis*2,1+min(chain/5,4) FROM stats".into());
        format!("WITH stats(tiles,minis,new_tiles,new_minis,chain) AS (VALUES(?,?,?,?,?)) {rule}")
    });
    let mut q = c.prepare_cached(sql)?;
    if !q.readonly() {
        return Err("Invalid scoring rule".into());
    }
    Ok(
        q.query_row(params![tiles, minis, new_tiles, new_minis, chain], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })?,
    )
}

// A streak extends as long as the runner enters distinct Tileinhos.
// Remaining in the same cell is neutral. Returning to an earlier cell breaks it.
pub fn grid([lat, lon]: [f64; 2]) -> (i32, i32) {
    (
        ((lon + 180.) * 131072. / 360.).floor() as i32,
        ((1. - lat.to_radians().tan().asinh() / std::f64::consts::PI) * 65536.).floor() as i32,
    )
}
fn streak(path: &[[f64; 2]]) -> usize {
    let mut seen = std::collections::HashSet::new();
    let mut prev = None;
    let (mut n, mut longest) = (0, 0);
    for &p in path {
        let cell = grid(p);
        if prev == Some(cell) {
            continue;
        }
        prev = Some(cell);
        if seen.insert(cell) {
            n += 1;
            longest = longest.max(n)
        } else {
            n = 0
        }
    }
    longest
}
pub fn award(
    c: &Connection,
    u: i64,
    identity: &str,
    start: i64,
    tiles: usize,
    minis: usize,
    path: &[[f64; 2]],
) -> Result<()> {
    if start < 0 || start > scores::now() {
        return Ok(());
    }
    let (a, b) = c
        .query_row(
            "SELECT tiles,minis FROM discoveries WHERE uid=? AND started=?",
            params![u, start],
            |r| Ok((r.get::<_, usize>(0)?, r.get::<_, usize>(1)?)),
        )
        .optional()?
        .unwrap_or_default();
    let (base, bonus, combo) = rate(
        c,
        tiles,
        minis,
        a.min(tiles),
        b.min(minis),
        streak(path).min(minis),
    )?;
    c.execute(
        "INSERT OR IGNORE INTO awards VALUES(?,?,?,?,?,?)",
        params![u, identity, start, base, bonus, combo],
    )?;
    Ok(())
}
pub fn migrate(c: &Connection) -> Result<()> {
    c.execute_batch(SCHEMA)?;
    // Only pre-migration activities lack a ledger. Reconstruct estimated
    // discovery dates in chronological order, restricted to credited cells.
    let mut q=c.prepare("SELECT uid,identity,started,tiles,minis,trace FROM activities a WHERE NOT EXISTS(SELECT 1 FROM awards w WHERE w.uid=a.uid AND w.identity=a.identity) AND started<=unixepoch() ORDER BY started")?;
    let mut rows = q.query([])?;
    while let Some(r) = rows.next()? {
        let user = r.get::<_, i64>(0)?;
        let start = r.get::<_, i64>(2)?;
        let path = serde_json::from_str::<Vec<[f64; 2]>>(&r.get::<_, String>(5)?)?;
        if start > 0 {
            let mut add=c.prepare_cached("INSERT OR IGNORE INTO first_seen SELECT uid,big,x,y,?1,1 FROM cells WHERE uid=?2 AND big=?3 AND x=?4 AND y=?5")?;
            for &p in &path {
                let (x, y) = grid(p);
                add.execute(params![start, user, 0, x, y])?;
                add.execute(params![start, user, 1, x / 8 * 8, y / 8 * 8])?;
            }
            c.execute("INSERT OR IGNORE INTO discoveries SELECT uid,started,sum(big),sum(1-big) FROM first_seen WHERE uid=? AND started=? GROUP BY uid,started",params![user,start])?;
        }
        award(
            c,
            r.get(0)?,
            &r.get::<_, String>(1)?,
            r.get(2)?,
            r.get(3)?,
            r.get(4)?,
            &path,
        )?;
    }
    Ok(())
}
pub fn totals(
    c: &Connection,
    u: i64,
    tiles: usize,
    minis: usize,
    monday: i64,
) -> Result<[usize; 2]> {
    // Coverage-only imports get lifetime discovery credit once. Without
    // an activity date they cannot be attributed to any particular week.
    let discovery = rate(c, 0, 0, tiles, minis, 0)?.1;
    let (base,week)=c.query_row("SELECT coalesce(sum(base),0),coalesce(sum(base+bonus) FILTER(WHERE started>=? AND started<?),0) FROM awards WHERE uid=?",params![monday,monday+604800,u],|r|Ok((r.get::<_,usize>(0)?,r.get(1)?)))?;
    Ok([base + discovery, week])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn discoveries_combos_and_repeat_runs() -> Result<()> {
        let mut db = Connection::open_in_memory()?;
        initialize(&db)?;
        db.execute_batch("PRAGMA foreign_keys=ON;INSERT INTO users(name) VALUES('runner'); INSERT INTO devices(token,uid) VALUES('d',1);")?;
        let start = scores::now() - 604800;
        let mut run = json!({"keys":["p65536/65536","65536/65536","65537/65536","65538/65536","65539/65536","65540/65536"],
            "offset":0,"last":true,"started":start,
            "track":[-10,10,-10,310,-10,610,-10,860,-10,1190]});
        scores::push(&mut db, 1, "d", &run)?;
        let first = activities::list(&db, 1, &json!({}))?["runs"][0]["points"]
            .as_u64()
            .unwrap();
        let board = scores::lists(&db, 1)?;
        assert_eq!(board["points"]["lifetime"][0]["points"], first);
        assert_eq!(board["points"]["week"], json!([]));
        assert_eq!(
            db.query_row("SELECT combo FROM awards", [], |r| r.get::<_, usize>(0))?,
            2
        );
        run["started"] = json!(start + 604800);
        for _ in 0..2 {
            scores::push(&mut db, 1, "d", &run)?;
        }
        let board = scores::lists(&db, 1)?;
        let repeat = board["points"]["week"][0]["points"].as_u64().unwrap();
        assert!(repeat > 0 && repeat < first);
        assert_eq!(board["points"]["lifetime"][0]["points"], first + repeat);
        db.execute("DELETE FROM activities", [])?;
        scores::push(&mut db, 1, "d", &run)?;
        assert_eq!(board, scores::lists(&db, 1)?);
        db.execute("UPDATE score_profiles SET listed=0", [])?;
        assert_eq!(scores::lists(&db, 1)?["points"]["lifetime"], json!([]));
        Ok(())
    }
}
