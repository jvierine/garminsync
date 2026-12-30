use super::*;

// Login identifiers are private, including those created by Google sign-in.
pub const SCHEMA: &str = "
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

pub fn lists(c: &Connection, u: i64) -> Result<Value> {
    // The cells primary key deduplicates repeat imports and watch visits.
    let mut q = c.prepare(
        "WITH counts AS (
      SELECT p.uid,p.display_name,c.big,count(*) AS points
      FROM score_profiles p JOIN cells c ON c.uid=p.uid WHERE p.listed=1
      GROUP BY p.uid,c.big)
      SELECT big,display_name,points,uid=?,
        rank() OVER(PARTITION BY big ORDER BY points DESC) AS position
      FROM counts ORDER BY big,points DESC,display_name COLLATE NOCASE,uid",
    )?;
    let mut rows = q.query([u])?;
    let mut boards = json!({"tiles":[],"minis":[]});
    while let Some(r) = rows.next()? {
        let key = if r.get::<_, bool>(0)? {
            "tiles"
        } else {
            "minis"
        };
        boards[key].as_array_mut().unwrap().push(json!({
            "name":r.get::<_,String>(1)?,"points":r.get::<_,i64>(2)?,
            "me":r.get::<_,bool>(3)?,"rank":r.get::<_,i64>(4)?
        }));
    }
    Ok(boards)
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
}
