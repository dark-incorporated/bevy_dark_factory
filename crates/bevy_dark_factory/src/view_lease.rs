//! **A view the Night Shift changed is a lease, and one press gives it back** (UX-13, #742).
//!
//! # The failure
//!
//! `blueprint/surface_hide` and `blueprint/section_cut` are views, not map data: no oplog line, no
//! dirty flag, nothing to undo. That is what makes them the right door for a still, and it is also
//! what makes them **unexplained**: an agent hides a map's terrain for one picture and the person
//! comes back to a hill that is gone, with nothing anywhere saying who took it or how to put it back.
//!
//! Shneiderman and Maes 1997 ([10.1145/267505.267514](https://doi.org/10.1145/267505.267514), page
//! 13, line 184) state the rule from the other side: *"control means that users must be able to turn
//! over control of tasks to agents but users must never feel out of control"*. Handing the view to an
//! agent is legitimate; leaving the person unable to take it back is not. Price 2024 (Blender
//! Conference, line 23) is the same fact measured on a locked object: *"you're not going to know so the
//! software needs to help you uh see that"*. Figma's spotlight (line 20) is the prior art for a view
//! that says **who is driving it**: *"Spotlight lets you share your view of a Figma Design file or
//! prototype … track each movement you make on the canvas, including actions like zooming in or
//! switching between pages"*.
//!
//! # A lease, not an undo step
//!
//! [`ViewLeases`] is **session state beside the view values it describes**, and it holds, for each
//! value the agent moved, **what stood before it**. So:
//!
//! - It writes no file, adds no oplog line and makes nothing undoable — the reason `surface_hide` is a
//!   view verb is untouched.
//! - **A lease is live only while the value the agent set still stands.** A value the person changed
//!   since is never overwritten: the press skips it, and a value nobody can put back stops being
//!   named. That is one rule read in two places ([`prune_the_leases`] drops it; the press writes back
//!   only what is left), so the cue and the press cannot disagree about what is leased.
//! - **A hidden-surface lease ends on a workspace change** because the eye it describes does
//!   ([`crate::outliner::Eyes`] is `Ownership::Workspace`), and **a section-cut lease ends with the
//!   session** because [`crate::view::SectionCut`] is. The store is `Ownership::Session`, so a door
//!   change cannot take the cut's lease with it; [`prune_the_leases`] reads the surfaces off the eye
//!   and finds theirs spent.
//!
//! The cue that shows it is [`crate::follow::Cue::ViewChanged`], the one chip's own fourth state:
//! one chip, never a second one.
//!
//! # Only an agent's call leases
//!
//! Neither verb has a person's front end: `surface_hide` and `section_cut` are the two BRP views
//! (`crate::ops_brp`), and a capture's stage (`crate::stage_panels`) writes the cut directly, past
//! both. So every call that reaches the lease is an agent's, and there is no second source to ask.

use std::collections::BTreeMap;

use bevy::prelude::*;

use crate::outliner::Eyes;
use crate::view::SectionCut;
use crate::words::{Word, Words, WordsAppExt as _};

/// The section cut put back, in the list of what changed.
const SECTION_CUT: Word = Word("view_lease.section_cut");
/// The put-back note: the agent's name, and the list of what it changed.
const PUT_BACK: Word = Word("view_lease.put_back(agent,what)");

/// **For each of the map's own surfaces the agent moved, the value that stood before its call.**
///
/// Only the surfaces that changed are in here, so a call that hid what was already hidden leases
/// nothing and the person is not told about a view that did not move.
pub type SurfacesTheAgentChanged = BTreeMap<String, bool>;

/// **The section plane an agent placed, and the one it replaced.**
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CutLease {
    /// Where the plane stood before the agent's call, or `None` for the camera's own near range.
    was: Option<f32>,
    /// Where the agent put it, metres from the camera along its view.
    set: Option<f32>,
}

impl CutLease {
    /// **Where the agent put the plane**, metres from the camera along its view, or `None` when the
    /// agent put the camera's own near range back. It is the state a lease is live against, which is
    /// what makes a plane the person moved afterwards a no-op rather than a put-back.
    pub fn set(&self) -> Option<f32> {
        self.set
    }
}

