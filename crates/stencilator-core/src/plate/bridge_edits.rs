//! Manual changes to a plate's supports: remove, move, add and resize, and restoring the
//! suggestions.
//!
//! These are the rules the web app follows when it stores a bridge edit, so that a project
//! edited by a script and one edited by hand end up with the same saved edits. Everything
//! here only rearranges the list of [`SupportEdit`]s; whether a placement is possible is
//! asked of the plate through the `check` function the caller passes in, which rebuilds the
//! plate from the edits made so far.

use std::collections::BTreeSet;

use super::supports::STEP;
use super::{
    Ends, MAX_SUPPORT_EDITS, RaisedOverrides, RaisedSettings, RoofProfile, SupportDrawing, SupportEdit, SupportIssue,
    SupportKind,
};
use crate::Error;
use crate::geometry::um;
use crate::project::Colour;

/// The dimensions of a raised connector.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RaisedDimensions {
    /// Width of the beam and feet.
    pub width_mm: f64,
    /// Clearance below the beam from the work face.
    pub clearance_mm: f64,
    /// Beam thickness, measured as in the project's raised connector settings.
    pub beam_mm: f64,
    /// Shape of the ceiling across the opening.
    pub roof: RoofProfile,
}

impl RaisedDimensions {
    /// The dimensions that `settings` gives every connector.
    pub fn of(settings: RaisedSettings) -> Self {
        Self {
            width_mm: settings.width_mm,
            clearance_mm: settings.clearance_mm,
            beam_mm: settings.beam_mm,
            roof: settings.roof,
        }
    }

    /// Whether the dimensions are in range, with the clearance at least 0.2 mm above the top
    /// of a plate `thickness_mm` thick.
    pub fn fit(self, thickness_mm: f64) -> bool {
        let settings = RaisedSettings {
            width_mm: self.width_mm,
            clearance_mm: self.clearance_mm,
            beam_mm: self.beam_mm,
            ..RaisedSettings::default()
        };
        settings.check().is_ok() && um(self.clearance_mm) - um(thickness_mm) >= STEP
    }

    /// What differs from `defaults`, or `None` when nothing does.
    #[allow(clippy::float_cmp, reason = "a value is the default only when it is exactly the same number")]
    pub fn overrides(self, defaults: Self) -> Option<RaisedOverrides> {
        let overrides = RaisedOverrides {
            width_mm: (self.width_mm != defaults.width_mm).then_some(self.width_mm),
            clearance_mm: (self.clearance_mm != defaults.clearance_mm).then_some(self.clearance_mm),
            beam_mm: (self.beam_mm != defaults.beam_mm).then_some(self.beam_mm),
            roof: (self.roof != defaults.roof).then_some(self.roof),
        };
        (overrides != RaisedOverrides::default()).then_some(overrides)
    }

    /// What to save for a connector drawn as `drawn`, with `saved` as its saved dimensions,
    /// when it is given these dimensions. A width left as drawn keeps what the connector had,
    /// so a bridge widened as an island's only support goes on following the project, while
    /// a widened bridge given the project's width keeps that width.
    #[allow(clippy::float_cmp, reason = "a width is left as drawn only when it is exactly the same number")]
    pub fn resized(
        self,
        drawn: RaisedSettings,
        saved: Option<RaisedOverrides>,
        defaults: Self,
    ) -> Option<RaisedOverrides> {
        let mut overrides = self.overrides(defaults).unwrap_or_default();
        let own = saved.and_then(|saved| saved.width_mm);
        let widened = drawn.width_mm != own.unwrap_or(defaults.width_mm);
        if self.width_mm == drawn.width_mm {
            overrides.width_mm = own;
        } else if widened && self.width_mm == defaults.width_mm {
            overrides.width_mm = Some(self.width_mm);
        }
        (overrides != RaisedOverrides::default()).then_some(overrides)
    }
}

