//! Panels that follow each other: below the first one of a group stand the
//! others, each as high as what it shows now.

use super::layout::{Area, Panel, Place, SIDE, TOP, tenths};

/// Until the player links others.
const USUAL: [&[Panel]; 2] =
    [&[Panel::Local, Panel::Rpg, Panel::Dedi, Panel::Tmx], &[Panel::Servers, Panel::Week, Panel::Tiles]];
/// Between two of them, in tenths, and between two columns when one is full.
const GAP: i32 = 4;
const BESIDE: f32 = 2.9;
/// The lists end here in their usual place: the best CPs, the secrecs and the best times are below.
const LISTS_END: i32 = -265;

/// From top to bottom. A panel in none of them stands alone.
#[derive(Debug, Clone, PartialEq)]
pub struct Groups(Vec<Vec<Panel>>);

impl Default for Groups {
    fn default() -> Self {
        Self::without(|_| false)
    }
}

impl Groups {
    /// Before anything was linked, a panel that was moved left the others.
    pub fn without(moved: impl Fn(Panel) -> bool) -> Self {
        Self(USUAL.map(|group| group.iter().copied().filter(|&p| !moved(p)).collect()).into()).tidy()
    }

    /// As it is saved.
    pub fn parse(text: &str) -> Option<Self> {
        let mut seen = Vec::new();
        let mut read = |name: &str| {
            let panel = Panel::ALL.into_iter().find(|p| p.may_link() && p.title().eq_ignore_ascii_case(name))?;
            (!seen.contains(&panel)).then(|| seen.push(panel)).map(|()| panel)
        };
        let groups = text.split(';').map(|group| group.split('>').filter_map(&mut read).collect()).collect();
        let mut groups = Self(groups).tidy();
        // It came later than the others: below the server switch until the player says otherwise.
        if !seen.contains(&Panel::Week) {
            groups.attach(&[Panel::Week], Panel::Servers);
        }
        (!text.is_empty()).then_some(groups)
    }

    pub fn save(&self) -> String {
        let group = |g: &Vec<Panel>| g.iter().map(|p| p.title().to_lowercase()).collect::<Vec<_>>().join(">");
        // Nothing linked is not the same as nothing chosen.
        let alone = self.of(Panel::Week).len() == 1;
        let alone = alone.then(|| vec![Panel::Week]);
        format!("{};", self.0.iter().chain(&alone).map(group).collect::<Vec<_>>().join(";"))
    }

    fn tidy(mut self) -> Self {
        self.0.retain(|group| group.len() > 1);
        self
    }

    /// The panel with those it is linked to.
    pub fn of(&self, panel: Panel) -> Vec<Panel> {
        self.0.iter().find(|group| group.contains(&panel)).cloned().unwrap_or_else(|| vec![panel])
    }

    /// Every panel once, also those that stand alone.
    pub fn all(&self) -> Vec<Vec<Panel>> {
        Panel::ALL.into_iter().map(|p| (p, self.of(p))).filter(|(p, group)| group[0] == *p).map(|(_, g)| g).collect()
    }

    /// The one it follows.
    pub fn above(&self, panel: Panel) -> Option<Panel> {
        let group = self.of(panel);
        group.iter().position(|p| *p == panel)?.checked_sub(1).map(|i| group[i])
    }

    pub fn take_out(&mut self, panel: Panel) {
        self.0.iter_mut().for_each(|group| group.retain(|p| *p != panel));
        *self = std::mem::take(self).tidy();
    }

    /// Links these, in this order, right below `above`, or above all in its group.
    fn insert(&mut self, panels: &[Panel], beside: Panel, below: bool) {
        self.0.iter_mut().for_each(|group| group.retain(|p| !panels.contains(p)));
        let mut group = self.of(beside);
        self.0.retain(|g| !g.contains(&beside));
        let at = group.iter().position(|p| *p == beside).unwrap_or(0) + usize::from(below);
        group.splice(at..at, panels.iter().copied());
        self.0.push(group);
        *self = std::mem::take(self).tidy();
    }

    pub fn attach(&mut self, panels: &[Panel], above: Panel) {
        if !panels.contains(&above) {
            self.insert(panels, above, true);
        }
    }

    /// These are at the usual place of the first one: they follow those that
    /// still are there, `there`, in the usual order.
    pub fn bring_back(&mut self, panels: &[Panel], there: impl Fn(Panel) -> bool) {
        let Some(column) = USUAL.iter().find(|column| column.contains(&panels[0])) else { return };
        let mut groups = column.iter().filter(|p| !panels.contains(p)).map(|&p| self.of(p));
        let Some(group) = groups.find(|group| column.contains(&group[0]) && there(group[0])) else { return };
        let rank = |panel: &Panel| column.iter().position(|p| p == panel);
        match group.iter().find(|p| rank(p) > rank(&panels[0])) {
            Some(&next) => self.insert(panels, next, false),
            None => self.insert(panels, group[group.len() - 1], true),
        }
    }
}