/// **Every view value the Night Shift changed and has not had put back** (UX-13, #742).
///
/// A `Session` resource (`screen::OWNERSHIP`): the eye is the workspace's and the cut is the session's,
/// so the store that leases both is the session's, and [`prune_the_leases`] is what ends the half a
/// workspace change ended. Empty is "the agent changed no view", which is every editor not driven.
#[derive(Resource, Default, Debug, Clone, PartialEq)]
pub struct ViewLeases {
    /// The map's own surfaces the agent moved, each with the value that stood before.
    surfaces: SurfacesTheAgentChanged,
    /// The section plane the agent placed, when it changed the view.
    cut: Option<CutLease>,
    /// **How many view changes have been leased**, a serial that only grows (NS-15's reason for
    /// `HiddenRefusal`): the cue's Hide stores it, so a change leased after a Hide is always above it
    /// and the cue comes back for fresh news, never for the same news twice.
    serial: u32,
}

impl ViewLeases {
    /// **The surfaces whose agent-changed value still stands**, each with the value before it.
    ///
    /// Empty when the agent changed none, and empty again once every one has been put back or changed
    /// by the person — which is the same question the cue asks, so it asks this.
    pub fn surfaces(&self) -> &SurfacesTheAgentChanged {
        &self.surfaces
    }

    /// **The section plane an agent placed, while that value still stands.**
    pub fn cut(&self) -> Option<&CutLease> {
        self.cut.as_ref()
    }

    /// **Whether there is anything to put back.**
    pub fn is_empty(&self) -> bool {
        self.surfaces.is_empty() && self.cut.is_none()
    }

    /// The serial, which only grows: the place the cue's Hide remembers.
    pub fn serial(&self) -> u32 {
        self.serial
    }

    /// **Record what an agent's call moved**, given the map's own surfaces before it and after it.
    ///
    /// **A surface the call gives back stops being leased**: an agent that hides the terrain for a
    /// picture and shows it again in the same breath (a capture's own restore, `dark_factory_mcp`
    /// `decide`) has made no unexplained change, so nothing is owed to the person and the cue must not
    /// appear for it. **A surface already leased keeps its first record**, because what one press must
    /// give back is the state before the *first* change the person did not make.
    ///
    /// The serial moves only when the person is owed **new** news — a surface or plane leased now that
    /// was not leased before — so a give-back never brings back a cue the person put away.
    pub(crate) fn record_surfaces(&mut self, before: &SurfacesTheAgentChanged, after: &SurfacesTheAgentChanged) {
        let mut fresh = false;
        for (surface, stood) in before {
            let now = after.get(surface).copied().unwrap_or(*stood);
            if now == *stood {
                continue;
            }
            match self.surfaces.get(surface) {
                // **The call put back what the lease records**: the value no longer differs from what
                // stood before the agent touched it, so there is nothing left to give back.
                Some(leased) if now == *leased => {
                    self.surfaces.remove(surface);
                }
                Some(_) => {}
                None => {
                    self.surfaces.insert(surface.clone(), *stood);
                    fresh = true;
                }
            }
        }
        if fresh {
            self.serial = self.serial.saturating_add(1);
        }
    }

    /// **Record the section plane an agent placed.**
    ///
    /// **Both directions are a change**: an agent that places a plane and an agent that puts the camera's
    /// own range back have each moved the view, and the person can be owed either back. The plane's own
    /// give-back is the same rule as a surface's: a call that writes the value the lease records as
    /// *where it stood* has put the view back itself, so the lease goes rather than standing over a view
    /// that is the one the person had.
    pub(crate) fn record_cut(&mut self, was: Option<f32>, set: Option<f32>) {
        if was == set {
            return;
        }
        match self.cut {
            Some(lease) if lease.was == set => {
                self.cut = None;
            }
            _ => {
                self.cut = Some(CutLease { was, set });
                self.serial = self.serial.saturating_add(1);
            }
        }
    }

    /// **The plane that stood before the agent's cut**, for the press to write back.
    pub fn cut_was(&self) -> Option<Option<f32>> {
        self.cut.map(|lease| lease.was)
    }

    /// Forgets every lease. The serial is **not** rewound: it is how a Hide is remembered.
    pub(crate) fn forget(&mut self) {
        self.surfaces.clear();
        self.cut = None;
    }
}

/// **The view change the person has put away**, by [`ViewLeases::serial`]: the cue stays away until the
/// agent changes a view again. No timer, for `HiddenRefusal`'s reason — a view change is the news, and
/// a timer would bring back a cue saying nothing new.
#[derive(Resource, Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PutAwayView {
    /// The serial the person put the ViewChanged state away at.
    pub serial: u32,
}

