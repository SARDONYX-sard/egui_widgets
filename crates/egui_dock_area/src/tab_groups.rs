//! Editor groups on the dock, as VS Code's: numbered, one of them active, each with tabs of the
//! host's. What every host of such groups would write again is here:
//!
//! ```text
//! ┌ group 0 ─────────────┬ group 1 (active) ────┐
//! │ [attack] [idle]      │ [walk]               │
//! └──────────────────────┴──────────────────────┘
//! pressed    a press in group 0 makes it the active one
//! dropped    `idle` onto group 1: moved there; onto an edge, or out: into a new group, 2
//! emptied    a group with no tab goes, but the last (`TabGroups::retain`)
//! closed     a window closed by the user: its groups' tabs are the host's to take in
//! ```
//!
//! The host keeps its tabs, by the number of their group ([`GroupId`]): e.g. a `group` in each tab,
//! or a map of groups. It never sees where a group is docked.

use egui::Id;

use crate::{Area, Axis, Dock, DockArea, Dropped, GroupViewer, Half, Place, TabDrags, Target, node::Node};

/// A group's number: never one of another group again, even once it is gone.
pub type GroupId = u64;

/// The groups, docked. `P`: what a dragged tab takes along, e.g. which tab it is.
///
/// There is always one at least, and the active one is always one of them.
#[derive(Debug)]
pub struct TabGroups<P> {
    dock: Dock<GroupId, P>,
    /// The groups in `dock`, in its order. Kept beside it: `dock` is away while it is drawn, and the
    /// host asks from inside.
    groups: Vec<(Area, GroupId)>,
    active: GroupId,
    next: GroupId,
}

/// Group `0`, active.
impl<P> Default for TabGroups<P> {
    #[inline]
    fn default() -> Self {
        Self { dock: Dock::new(0), groups: vec![(Area::Main, 0)], active: 0, next: 1 }
    }
}

/// A dragged tab dropped: the host moves it from group `from` to `to`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moved<P> {
    pub item: P,
    pub from: GroupId,
    /// `from` itself, if it was dropped among its own tabs; a group just made, without any tab yet,
    /// if beside a group or out of the window.
    pub to: GroupId,
}

/// What [`TabGroups::show`] leaves to the host.
#[derive(Debug)]
#[must_use = "a tab dropped is moved by the host"]
pub struct TabGroupsOutput<P> {
    pub moved: Option<Moved<P>>,
    /// The groups of the windows the user closed: gone, their tabs left without a group.
    pub closed: Vec<GroupId>,
}

/// What holds [`TabGroups`] and draws each group.
pub trait TabGroupsHost {
    /// What a dragged tab takes along: e.g. which tab it is.
    type Item;

    /// The groups it holds.
    fn tab_groups(&mut self) -> &mut TabGroups<Self::Item>;

    /// Draws `group` in all the room of `ui`, its tab bar too: see [`GroupViewer::ui`].
    fn group_ui(&mut self, ui: &mut egui::Ui, group: GroupId, tabs: &mut TabDrags<'_, Self::Item>);

    /// The title of a window `group` is the first of: e.g. its shown tab's.
    fn group_title(&mut self, group: GroupId) -> String;

    /// A press in `group` makes it the active one. Not in one that shows something of the active
    /// group, e.g. a preview.
    #[inline]
    fn takes_focus(&self, group: GroupId) -> bool {
        let _ = group;
        true
    }
}

impl<P> TabGroups<P> {
    /// The active group: the one last pressed, or that a tab went to.
    #[inline]
    #[must_use]
    pub const fn active(&self) -> GroupId {
        self.active
    }

    /// Every group: the main area's first, top left first, then each window's.
    #[inline]
    pub fn ids(&self) -> impl Iterator<Item = GroupId> {
        self.groups.iter().map(|(_, group)| *group)
    }

    /// Group `group` is there.
    #[inline]
    #[must_use]
    pub fn contains(&self, group: GroupId) -> bool {
        self.ids().any(|id| id == group)
    }

    /// Makes `group` the active one. `false`: there is no such group.
    pub fn activate(&mut self, group: GroupId) -> bool {
        let found = self.contains(group);
        if found {
            self.active = group;
        }
        found
    }

    /// Makes a group beside `group`, on its `side`: e.g. `(Axis::Horizontal, Half::Second)`, to the
    /// right. Returns its number; the active group stays. `None`: there is no group `group`.
    pub fn open_beside(&mut self, group: GroupId, side: (Axis, Half)) -> Option<GroupId> {
        let place = self.dock.groups().into_iter().find_map(|(place, id)| (*id == group).then_some(place))?;
        self.open_at(&place, side)
    }

    fn open_at(&mut self, place: &Place, side: (Axis, Half)) -> Option<GroupId> {
        let new = self.next;
        self.dock.put_beside(place, side, new).ok()?;
        self.next = self.next.saturating_add(1);
        self.refresh();
        Some(new)
    }