/// Where the left side of a panel goes, below one on the same side of the screen.
fn left_below((x, _, width, _): Area, own: f32) -> f32 {
    if is_right((x, 0.0, width, 0.0)) { x + width - own } else { x }
}

fn is_right((x, _, width, _): Area) -> bool {
    x + width / 2.0 > 0.0
}

impl Place {
    /// At the top of the group that `other` was the first of.
    pub fn in_place_of(self, panel: Panel, other: Panel, place: Self) -> Self {
        let area = place.area(other);
        let (x, y, ..) = panel.area();
        let left = left_below(area, self.area(panel).2).max(-SIDE);
        let beside = USUAL.iter().any(|column| column.contains(&panel) && column.contains(&other));
        Self { right: tenths(left - x), up: tenths(area.1 - y), moved: place.moved || !beside, ..self }
    }

    /// Where the panels of a group are, one below the other, then in a column
    /// beside. Each comes with how many lines it has now, or nothing when it is
    /// not there. The usual lists start `lower`, in tenths.
    pub fn stacked(group: &[(Panel, Self, Option<usize>)], lower: i32) -> Vec<(Panel, Self)> {
        let Some(&(first, anchor, _)) = group.first() else { return Vec::new() };
        let area = anchor.area(first);
        let (start, end) = match first.is_list() && !anchor.moved {
            true => (tenths(first.area().1) - lower, LISTS_END),
            false => (tenths(first.area().1) + anchor.up, tenths(-TOP)),
        };
        let (mut top, mut beside, mut widest) = (start, 0.0, 0.0_f32);
        let mut stack = Vec::new();
        for &(panel, place, rows) in group {
            let (x, y, ..) = panel.area();
            let width = place.area(panel).2;
            let height = rows.map(|rows| tenths(panel.height(rows) * place.scale as f32 / 100.0));
            if top != start && height.is_some_and(|height| top - height < end) {
                beside += (widest + BESIDE) * if is_right(area) { -1.0 } else { 1.0 };
                (top, widest) = (start, 0.0);
            }
            // Some usually begin a little outside of the screen.
            let left = (left_below(area, width) + beside).min(SIDE - width).max(x.min(-SIDE));
            let right = if panel == first { place.right } else { tenths(left - x) };
            stack.push((panel, Self { right, up: top - tenths(y), ..place }));
            if let Some(height) = height {
                top -= height + GAP;
                widest = widest.max(width);
            }
        }
        stack
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Panel::*;

    fn shown(panel: Panel) -> (Panel, Place, Option<usize>) {
        (panel, Place { hidden: false, ..panel.usual() }, Some(10))
    }

    fn places(group: &[(Panel, Place, Option<usize>)]) -> Vec<(i32, i32)> {
        Place::stacked(group, 0).into_iter().map(|(_, p)| (p.right, p.up)).collect()
    }

    #[test]
    fn panels_follow_each_other() {
        assert_eq!(places(&[Local, Rpg, Dedi, Tmx].map(shown)), [(0, 0), (0, -217), (-180, 0), (-180, -217)]);
        let (panel, place, _) = shown(Local);
        assert_eq!(places(&[(panel, place, Some(2)), shown(Rpg)]), [(0, 0), (0, -91)]);
        // One that is not there leaves its place.
        assert_eq!(places(&[(panel, place, None), shown(Rpg)])[1], (0, 0));
        // All of them go where the first one goes, down to the end of the screen.
        let moved = place.dropped(Local, 0);
        let at = |i: usize| places(&[(panel, moved, Some(10)), shown(Rpg), shown(Dedi)])[i];
        assert_eq!((at(0), at(1)), ((moved.right, moved.up), (moved.right, moved.up - 217)));
        assert_eq!(at(2), (moved.right, moved.up - 434));
        let four = [(panel, moved, Some(10)), shown(Rpg), shown(Dedi), shown(Tmx)];
        assert_eq!(places(&four)[3], (moved.right, moved.up - 651));
        let (_, high, _) = (0, Place { lines: 20, ..moved }, 0);
        let full = [(panel, high, Some(20)), (Rpg, high, Some(20)), (Dedi, high, Some(20))];
        assert_eq!(places(&full)[2], (moved.right + 180, moved.up), "beside, once the screen is full");
        // On the right, they end at the same side.
        let wide = Rpg.usual().resized(Rpg, crate::ui::Size::Width, 3);
        assert_eq!(places(&[shown(Local), (Rpg, Place { right: 0, ..wide }, Some(10))])[1].0, -45);
    }

    #[test]
    fn a_panel_stays_exactly_where_it_was_put() {
        for panel in Panel::ALL {
            for up in -960..=960 {
                let place = Place { right: 7, up, moved: true, ..panel.usual() };
                assert_eq!(Place::stacked(&[(panel, place, Some(3))], 48), [(panel, place)]);
            }
        }
    }

    #[test]
    fn the_tiles_follow_the_server_switch() {
        let tiles = |rows| places(&[(Servers, Servers.usual(), rows), (Tiles, Tiles.usual(), Some(0))])[1].1;
        assert_eq!([Some(1), Some(2), None].map(tiles), [-25, -47, 0]);
    }

    #[test]
    fn the_track_of_the_week_joins_those_that_were_linked_before_it() {
        let read = |text| Groups::parse(text).unwrap();
        assert_eq!(read("server switch>server tiles;").of(Week), [Servers, Week, Tiles]);
        assert_eq!(read(";").of(Week), [Servers, Week]);
        assert_eq!(read("cp live>server switch;").of(Week), [Live, Servers, Week]);
        // Once taken out, it stays alone.
        let mut groups = Groups::default();
        groups.take_out(Week);
        assert_eq!(read(&groups.save()), groups);
        assert_eq!(groups.of(Tiles), [Servers, Tiles]);
    }

    #[test]
    fn panels_are_linked_and_taken_out() {
        let mut groups = Groups::default();
        assert_eq!((groups.of(Rpg), groups.of(Live)), (vec![Local, Rpg, Dedi, Tmx], vec![Live]));
        groups.attach(&[Live], Local);
        assert_eq!((groups.of(Live), groups.above(Rpg)), (vec![Local, Live, Rpg, Dedi, Tmx], Some(Live)));
        // The first one, below another one of its group.
        groups.attach(&[Local], Live);
        assert_eq!(groups.of(Live), [Live, Local, Rpg, Dedi, Tmx]);
        groups.attach(&[Servers, Tiles], Karma);
        assert_eq!(groups.of(Tiles), [Karma, Servers, Tiles]);
        groups.take_out(Servers);
        groups.take_out(Tiles);
        assert_eq!((groups.of(Karma), groups.of(Tiles)), (vec![Karma], vec![Tiles]));
        assert_eq!(Groups::parse(&groups.save()), Some(groups.clone()));
        assert_eq!(groups.all().concat().len(), Panel::ALL.len());
        // Back in the usual order, with those that are still there.
        groups.take_out(Dedi);
        groups.bring_back(&[Dedi], |_| false);
        assert_eq!(groups.of(Dedi), [Dedi]);
        groups.take_out(Live);
        groups.bring_back(&[Dedi], |p| p == Local);
        assert_eq!(groups.of(Dedi), [Local, Rpg, Dedi, Tmx]);
        groups.take_out(Local);
        groups.bring_back(&[Local], |p| p == Rpg);
        assert_eq!(groups.of(Local), [Local, Rpg, Dedi, Tmx]);
    }

    #[test]
    fn what_was_saved_wrong_is_left_out() {
        let read = |text| Groups::parse(text);
        assert_eq!(read(""), None);
        assert_eq!(read(";").map(|g| g.of(Rpg)), Some(vec![Rpg]), "nothing is linked");
        let groups = read("rpg records>nothing>vote>cp live>rpg records;cp live>secrecs").unwrap();
        assert_eq!((groups.of(Live), groups.of(Secrecs)), (vec![Rpg, Live], vec![Secrecs]));
        assert_eq!(Groups::without(|p| p == Local).of(Rpg), [Rpg, Dedi, Tmx]);
        assert_eq!(Groups::without(|p| p == Servers).of(Tiles), [Week, Tiles]);
    }

    #[test]
    fn the_next_one_takes_the_place_of_the_first() {
        // Two lists that nobody moved keep their usual place.
        let next = Rpg.usual().in_place_of(Rpg, Local, Local.usual());
        assert_eq!(next, Rpg.usual());
        let live = Live.usual().dropped(Live, 100);
        let next = Rpg.usual().in_place_of(Rpg, Live, live);
        assert!(next.moved && (next.area(Rpg).1 - live.area(Live).1).abs() < 0.06);
        assert!((next.area(Rpg).0 - live.area(Live).0).abs() < 0.06);
    }
}