/// One manual change to the supports of a plate. The drawings are those of the plate as it
/// was before any of the changes.
#[derive(Debug, Clone, Copy)]
pub enum BridgeChange<'a> {
    /// Take the support away, or forget a saved removal.
    Remove(&'a SupportDrawing),
    /// Put the support at new ends.
    Move(&'a SupportDrawing, Ends),
    /// Add a support.
    Add(Ends),
    /// Give a raised connector its own dimensions.
    Resize(&'a SupportDrawing, RaisedDimensions),
    /// Drop every saved edit for this paint and kind of support.
    Restore,
}

impl<'a> BridgeChange<'a> {
    /// The existing support this change acts on, if any.
    fn support(&self) -> Option<&'a SupportDrawing> {
        match *self {
            Self::Remove(support) | Self::Move(support, _) | Self::Resize(support, _) => Some(support),
            Self::Add(_) | Self::Restore => None,
        }
    }
}

/// Which plate's supports are being edited, and what they follow by default.
#[derive(Debug, Clone, Copy)]
pub struct BridgeScope {
    /// The plate's paint.
    pub paint: Colour,
    /// The project's kind of support.
    pub kind: SupportKind,
    /// The project's raised connector settings, if it has any.
    pub defaults: Option<RaisedSettings>,
    /// The plate thickness in millimetres.
    pub thickness_mm: f64,
}

/// Why a change was not made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BridgeRefusal {
    /// The plate cannot take the support there.
    Issue(SupportIssue),
    /// The dimensions are out of range.
    Dimensions,
    /// There would be more than [`MAX_SUPPORT_EDITS`] edits.
    TooMany,
    /// Only raised connectors have dimensions.
    NotRaised,
    /// An earlier change already changed this support, or replaced the saved edit it refers
    /// to.
    Stale,
    /// The plate rejected the proposal, in the engine's words.
    Invalid(String),
}

