//! Somebody on the server: what they chose, and the run they are in.

use super::{
    clear::{Moving, OfTheGame},
    compare::{Reference, Target},
    hud::Extra,
    rank::Rank,
    run::Run,
    text,
    windows::OpenWindow,
};
use crate::ui::{Clearing, Groups, Panel, Place, Slot, View};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Without a checkpoint in the run and without any sign of life for this long,
/// a player is surely away: their play time stops until the next one.
const AWAY: i64 = 15 * 60;
/// The game server may tell twice that a player was put at the start.
const PLACED_TWICE: i64 = 2;
/// The preference with the panels that follow each other.
pub(super) const GROUPS: &str = "groups";

pub(super) struct Player {
    pub login: String,
    pub nickname: String,
    pub zone: String,
    pub ladder: i64,
    pub united: bool,
    pub spectator: bool,
    pub rank: Rank,
    pub theme: String,
    /// When to send everything again, for pictures that came late.
    pub(super) redraws: Vec<i64>,
    /// Without the reminder that a command has a shorter name.
    pub shortcuts_hidden: bool,
    /// Reads the statistics of all servers.
    pub all_stats: bool,
    /// Used a command once, so the welcome window stays away.
    pub knows_commands: bool,
    /// Saw once what the number of tracks cleared is.
    pub knows_cleared: bool,
    pub panels_hidden: bool,
    /// Panels they do not want while they drive.
    pub(super) clearing: Clearing,
    pub(super) moving: Moving,
    /// They never want the chat of the game.
    pub chat_hidden: bool,
    /// What was last asked for of what the game draws.
    pub(super) of_the_game: OfTheGame,
    /// Panels this player moved, resized or hid.
    pub places: BTreeMap<Panel, Place>,
    /// Those that follow each other.
    pub groups: Groups,
    /// Where each panel is now, see [`Place::stacked`].
    pub stack: BTreeMap<Panel, Place>,
    pub(super) on_screen: HashMap<Slot, OnScreen>,
    /// Something changed since `stack`.
    pub(super) unsettled: bool,
    /// Arranging the panels, and the one that was clicked.
    pub editing: Option<Option<Panel>>,
    /// Panels that are off until the player asks for them.
    pub extras: BTreeSet<Extra>,
    pub joined_at: i64,
    pub last_active: i64,
    /// When their play time was last saved.
    pub(super) counted_from: i64,
    /// Seconds of play since the last save, up to `driven_until`.
    pub(super) driven: i64,
    pub(super) driven_until: i64,
    /// Went through a checkpoint in this run.
    pub(super) on_the_way: bool,
    /// The panel of the other servers asks before it takes them away.
    pub(super) asked_before_leaving: bool,
    /// When the game put them at the start, which is no sign of life. Until
    /// then, nothing: on a new track, or back from the spectators.
    pub(super) placed_at: Option<i64>,
    /// Characters going by.
    pub(super) film: Option<super::film::Showing>,
    pub run: Run,
    /// Checkpoints of the run that just ended, until the next one starts.
    pub arrived: Vec<u32>,
    /// The run before this one, finished or not, until the first checkpoint, and what it was
    /// compared with. None once the player chose another record.
    pub before: Option<(Option<Reference>, Vec<u32>)>,
    /// Over the finish line, until the next start.
    pub finished: bool,
    pub id: i64,
    pub watching: Option<i64>,
    /// They were already there when Warden came, and it was not said whom they watch.
    pub watching_unknown: bool,
    pub target: Target,
    /// Whether the gap of the last sector is beside the total one.
    pub sector_gap: bool,
    /// Whether they read in the chat what happens in the sectors.
    pub sector_messages: bool,
    /// The run `/compare` uses now.
    pub reference: Option<Reference>,
    /// Told what they compare with once its checkpoints are there, at this time at the latest.
    pub awaits_times: Option<i64>,
    /// Who sent the last private message.
    pub answers_to: Option<String>,
    pub window: Option<OpenWindow>,
    /// Those it was opened from, the first one first.
    pub windows_before: Vec<OpenWindow>,
    pub(super) windows_opened: i64,
}