    /// Finds the group a dropped tab goes to, and makes it if it is a new one: it is the active one
    /// then. `None`: the group is gone.
    pub fn place(&mut self, Dropped { item, from, target }: Dropped<P>) -> Option<Moved<P>> {
        let from = self.group_at(&from)?;
        let to = match target {
            Target::Join(place, _) => self.group_at(&place)?,
            Target::Beside(place, axis, half) => self.open_at(&place, (axis, half))?,
            Target::NewWindow(at) => {
                let new = self.next;
                self.next = self.next.saturating_add(1);
                self.dock.open_window(new, at);
                self.refresh();
                new
            }
        };
        self.active = to;
        Some(Moved { item, from, to })
    }

    fn group_at(&self, place: &Place) -> Option<GroupId> {
        self.dock.groups().into_iter().find_map(|(at, group)| (at == *place).then_some(*group))
    }

    /// `group` can be closed: any of a window, and of the main area any but its last.
    #[must_use]
    pub fn can_close(&self, group: GroupId) -> bool {
        let Some((area, _)) = self.groups.iter().find(|(_, id)| *id == group) else { return false };
        *area != Area::Main || self.groups.iter().filter(|(area, _)| *area == Area::Main).count() > 1
    }

    /// Closes `group`; the active one closed, the first left is active. `false`: it stays, see
    /// [`Self::can_close`].
    pub fn close(&mut self, group: GroupId) -> bool {
        let closes = self.can_close(group);
        if closes {
            self.dock.retain(|&id| id != group);
            self.refresh();
        }
        closes
    }

    /// Closes the groups that `keep` does not say (e.g. those without a tab), but the main area's
    /// last: of those, the active one is the last to go.
    pub fn retain(&mut self, mut keep: impl FnMut(GroupId) -> bool) {
        let mut going: Vec<GroupId> = self.ids().filter(|&group| !keep(group)).collect();
        going.sort_by_key(|&group| group == self.active);
        for group in going {
            self.close(group);
        }
    }

    /// `groups` as `dock` is now, and the active one one of them.
    fn refresh(&mut self) {
        self.groups.clear();
        self.groups.extend(self.dock.groups().into_iter().map(|(place, group)| (place.area, *group)));
        if !self.contains(self.active)
            && let Some((_, first)) = self.groups.first()
        {
            self.active = *first;
        }
    }

    /// Draws every group of `host` in all the room of `ui`, and those out in windows; then makes the
    /// one pressed active. `id_salt`: one per [`TabGroups`] drawn, e.g. its page's name.
    pub fn show<H>(ui: &mut egui::Ui, id_salt: impl egui::AsIdSalt, host: &mut H) -> TabGroupsOutput<P>
    where
        H: TabGroupsHost<Item = P>,
    {
        let id = Id::NULL.with(id_salt);
        let mut dock = std::mem::replace(&mut host.tab_groups().dock, Dock::new(0));
        let mut viewer = Viewer { host, pressed: None };
        let output = DockArea::new(id, &mut dock).show_inside(ui, &mut viewer);
        let Viewer { host, pressed } = viewer;

        let groups = host.tab_groups();
        groups.dock = dock;
        let closed: Vec<GroupId> = output.closed.iter().flat_map(Node::groups).map(|(_, group)| *group).collect();
        if !closed.is_empty() {
            groups.refresh();
        }

        let moved = output.dropped.and_then(|dropped| groups.place(dropped));
        let focused = moved.is_none() && pressed.is_some_and(|group| groups.activate(group));
        if moved.is_some() || focused || !closed.is_empty() {
            ui.ctx().request_repaint();
        }
        TabGroupsOutput { moved, closed }
    }
}

/// Draws each group of the host, and notes the one pressed.
struct Viewer<'a, H> {
    host: &'a mut H,
    /// Not the active one: it becomes it.
    pressed: Option<GroupId>,
}

