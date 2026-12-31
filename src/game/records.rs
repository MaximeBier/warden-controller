//! Leaderboard of one map.

#[derive(Debug, Clone, PartialEq)]
pub struct Record {
    pub login: String,
    pub nickname: String,
    pub time: u32,
    pub set_at: i64,
    /// Cumulative times, empty when unknown.
    pub checkpoints: Vec<u32>,
}

/// Records sorted by time. Equal times keep the first one ahead.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Leaderboard {
    records: Vec<Record>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Improvement {
    pub rank: usize,
    /// Rank and time before this run.
    pub previous: Option<(usize, u32)>,
}

impl Leaderboard {
    pub fn new(mut records: Vec<Record>) -> Self {
        records.sort_by_key(|r| (r.time, r.set_at));
        Self { records }
    }

    pub fn all(&self) -> &[Record] {
        &self.records
    }

    pub fn best(&self) -> Option<&Record> {
        self.records.first()
    }

    /// Rank (from 1) and record of a player.
    pub fn of(&self, login: &str) -> Option<(usize, &Record)> {
        self.of_any(&[login])
    }

    /// The same for a player with several accounts: their best record.
    pub fn of_any(&self, logins: &[&str]) -> Option<(usize, &Record)> {
        self.records.iter().enumerate().find(|(_, r)| logins.contains(&&*r.login)).map(|(i, r)| (i + 1, r))
    }

    /// Rank of the player when this time is exactly their record.
    pub fn equaled(&self, login: &str, time: u32) -> Option<usize> {
        self.of(login).filter(|(_, r)| r.time == time).map(|(rank, _)| rank)
    }

    /// Adds a run. Returns `None` when it does not beat the player's record.
    pub fn submit(&mut self, record: Record) -> Option<Improvement> {
        let login = record.login.clone();
        self.submit_as(record, &[&login])
    }

    /// The same with one record for all these accounts.
    pub fn submit_as(&mut self, record: Record, accounts: &[&str]) -> Option<Improvement> {
        let previous = self.of_any(accounts).map(|(rank, r)| (rank, r.time));
        if previous.is_some_and(|(_, time)| time <= record.time) {
            return None;
        }
        self.records.retain(|r| !accounts.contains(&&*r.login));
        let index = self.records.partition_point(|r| r.time <= record.time);
        self.records.insert(index, record);
        Some(Improvement { rank: index + 1, previous })
    }

    /// Everybody's login and time, best first.
    pub fn times(&self) -> Vec<(String, u32)> {
        self.records.iter().map(|r| (r.login.clone(), r.time)).collect()
    }

    /// Adds the times a service will only show later.
    pub fn catch_up(&mut self, sent: Vec<Record>) {
        for record in sent {
            self.submit(record);
        }
    }

    /// Adds the checkpoints of a record that had none.
    pub fn complete(&mut self, login: &str, checkpoints: Vec<u32>) {
        if let Some(record) = self.records.iter_mut().find(|r| r.login == login) {
            record.checkpoints = checkpoints;
        }
    }

    pub fn remove(&mut self, login: &str) {
        self.records.retain(|r| r.login != login);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(login: &str, time: u32) -> Record {
        Record { login: login.into(), nickname: login.into(), time, set_at: 0, checkpoints: vec![] }
    }

    #[test]
    fn ranks_follow_times_and_ties_keep_the_first() {
        let mut board = Leaderboard::new(vec![rec("a", 300), rec("b", 100)]);
        assert_eq!(board.submit(rec("c", 100)), Some(Improvement { rank: 2, previous: None }));
        assert_eq!(board.submit(rec("a", 300)), None);
        assert_eq!(board.submit(rec("a", 99)), Some(Improvement { rank: 1, previous: Some((3, 300)) }));
        assert_eq!(board.all().iter().map(|r| r.login.as_str()).collect::<Vec<_>>(), ["a", "b", "c"]);
    }

    #[test]
    fn two_accounts_of_a_player_have_one_record() {
        let mut board = Leaderboard::new(vec![rec("a", 100), rec("b", 200)]);
        assert_eq!(board.submit_as(rec("a2", 150), &["a", "a2"]), None);
        assert_eq!(
            board.submit_as(rec("a2", 90), &["a", "a2"]),
            Some(Improvement { rank: 1, previous: Some((1, 100)) })
        );
        assert_eq!(board.all().iter().map(|r| r.login.as_str()).collect::<Vec<_>>(), ["a2", "b"]);
    }
}
