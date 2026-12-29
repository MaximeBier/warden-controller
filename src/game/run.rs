//! Follows the checkpoints of a player's current run.

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Run {
    checkpoints: Vec<u32>,
    /// False when some checkpoints are missing or come from before a restart
    /// of Warden. The game server is then asked to confirm the finish.
    trusted: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Finish {
    /// The player gave up or restarted.
    Abandoned,
    Valid {
        time: u32,
        checkpoints: Vec<u32>,
    },
    /// The time is real, but its checkpoints must be read from the game server.
    ToConfirm {
        time: u32,
    },
}

impl Run {
    /// Takes up a run that began before Warden was watching.
    pub fn resumed(checkpoints: Vec<u32>) -> Self {
        Self { checkpoints, trusted: false }
    }

    pub fn checkpoints(&self) -> &[u32] {
        &self.checkpoints
    }

    /// All checkpoints are of the same run.
    pub fn is_trusted(&self) -> bool {
        self.trusted && !self.checkpoints.is_empty()
    }

    /// Takes the checkpoints of a run that ends here, if they are all of the same run.
    pub fn give_up(&mut self) -> Option<Vec<u32>> {
        let run = std::mem::take(self);
        (run.trusted && !run.checkpoints.is_empty()).then_some(run.checkpoints)
    }

    /// `index` counts from 0 and starts again with each run.
    pub fn checkpoint(&mut self, index: usize, time: u32) {
        if index == 0 {
            *self = Self { checkpoints: vec![time], trusted: true };
        } else if index == self.checkpoints.len() && self.checkpoints.last().is_some_and(|&last| time >= last) {
            self.checkpoints.push(time);
        } else {
            self.checkpoints.clear();
            self.trusted = false;
        }
    }

    /// Ends the run. `count` is the number of checkpoints of the map, finish included.
    pub fn finish(&mut self, time: u32, count: Option<u32>) -> Finish {
        let run = std::mem::take(self);
        if time == 0 {
            return Finish::Abandoned;
        }
        let complete = is_complete(&run.checkpoints, time, count);
        if run.trusted && complete {
            Finish::Valid { time, checkpoints: run.checkpoints }
        } else {
            Finish::ToConfirm { time }
        }
    }
}

/// The last checkpoint is the finish line, and none is missing.
pub fn is_complete(checkpoints: &[u32], time: u32, count: Option<u32>) -> bool {
    checkpoints.last() == Some(&time)
        && checkpoints.is_sorted()
        && count.is_none_or(|n| n as usize == checkpoints.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drive(times: &[(usize, u32)]) -> Run {
        let mut run = Run::default();
        times.iter().for_each(|&(i, t)| run.checkpoint(i, t));
        run
    }

    #[test]
    fn complete_runs_are_valid() {
        let mut run = drive(&[(0, 10), (0, 12), (1, 20), (2, 30)]);
        assert_eq!(run.finish(30, Some(3)), Finish::Valid { time: 30, checkpoints: vec![12, 20, 30] });
        assert_eq!(run, Run::default());
        assert_eq!(drive(&[(0, 10)]).finish(0, Some(3)), Finish::Abandoned);
    }

    #[test]
    fn doubtful_runs_are_confirmed() {
        let confirm = Finish::ToConfirm { time: 30 };
        assert_eq!(drive(&[(0, 10), (2, 30)]).finish(30, Some(3)), confirm, "a checkpoint is missing");
        assert_eq!(drive(&[(0, 10), (1, 5), (2, 30)]).finish(30, Some(3)), confirm, "time goes back");
        assert_eq!(drive(&[(0, 10), (1, 30)]).finish(30, Some(3)), confirm, "too few checkpoints");
        assert_eq!(drive(&[]).finish(30, None), confirm);
        let mut resumed = Run::resumed(vec![10, 20]);
        resumed.checkpoint(2, 30);
        assert_eq!(resumed.finish(30, Some(3)), confirm, "it may mix two runs");
    }

    #[test]
    fn a_restart_after_resuming_is_trusted_again() {
        let mut run = Run::resumed(vec![10, 20]);
        run.checkpoint(0, 9);
        run.checkpoint(1, 18);
        assert_eq!(run.finish(18, Some(2)), Finish::Valid { time: 18, checkpoints: vec![9, 18] });
    }
}