impl<H: TabGroupsHost> GroupViewer for Viewer<'_, H> {
    type Group = GroupId;
    type Item = H::Item;

    fn ui(&mut self, ui: &mut egui::Ui, group: &mut GroupId, tabs: &mut TabDrags<'_, H::Item>) {
        let (group, rect) = (*group, ui.max_rect());
        self.host.group_ui(ui, group, tabs);

        let pressed = ui.input(|input| input.pointer.any_pressed());
        let other = group != self.host.tab_groups().active;
        if pressed && other && ui.rect_contains_pointer(rect) && !tabs.dragging() && self.host.takes_focus(group) {
            self.pressed = Some(group);
        }
    }

    #[inline]
    fn title(&mut self, group: &GroupId) -> String {
        self.host.group_title(*group)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RIGHT: (Axis, Half) = (Axis::Horizontal, Half::Second);

    fn ids(groups: &TabGroups<char>) -> Vec<GroupId> {
        groups.ids().collect()
    }

    fn main(path: &[Half]) -> Place {
        Place::new(Area::Main, path.to_vec())
    }

    fn drop(groups: &mut TabGroups<char>, from: Place, target: Target) -> Option<(GroupId, GroupId)> {
        groups.place(Dropped { item: 'a', from, target }).map(|moved| (moved.from, moved.to))
    }

    /// Beside a group or out of the window: a new group, active; onto one: that one. A number is not
    /// given twice.
    #[test]
    fn a_dropped_tab_goes_to_a_group() {
        let mut groups = TabGroups::default();
        assert_eq!(drop(&mut groups, main(&[]), Target::Beside(main(&[]), RIGHT.0, RIGHT.1)), Some((0, 1)));
        assert_eq!((ids(&groups), groups.active()), (vec![0, 1], 1));

        let second = main(&[Half::Second]);
        assert_eq!(drop(&mut groups, second.clone(), Target::Join(main(&[Half::First]), 1)), Some((1, 0)));
        assert_eq!(groups.active(), 0);
        assert!(groups.close(1));

        assert_eq!(drop(&mut groups, main(&[]), Target::NewWindow(egui::Rect::ZERO)), Some((0, 2)));
        assert_eq!((ids(&groups), groups.active()), (vec![0, 2], 2));
        assert_eq!(drop(&mut groups, second, Target::Join(main(&[]), 0)), None, "no group there");
    }

    /// The main area keeps one, whatever is in the windows; a window's may all go.
    #[test]
    fn the_last_of_the_main_area_stays() {
        let mut groups: TabGroups<char> = TabGroups::default();
        drop(&mut groups, main(&[]), Target::NewWindow(egui::Rect::ZERO));
        assert!(!groups.can_close(0));
        assert!(!groups.close(0));
        assert!(groups.close(1));
        assert_eq!((ids(&groups), groups.active()), (vec![0], 0), "the active one went: the first is it");
        assert!(!groups.close(7), "none such");
    }

    /// Without any tab left, the active group is the one that stays.
    #[test]
    fn groups_not_kept_go_the_active_one_last() {
        let mut groups: TabGroups<char> = TabGroups::default();
        let second = groups.open_beside(0, RIGHT).unwrap();
        let third = groups.open_beside(second, RIGHT).unwrap();
        assert_eq!((ids(&groups), groups.active()), (vec![0, second, third], 0));
        assert_eq!(groups.open_beside(9, RIGHT), None);

        assert!(groups.activate(second));
        assert!(!groups.activate(9));
        groups.retain(|group| group != third);
        assert_eq!(ids(&groups), [0, second]);
        groups.retain(|_| false);
        assert_eq!((ids(&groups), groups.active()), (vec![second], second));
    }

    /// Two groups; what each saw of `ids` as it was drawn.
    #[derive(Default)]
    struct Host {
        groups: TabGroups<char>,
        seen: Vec<Vec<GroupId>>,
        /// This one leaves the active group as it is.
        preview: Option<GroupId>,
    }

    impl TabGroupsHost for Host {
        type Item = char;

        fn tab_groups(&mut self) -> &mut TabGroups<char> {
            &mut self.groups
        }

        fn group_ui(&mut self, _: &mut egui::Ui, _: GroupId, _: &mut TabDrags<'_, char>) {
            self.seen.push(self.groups.ids().collect());
        }

        fn group_title(&mut self, group: GroupId) -> String {
            group.to_string()
        }

        fn takes_focus(&self, group: GroupId) -> bool {
            self.preview != Some(group)
        }
    }

    /// The groups are all there for the host while it draws one; a press in another makes it active,
    /// but in one that takes no focus.
    #[test]
    fn a_press_makes_a_group_active() {
        let ctx = egui::Context::default();
        let press_right = |host: &mut Host| {
            let pos = egui::pos2(600.0, 300.0);
            let button = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            for events in [vec![], vec![egui::Event::PointerMoved(pos)], vec![button(true)], vec![button(false)]] {
                let screen_rect = Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0)));
                let mut output = ctx.run_ui(egui::RawInput { events, screen_rect, ..Default::default() }, |ui| {
                    assert_eq!(TabGroups::show(ui, "groups", host).moved, None);
                });
                output.textures_delta.clear();
            }
        };

        let mut host = Host::default();
        let right = host.groups.open_beside(0, RIGHT).unwrap();
        host.preview = Some(right);
        press_right(&mut host);
        assert_eq!(host.groups.active(), 0, "a preview");
        host.preview = None;
        press_right(&mut host);
        assert_eq!(host.groups.active(), right);
        assert!(host.seen.iter().all(|seen| *seen == [0, right]));
    }
}