/// **A lease ends when the value it describes no longer stands** — the one place that decides it.
///
/// **Not a timer and not a door hook.** The eye is the workspace's and the cut is the session's, and
/// both are already true of the resources themselves; asking them is what keeps this from being a
/// second, disagreeing account of when a lease ends. A surface the person showed again, a plane they
/// moved: each is spent here, so the press never writes over a person's later choice and the cue never
/// names a value no press can put back.
pub fn prune_the_leases(eyes: Option<Res<Eyes>>, cut: Option<Res<SectionCut>>, mut leases: ResMut<ViewLeases>) {
    if leases.is_empty() {
        return;
    }
    // **A surface is live while it still holds the value the agent gave it**, which is "differs from
    // what stood before". An editor with no eye in the world cannot be asked, and an unanswerable
    // question is not a spent lease: it is kept, and the person's press is still there. Collected
    // first, because the removal needs `leases` mutable.
    let spent: Vec<String> = leases
        .surfaces
        .iter()
        .filter(|(surface, stood)| eyes.as_deref().is_some_and(|eye| eye.surface_hidden(surface) == **stood))
        .map(|(surface, _)| surface.clone())
        .collect();
    for surface in spent {
        leases.surfaces.remove(&surface);
    }
    if let Some(lease) = leases.cut
        && cut.as_deref().map(SectionCut::metres) != Some(lease.set)
    {
        leases.cut = None;
    }
}

/// **Put back the view the Night Shift changed**, from the cue's own button.
///
/// **Only what the person has not changed since**: each lease still standing is one whose agent value
/// is still on screen, so writing back what stood before it cannot overwrite a choice the person made
/// after it. A value they moved is not leased any more ([`prune_the_leases`]) and is not touched.
pub fn put_back_the_view(
    activate: On<bevy_gooey::Activate>,
    buttons: Query<(), With<crate::follow::PutBackButton>>,
    // **Every resource is an `Option`** (`every_global_observer_takes_its_resources_as_option`): a
    // global observer fires for any `Activate` in the application, and in Bevy 0.20 a missing resource
    // panics at param validation rather than skipping.
    mut leases: Option<ResMut<ViewLeases>>,
    eyes: Option<ResMut<Eyes>>,
    mut cut: Option<ResMut<SectionCut>>,
    mut state: Option<ResMut<crate::editor::EditorState>>,
    words: Option<Res<Words>>,
) {
    let Some(leases) = leases.as_deref_mut() else { return };
    let words = words.as_deref().unwrap_or(Words::compiled());
    if !buttons.contains(activate.entity) || leases.is_empty() {
        return;
    }
    let mut put_back: Vec<String> = Vec::new();
    if let Some(mut eyes) = eyes {
        for (surface, stood) in &leases.surfaces {
            eyes.set_surface(surface, *stood);
            put_back.push(surface.clone());
        }
    }
    if let Some(was) = leases.cut_was()
        && let Some(cut) = cut.as_mut()
    {
        match was {
            Some(metres) => cut.set(metres),
            None => cut.clear(),
        }
        put_back.push(words.text(SECTION_CUT).to_owned());
    }
    leases.forget();
    if let Some(state) = state.as_mut()
        && !put_back.is_empty()
    {
        state.status.note(words.format(PUT_BACK, &[("agent", crate::follow::THE_AGENT), ("what", put_back.join(", ").as_str())]));
    }
}

/// **The ViewChanged state's Hide**, the Refused state's own gesture: the cue stays away until the next
/// view change, which is the serial this one is at.
pub fn put_away_the_view_change(
    activate: On<bevy_gooey::Activate>,
    buttons: Query<(), With<crate::follow::HideViewButton>>,
    leases: Option<Res<ViewLeases>>,
    mut away: Option<ResMut<PutAwayView>>,
) {
    let (Some(leases), Some(away)) = (leases, away.as_deref_mut()) else { return };
    if !buttons.contains(activate.entity) {
        return;
    }
    let at = leases.serial();
    if away.serial != at {
        away.serial = at;
    }
}

/// **The lease store, its two controls, and the one system that ends a spent lease.**
pub struct ViewLeasePlugin;

