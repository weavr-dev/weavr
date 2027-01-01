//! The clock on the wall of this computer.

/// By how many milliseconds it differs from that of the world at the moment `ms`. The library of the
/// database knows when summer begins; where it cannot say, they are the same.
pub fn wall_offset(ms: i64) -> i64 {
    let asked = rusqlite::Connection::open_in_memory().and_then(|db| {
        let words = "SELECT unixepoch(?1, 'unixepoch', 'localtime') - ?1";
        db.query_row(words, [ms.div_euclid(1000)], |row| row.get::<_, i64>(0))
    });
    asked.map_or(0, |seconds| seconds * 1000)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whatever the zone of this computer is, in winter and in summer.
    #[test]
    fn it_is_whole_quarters_of_an_hour() {
        for ms in [1_798_761_600_000, 1_814_400_000_000] {
            let by = wall_offset(ms);
            assert!(by.abs() <= 14 * 3_600_000 && by % 900_000 == 0, "{by}");
        }
    }
}