pub(super) fn places(preferences: &HashMap<String, String>) -> BTreeMap<Panel, Place> {
    let place = |p: Panel| Some((p, Place::parse(preferences.get(&p.preference())?)?));
    let mut places: BTreeMap<Panel, Place> = Panel::ALL.into_iter().filter_map(place).collect();
    // The buttons were narrower until 0.38.
    if let Some(menu) = places.get_mut(&Panel::Menu).filter(|menu| menu.moved) {
        *menu = menu.on_the_screen(Panel::Menu);
    }
    // Until 0.36, the gap had other looks, each at its own place.
    let other_look = preferences.get("gap").is_some_and(|look| look != "classic");
    // Both were one panel at first.
    if let Some(&together) = places.get(&Panel::Counter) {
        let alone = !places.contains_key(&Panel::Compare);
        if alone {
            places.insert(Panel::Compare, together);
            // It was the place of that look, not of the counter.
            if other_look {
                places.remove(&Panel::Counter);
            }
        }
    }
    if let Some(&together) = places.get(&Panel::Times)
        && !places.contains_key(&Panel::Secrecs)
    {
        places.insert(Panel::Secrecs, together);
        places.insert(Panel::Times, together.without_secrecs());
    }
    // Until 0.44, there was nothing above the secrecs.
    if let Some(&secrecs) = places.get(&Panel::Secrecs)
        && !places.contains_key(&Panel::BestCps)
    {
        places.insert(Panel::BestCps, secrecs.beside_secrecs());
    }
    if other_look && let Some(place) = places.get_mut(&Panel::Compare) {
        *place = Place { right: 0, up: 0, moved: false, ..*place };
    }
    places
}

/// What a panel shows, to send it again when it moves.
pub(super) struct OnScreen {
    pub view: View,
    /// It left the screen to the scoreboard, or to the race, and keeps its
    /// room: it comes back.
    pub aside: bool,
}

/// What was linked. Until 0.36, those that were moved left the others.
pub(super) fn groups(preferences: &HashMap<String, String>, places: &BTreeMap<Panel, Place>) -> Groups {
    let saved = preferences.get(GROUPS).and_then(|text| Groups::parse(text));
    saved.unwrap_or_else(|| Groups::without(|panel| places.get(&panel).is_some_and(|place| place.moved)))
}

impl Player {
    /// As the player chose it.
    pub fn place(&self, panel: Panel) -> Place {
        self.places.get(&panel).copied().unwrap_or(panel.usual())
    }

    /// Where it is on the screen now.
    pub fn place_now(&self, panel: Panel) -> Place {
        let place = self.place(panel);
        self.stack.get(&panel).map_or(place, |now| Place { right: now.right, up: now.up, ..place })
    }

    pub fn name(&self) -> String {
        text::colored(&self.nickname)
    }

    /// Times at the checkpoints passed so far, or of the run that just ended.
    pub fn progress(&self) -> &[u32] {
        if self.run.checkpoints().is_empty() { &self.arrived } else { self.run.checkpoints() }
    }

    /// Keeps the times of the run that ends here until the next one begins.
    pub fn end_run(&mut self, ended: Vec<u32>) {
        // Leaving again before the first checkpoint changes nothing.
        let before = if ended.is_empty() { self.before.take() } else { Some((self.reference.clone(), ended)) };
        self.forget_run();
        self.before = before;
    }

    pub fn forget_run(&mut self) {
        self.run = Run::default();
        self.before = None;
        self.arrived.clear();
        self.finished = false;
    }

    /// Not one who only stands on the track.
    pub(super) fn is_driving(&self) -> bool {
        self.on_the_way && !self.spectator
    }

    /// Not counted yet. All of it, except when they are surely away.
    pub(super) fn driving_since(&self, now: i64) -> i64 {
        let until = if self.on_the_way { now } else { now.min(self.last_active + AWAY) };
        if self.spectator { 0 } else { (until - self.driven_until).max(0) }
    }

    /// Before anything that changes the answer.
    pub(super) fn count_driving(&mut self, now: i64) {
        self.driven += self.driving_since(now);
        self.driven_until = now;
    }

    pub(super) fn wait_for_start(&mut self) {
        self.on_the_way = false;
        self.placed_at = None;
    }

    /// Put at the start by the game, not by themselves.
    pub(super) fn is_placed(&mut self, now: i64) -> bool {
        now - *self.placed_at.get_or_insert(now) <= PLACED_TWICE
    }

    /// Number of the next window, starting again after `limit`.
    pub fn next_block(&mut self, limit: i64) -> i64 {
        self.windows_opened = (self.windows_opened + 1) % limit;
        self.windows_opened
    }
}