impl Plugin for ViewLeasePlugin {
    fn build(&self, app: &mut App) {
        crate::words::ensure(app);
        app.require_words(&[SECTION_CUT, PUT_BACK]);
        app.init_resource::<ViewLeases>()
            .init_resource::<PutAwayView>()
            .add_observer(put_back_the_view)
            .add_observer(put_away_the_view_change)
            // **Every frame, ungated by screen**: the store is the session's, and a lease spent on
            // another screen is still spent when the person comes back.
            .add_systems(Update, prune_the_leases);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn surfaces(pairs: [(&str, bool); 1]) -> SurfacesTheAgentChanged {
        pairs.into_iter().map(|(name, hidden)| (name.to_owned(), hidden)).collect()
    }

    #[test]
    fn a_surface_already_leased_keeps_the_first_value_that_stood() {
        let mut leases = ViewLeases::default();
        // The terrain was drawn; the agent hid it.
        leases.record_surfaces(&surfaces([("terrain", false)]), &surfaces([("terrain", true)]));
        // The person put it back; the agent hid it again.
        leases.record_surfaces(&surfaces([("terrain", false)]), &surfaces([("terrain", true)]));
        assert_eq!(leases.surfaces().get("terrain"), Some(&false), "the first record is what the press must give back");
    }

    #[test]
    fn an_agents_own_give_back_leases_nothing() {
        let mut leases = ViewLeases::default();
        leases.record_surfaces(&surfaces([("terrain", false)]), &surfaces([("terrain", false)]));
        assert!(leases.is_empty(), "a call that moved nothing is owed back to nobody");
        assert_eq!(leases.serial(), 0, "and the cue's Hide has nothing new to remember");

        // **A capture's hide-then-show** is the same answer: the value ends where it started.
        leases.record_surfaces(&surfaces([("terrain", false)]), &surfaces([("terrain", true)]));
        assert_eq!(leases.surfaces().len(), 1);
        leases.record_surfaces(&surfaces([("terrain", true)]), &surfaces([("terrain", false)]));
        assert!(leases.is_empty(), "a plane or surface the agent itself put back owes the person nothing");
    }

    /// **The section plane is leased in both directions, and an agent's own give-back is owed to nobody.**
    ///
    /// Three cases, each with its own store, because they are three different histories of one field:
    /// a plane taken away, a plane placed, and a plane placed then taken away again. The third is the
    /// rule `an_agents_own_give_back_leases_nothing` states for surfaces, and this is where it costs a
    /// real number: the value ended where it first stood, so there is nothing to give back.
    #[test]
    fn the_cut_is_a_lease_in_both_directions() {
        // A plane placed where it already stood is no change, in either direction.
        let mut unmoved = ViewLeases::default();
        unmoved.record_cut(Some(31.0), Some(31.0));
        assert!(unmoved.is_empty(), "a plane placed where it already stood is no change");
        unmoved.record_cut(None, None);
        assert!(unmoved.is_empty(), "and neither is the camera's own range put back where it already was");

        // **A: the person's plane stands at 31 m, and the agent removes it.**
        let mut removed = ViewLeases::default();
        removed.record_cut(Some(31.0), None);
        assert_eq!(removed.cut().map(CutLease::set), Some(None), "the agent set `no plane`, and that is the value");
        assert_eq!(removed.cut_was(), Some(Some(31.0)), "and the plane that stood is what the press gives back");

        // **B: no plane stands, and the agent places one at 31 m.**
        let mut placed = ViewLeases::default();
        placed.record_cut(None, Some(31.0));
        assert_eq!(placed.cut().map(CutLease::set), Some(Some(31.0)), "an agent's plane is the value");
        assert_eq!(placed.cut_was(), Some(None), "and the camera's own range is what it replaced");

        // **C: the agent places a plane and then removes it**: the value ended where it first stood.
        let mut placed_and_removed = ViewLeases::default();
        placed_and_removed.record_cut(None, Some(31.0));
        assert!(!placed_and_removed.is_empty(), "the plane is leased while it stands");
        placed_and_removed.record_cut(Some(31.0), None);
        assert!(
            placed_and_removed.is_empty(),
            "an agent that put back the plane it placed owes the person nothing, exactly as it owes \
             nothing for a surface it showed again"
        );
    }

    #[test]
    fn the_serial_only_grows_so_a_hide_can_remember_it() {
        let mut leases = ViewLeases::default();
        leases.record_surfaces(&surfaces([("terrain", false)]), &surfaces([("terrain", true)]));
        let first = leases.serial();
        leases.forget();
        leases.record_surfaces(&surfaces([("water", false)]), &surfaces([("water", true)]));
        assert!(leases.serial() > first, "a lease after the first must clear a Hide taken at the first");
    }
}