/// The saved edits after `changes`, applied in order, or the position of the first change
/// that cannot be made and why. Nothing is half done: the edits come back only if every
/// change succeeded. Each support can be changed once, since the drawings show the plate as
/// it was before any of the changes.
///
/// `check` is asked, before each move, addition or resize, whether the plate built from
/// the edits so far can take the support: with the edits, the new ends, the position of the
/// edit being replaced in those edits, and the support's own dimensions.
///
/// # Errors
///
/// The index of the first change that was refused, and the reason.
pub fn apply_bridge_changes<C>(
    edits: &[SupportEdit],
    scope: &BridgeScope,
    changes: &[BridgeChange<'_>],
    mut check: C,
) -> Result<Vec<SupportEdit>, (usize, BridgeRefusal)>
where
    C: FnMut(&[SupportEdit], Ends, Option<usize>, Option<RaisedOverrides>) -> Result<Option<SupportIssue>, Error>,
{
    // Positions in the original list stay valid while edits are removed: a removed edit
    // leaves an empty slot, and the list the plate sees skips the empty slots.
    let mut slots: Vec<Option<SupportEdit>> = edits.iter().copied().map(Some).collect();
    let mut touched = BTreeSet::new();
    for (index, change) in changes.iter().enumerate() {
        if change.support().is_some_and(|support| !touched.insert((support.edit, support.ends))) {
            return Err((index, BridgeRefusal::Stale));
        }
        apply(&mut slots, scope, change, &mut check).map_err(|refusal| (index, refusal))?;
    }
    Ok(slots.into_iter().flatten().collect())
}

fn apply<C>(
    slots: &mut Vec<Option<SupportEdit>>,
    scope: &BridgeScope,
    change: &BridgeChange<'_>,
    check: &mut C,
) -> Result<(), BridgeRefusal>
where
    C: FnMut(&[SupportEdit], Ends, Option<usize>, Option<RaisedOverrides>) -> Result<Option<SupportIssue>, Error>,
{
    match *change {
        BridgeChange::Remove(support) => store(slots, scope, Some(support), None, None),
        BridgeChange::Move(support, ends) => {
            refuse_old_removal(support)?;
            // A moved connector keeps its own dimensions.
            let local = support.edit.and_then(|i| slots.get(i).copied().flatten()).and_then(|edit| edit.raised);
            ask(slots, check, ends, support.edit, local)?;
            store(slots, scope, Some(support), Some(ends), local)
        }
        BridgeChange::Add(ends) => {
            ask(slots, check, ends, None, None)?;
            store(slots, scope, None, Some(ends), None)
        }
        BridgeChange::Resize(support, dimensions) => {
            refuse_old_removal(support)?;
            let defaults = scope.defaults.ok_or(BridgeRefusal::NotRaised)?;
            let Some(drawn) = support.raised else {
                return Err(BridgeRefusal::NotRaised);
            };
            if !dimensions.fit(scope.thickness_mm) {
                return Err(BridgeRefusal::Dimensions);
            }
            let saved = support.edit.and_then(|i| slots.get(i).copied().flatten()).and_then(|edit| edit.raised);
            let local = dimensions.resized(drawn, saved, RaisedDimensions::of(defaults));
            ask(slots, check, support.ends, support.edit, local)?;
            store(slots, scope, Some(support), Some(support.ends), local)
        }
        BridgeChange::Restore => {
            for slot in slots.iter_mut() {
                if slot.is_some_and(|edit| edit.paint == scope.paint && edit.kind == scope.kind) {
                    *slot = None;
                }
            }
            Ok(())
        }
    }
}

/// A saved removal that matches no suggestion has no support to move or resize.
fn refuse_old_removal(support: &SupportDrawing) -> Result<(), BridgeRefusal> {
    if support.issue == Some(SupportIssue::Suggestion) {
        return Err(BridgeRefusal::Issue(SupportIssue::Suggestion));
    }
    Ok(())
}

fn ask<C>(
    slots: &[Option<SupportEdit>],
    check: &mut C,
    ends: Ends,
    edit: Option<usize>,
    raised: Option<RaisedOverrides>,
) -> Result<(), BridgeRefusal>
where
    C: FnMut(&[SupportEdit], Ends, Option<usize>, Option<RaisedOverrides>) -> Result<Option<SupportIssue>, Error>,
{
    let current: Vec<SupportEdit> = slots.iter().flatten().copied().collect();
    let position = match edit {
        Some(i) => {
            if slots.get(i).copied().flatten().is_none() {
                return Err(BridgeRefusal::Stale);
            }
            Some(slots[..i].iter().flatten().count())
        }
        None => None,
    };
    match check(&current, ends, position, raised) {
        Ok(None) => Ok(()),
        Ok(Some(issue)) => Err(BridgeRefusal::Issue(issue)),
        Err(error) => Err(BridgeRefusal::Invalid(error.to_string())),
    }
}

/// Keeps the change in the saved edits as the app does: a removal remembers the suggestion
/// it removed, a move remembers where the suggestion was, and an edit that puts a
/// suggestion back where it was, with nothing else changed, is dropped.
fn store(
    slots: &mut Vec<Option<SupportEdit>>,
    scope: &BridgeScope,
    support: Option<&SupportDrawing>,
    ends: Option<Ends>,
    raised: Option<RaisedOverrides>,
) -> Result<(), BridgeRefusal> {
    let slot = support.and_then(|support| support.edit);
    let previous = match slot {
        Some(i) => Some(slots.get(i).copied().flatten().ok_or(BridgeRefusal::Stale)?),
        None => None,
    };
    if let (Some(i), Some(previous), Some(support)) = (slot, previous, support)
        && support.issue == Some(SupportIssue::Suggestion)
    {
        // Discarding an old removal keeps any support that was moved with it.
        slots[i] = previous.ends.map(|ends| SupportEdit {
            paint: scope.paint,
            kind: scope.kind,
            original: None,
            ends: Some(ends),
            raised: previous.raised,
        });
        return Ok(());
    }
    let original = if slot.is_none() { support.map(|support| support.ends) } else { previous.and_then(|p| p.original) };
    let next = SupportEdit {
        paint: scope.paint,
        kind: scope.kind,
        original,
        ends,
        raised: if ends.is_some() { raised } else { None },
    };
    let redundant = raised.is_none() && original.is_some() && original == ends;
    let kept = (!redundant && (original.is_some() || ends.is_some())).then_some(next);
    match slot {
        Some(i) => slots[i] = kept,
        None => slots.extend(kept.map(Some)),
    }
    if slots.iter().flatten().count() > MAX_SUPPORT_EDITS {
        return Err(BridgeRefusal::TooMany);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAINT: Colour = Colour([10, 20, 30]);
    const A: Ends = [[1_000, 1_000], [9_000, 1_000]];
    const B: Ends = [[1_000, 2_000], [9_000, 2_000]];

    fn scope() -> BridgeScope {
        BridgeScope {
            paint: PAINT,
            kind: SupportKind::Raised,
            defaults: Some(RaisedSettings::default()),
            thickness_mm: 1.2,
        }
    }

    fn drawing(ends: Ends, edit: Option<usize>) -> SupportDrawing {
        SupportDrawing {
            foot_flares_mm: None,
            ends,
            path: String::new(),
            feet_path: String::new(),
            span_mm: 6.0,
            gap_mm: None,
            edit,
            issue: None,
            raised: Some(RaisedSettings::default()),
        }
    }

    fn edit(original: Option<Ends>, ends: Option<Ends>) -> SupportEdit {
        SupportEdit { paint: PAINT, kind: SupportKind::Raised, original, ends, raised: None }
    }

    #[allow(clippy::unnecessary_wraps, reason = "the shape the check function must have")]
    fn accept(
        _: &[SupportEdit],
        _: Ends,
        _: Option<usize>,
        _: Option<RaisedOverrides>,
    ) -> Result<Option<SupportIssue>, Error> {
        Ok(None)
    }

    fn run(edits: &[SupportEdit], changes: &[BridgeChange<'_>]) -> Vec<SupportEdit> {
        apply_bridge_changes(edits, &scope(), changes, accept).unwrap()
    }

    #[test]
    fn removing_remembers_a_suggestion_and_forgets_an_addition() {
        let suggested = drawing(A, None);
        assert_eq!(run(&[], &[BridgeChange::Remove(&suggested)]), vec![edit(Some(A), None)]);
        let added = drawing(B, Some(0));
        assert_eq!(run(&[edit(None, Some(B))], &[BridgeChange::Remove(&added)]), vec![]);
        let moved = drawing(B, Some(0));
        assert_eq!(run(&[edit(Some(A), Some(B))], &[BridgeChange::Remove(&moved)]), vec![edit(Some(A), None)]);
    }

    #[test]
    fn an_old_removal_is_discarded_and_keeps_a_support_moved_with_it() {
        let mut old = drawing(A, Some(0));
        old.issue = Some(SupportIssue::Suggestion);
        assert_eq!(run(&[edit(Some(A), None)], &[BridgeChange::Remove(&old)]), vec![]);
        assert_eq!(run(&[edit(Some(A), Some(B))], &[BridgeChange::Remove(&old)]), vec![edit(None, Some(B))]);
        let refused = apply_bridge_changes(&[edit(Some(A), None)], &scope(), &[BridgeChange::Move(&old, B)], accept);
        assert_eq!(refused, Err((0, BridgeRefusal::Issue(SupportIssue::Suggestion))));
    }

    #[test]
    fn moving_remembers_the_original_and_moving_back_drops_the_edit() {
        let suggested = drawing(A, None);
        let moved = run(&[], &[BridgeChange::Move(&suggested, B)]);
        assert_eq!(moved, vec![edit(Some(A), Some(B))]);
        let again = drawing(B, Some(0));
        let c: Ends = [[1_000, 3_000], [9_000, 3_000]];
        assert_eq!(run(&moved, &[BridgeChange::Move(&again, c)]), vec![edit(Some(A), Some(c))]);
        assert_eq!(run(&moved, &[BridgeChange::Move(&again, A)]), vec![]);
        // Moving a suggestion onto itself changes nothing.
        assert_eq!(run(&[], &[BridgeChange::Move(&suggested, A)]), vec![]);
    }

    #[test]
    fn adding_stores_only_the_ends_and_the_edit_limit_is_kept() {
        assert_eq!(run(&[], &[BridgeChange::Add(B)]), vec![edit(None, Some(B))]);
        let full = vec![edit(None, Some(B)); MAX_SUPPORT_EDITS];
        let refused = apply_bridge_changes(&full, &scope(), &[BridgeChange::Add(A)], accept);
        assert_eq!(refused, Err((0, BridgeRefusal::TooMany)));
    }

    #[test]
    fn resizing_stores_only_what_differs_from_the_project() {
        let suggested = drawing(A, None);
        let mut wide = RaisedDimensions::of(RaisedSettings::default());
        wide.width_mm = 2.0;
        let stored = run(&[], &[BridgeChange::Resize(&suggested, wide)]);
        let raised = RaisedOverrides { width_mm: Some(2.0), ..RaisedOverrides::default() };
        assert_eq!(stored, vec![SupportEdit { raised: Some(raised), ..edit(Some(A), Some(A)) }]);
        // Back to the project's dimensions: the edit disappears.
        let mut resized = drawing(A, Some(0));
        resized.raised = Some(RaisedSettings { width_mm: 2.0, ..RaisedSettings::default() });
        let plain = RaisedDimensions::of(RaisedSettings::default());
        assert_eq!(run(&stored, &[BridgeChange::Resize(&resized, plain)]), vec![]);
        let mut thin = plain;
        thin.beam_mm = 0.1;
        let refused = apply_bridge_changes(&[], &scope(), &[BridgeChange::Resize(&suggested, thin)], accept);
        assert_eq!(refused, Err((0, BridgeRefusal::Dimensions)));
        let mut flat = drawing(A, None);
        flat.raised = None;
        let refused = apply_bridge_changes(&[], &scope(), &[BridgeChange::Resize(&flat, wide)], accept);
        assert_eq!(refused, Err((0, BridgeRefusal::NotRaised)));
    }

    #[test]
    fn a_widened_bridge_follows_the_project_until_its_width_is_changed() {
        let mut widened = drawing(A, None);
        widened.raised = Some(RaisedSettings { width_mm: 2.0, ..RaisedSettings::default() });
        let mut higher = RaisedDimensions::of(widened.raised.unwrap());
        higher.clearance_mm = 6.0;
        let stored = run(&[], &[BridgeChange::Resize(&widened, higher)]);
        let clearance = RaisedOverrides { clearance_mm: Some(6.0), ..RaisedOverrides::default() };
        assert_eq!(stored, vec![SupportEdit { raised: Some(clearance), ..edit(Some(A), Some(A)) }]);

        // Given the project's width, it keeps that width through later changes.
        let mut narrow = higher;
        narrow.width_mm = RaisedSettings::default().width_mm;
        let mut edited = drawing(A, Some(0));
        edited.raised = Some(RaisedSettings { width_mm: 2.0, clearance_mm: 6.0, ..RaisedSettings::default() });
        let stored = run(&stored, &[BridgeChange::Resize(&edited, narrow)]);
        let own = RaisedOverrides { width_mm: Some(1.2), ..clearance };
        assert_eq!(stored, vec![SupportEdit { raised: Some(own), ..edit(Some(A), Some(A)) }]);
        edited.raised = Some(RaisedSettings { width_mm: 1.2, clearance_mm: 6.0, ..RaisedSettings::default() });
        let mut lower = narrow;
        lower.clearance_mm = 5.5;
        let stored = run(&stored, &[BridgeChange::Resize(&edited, lower)]);
        let own = RaisedOverrides { clearance_mm: Some(5.5), ..own };
        assert_eq!(stored, vec![SupportEdit { raised: Some(own), ..edit(Some(A), Some(A)) }]);
    }

    #[test]
    fn restoring_drops_only_this_paints_edits_of_this_kind() {
        let other = SupportEdit { paint: Colour([1, 2, 3]), ..edit(Some(A), None) };
        let flat = SupportEdit { kind: SupportKind::Flat, ..edit(Some(A), None) };
        let edits = [edit(Some(A), None), other, flat, edit(None, Some(B))];
        assert_eq!(run(&edits, &[BridgeChange::Restore]), vec![other, flat]);
    }

    #[test]
    fn later_changes_see_the_edits_so_far_and_positions_survive_removals() {
        let first = drawing(A, Some(0));
        let second = drawing(B, Some(1));
        let edits = [edit(None, Some(A)), edit(None, Some(B))];
        let c: Ends = [[1_000, 3_000], [9_000, 3_000]];
        let mut seen = Vec::new();
        let result = apply_bridge_changes(
            &edits,
            &scope(),
            &[BridgeChange::Remove(&first), BridgeChange::Move(&second, c)],
            |current, ends, at, _| {
                seen.push((current.len(), ends, at));
                Ok(None)
            },
        )
        .unwrap();
        assert_eq!(result, vec![edit(None, Some(c))]);
        assert_eq!(seen, vec![(1, c, Some(0))]);
        // A support whose saved edit an earlier change replaced is stale.
        let refused =
            apply_bridge_changes(&edits, &scope(), &[BridgeChange::Restore, BridgeChange::Remove(&first)], accept);
        assert_eq!(refused, Err((1, BridgeRefusal::Stale)));
    }

    #[test]
    fn a_support_is_changed_once_per_call() {
        // A second change would start from where the support was before the first: a moved
        // addition would go back, and a suggestion would gain a second saved edit.
        let mut wide = RaisedDimensions::of(RaisedSettings::default());
        wide.width_mm = 2.0;
        let added = drawing(A, Some(0));
        let refused = apply_bridge_changes(
            &[edit(None, Some(A))],
            &scope(),
            &[BridgeChange::Move(&added, B), BridgeChange::Resize(&added, wide)],
            accept,
        );
        assert_eq!(refused, Err((1, BridgeRefusal::Stale)));
        let suggested = drawing(B, None);
        let refused = apply_bridge_changes(
            &[],
            &scope(),
            &[BridgeChange::Move(&suggested, A), BridgeChange::Resize(&suggested, wide)],
            accept,
        );
        assert_eq!(refused, Err((1, BridgeRefusal::Stale)));
    }

    #[test]
    fn a_support_the_plate_cannot_take_stops_everything() {
        let suggested = drawing(A, None);
        let refused = apply_bridge_changes(
            &[],
            &scope(),
            &[BridgeChange::Remove(&suggested), BridgeChange::Add(B)],
            |_, _, _, _| Ok(Some(SupportIssue::Landings)),
        );
        assert_eq!(refused, Err((1, BridgeRefusal::Issue(SupportIssue::Landings))));
    }
}
