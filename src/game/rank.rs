//! Who may do what. This is the only place where rights are decided.

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub enum Rank {
    #[default]
    Player,
    Friend,
    Moderator,
    MasterAdmin,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Right {
    /// Join a members-only server at any time.
    AlwaysJoin,
    /// Skip the map without a vote.
    SkipMap,
    /// Queue the map again or go back to the previous one.
    ReplayMap,
    /// Restart the map at once, whatever others are driving.
    RestartMap,
    /// Remove maps queued by others.
    ManageQueue,
    /// Force the result of a vote.
    DecideVote,
    /// Add maps to the server or remove them.
    ManageMaps,
    /// Warn, kick, mute and ban.
    Moderate,
    /// Make friends and moderators, or take their rank away.
    ManageRanks,
    DeleteRecord,
    ServerSettings,
    Restart,
    /// See what everybody did.
    ReadLogs,
}

impl Rank {
    pub fn can(self, right: Right) -> bool {
        use Right::*;
        let needed = match right {
            AlwaysJoin | SkipMap => Rank::Friend,
            ReplayMap | ManageQueue | DecideVote | ManageMaps | Moderate => Rank::Moderator,
            ManageRanks | RestartMap | DeleteRecord | ServerSettings | Restart | ReadLogs => Rank::MasterAdmin,
        };
        self >= needed
    }

    pub fn title(self) -> &'static str {
        match self {
            Rank::Player => "Player",
            Rank::Friend => "Friend",
            Rank::Moderator => "Moderator",
            Rank::MasterAdmin => "MasterAdmin",
        }
    }
}
