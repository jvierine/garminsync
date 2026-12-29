// Cells are append-only for the lifetime of an account. A changed count
// invalidates the snapshot, including during a multi-request transfer.
use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};

const PAGE: usize = 336;

pub fn count(c: &Connection, uid: i64) -> Result<i64> {
    Ok(
        c.query_row("SELECT count(*) FROM cells WHERE uid=?", [uid], |r| {
            r.get(0)
        })?,
    )
}

pub fn page(c: &Connection, uid: i64, v: &Value) -> Result<Value> {
    let tx = c.unchecked_transaction()?;
    let version = count(&tx, uid)?;
    let Some(offset) = v["page"].as_u64().filter(|p| *p < 1500) else {
        return Err("invalid page".into());
    };
    if v["version"] != version {
        return Ok(json!({"status":"changed","version":version}));
    }
    // One 28-bit row-major parent address, independent visited flag and
    // eight row masks. A mini never implies its parent was awarded.
    let mut q=tx.prepare("SELECT (y/8)*16384+x/8 AS k, big, x%8, y%8 FROM cells WHERE uid=?1 AND (y/8)*16384+x/8 >= ?2 ORDER BY k")?;
    let start = v["start"].as_u64().filter(|n| *n < 1 << 28).unwrap_or(0);
    let mut rows = q.query(params![uid, start])?;
    let mut buf = Vec::with_capacity(PAGE * 12);
    let mut prev = None;
    let mut next = None;
    let mut first = None;
    while let Some(r) = rows.next()? {
        let k = r.get::<_, u32>(0)?;
        if prev != Some(k) {
            if buf.len() == PAGE * 12 {
                next = Some(k);
                break;
            }
            first.get_or_insert(k);
            buf.extend_from_slice(&k.to_le_bytes());
            buf.extend_from_slice(&[0; 8]);
            prev = Some(k);
        }
        let i = buf.len() - 12;
        if r.get::<_, bool>(1)? {
            buf[i + 3] |= 16;
        } else {
            buf[i + 4 + r.get::<_, usize>(3)?] |= 1 << r.get::<_, u8>(2)?;
        }
    }
    Ok(
        json!({"status":"world","version":version,"page":offset,"first":first,"last":prev,"next":next,"data":STANDARD.encode(buf)}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn worldwide() -> Result<()> {
        let mut c = Connection::open_in_memory()?;
        initialize(&c)?;
        c.execute_batch("INSERT INTO users(id,name) VALUES(1,'a'),(2,'b');")?;
        let keys: Vec<_> = (0..PAGE).map(|x| format!("p{}/0", x * 8)).collect();
        insert(&mut c, 1, &json!(keys))?;
        insert(&mut c, 1, &json!(["0/0", "7/7", "131071/131071"]))?;
        let n = PAGE + 3;
        let first = page(&c, 1, &json!({"page":0,"version":n}))?;
        let data = STANDARD.decode(arg(&first, "data"))?;
        assert_eq!(data.len(), PAGE * 12);
        assert_eq!(&data[..12], &[0, 0, 0, 16, 1, 0, 0, 0, 0, 0, 0, 128]);
        let req = json!({"page":1,"start":first["next"],"version":n});
        let last = page(&c, 1, &req)?;
        assert_eq!(
            STANDARD.decode(arg(&last, "data"))?,
            [255, 255, 255, 15, 0, 0, 0, 0, 0, 0, 0, 128]
        );
        assert!(last["next"].is_null());
        assert_eq!(page(&c, 2, &json!({"version":0,"page":0}))?["data"], "");
        insert(&mut c, 1, &json!(["1/1"]))?;
        assert_eq!(page(&c, 1, &req)?["status"], "changed");
        Ok(())
    }
}
