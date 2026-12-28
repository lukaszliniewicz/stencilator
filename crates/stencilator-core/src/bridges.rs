//! Suggested supports across openings in a free-form plate.
//!
//! Sweep strips the width of a bridge across the plate in both directions. The
//! projection of a contour edge onto a strip marks where the full width is not
//! clear of that edge. A bridge spans one opening, with a tab entirely inside
//! solid material at each end. The shortest usable spans connect islands to the
//! rim, directly or through islands already attached.
//!
//! Spread placement, the default since format 10, sets feet back from the edges,
//! looks for second supports on other sides, between neighbouring islands, or
//! through a small island to the far side, and skips spans whose feet would not
//! fit before choosing them. Projects saved earlier keep the original placement.
//!
//! Spans are chosen at a modest size, so that small islands get theirs, and [`grow`] then
//! lays each one again at the largest size its surroundings have room for.

use std::collections::{BTreeSet, VecDeque};

use crate::geometry::{Point, Shapes, bounds, rectangle};

/// Keep the sweep bounded even for drawings far larger than a print bed.
const MAX_BANDS: i32 = 4096;
/// Try for a third bridge on pieces this long or longer.
const LARGE_ISLAND_UM: i32 = 20_000;
/// Least room between the feet of two supports on one piece that are not one pillar.
const FOOT_GAP_UM: i32 = 200;
/// Least room between grown supports, so that the feet of both can still flare.
const GROWN_GAP_UM: i32 = 1_000;
/// Parallel supports from the same side of a piece hold it only this far apart.
const PARALLEL_UM: i32 = 3_000;

/// How suggestions are laid out.
#[derive(Clone, Copy)]
pub(crate) struct Layout {
    /// Width of a bridge.
    pub(crate) width: i32,
    /// Length of the tab or foot at each end, along the bridge.
    pub(crate) landing: i32,
    /// The least and the preferred distance from a foot to the opening it leans over.
    pub(crate) setback: [i32; 2],
    /// Spread placement, rather than the original placement of projects before format 10.
    pub(crate) spread: bool,
    /// Whether two spans may share a foot. Sloped roofs, each a solid of its own, can't.
    pub(crate) shared_feet: bool,
}

impl Layout {
    /// The shortest tab that fits a landing.
    fn least_tab(self) -> i32 {
        self.landing + self.setback[0]
    }

    /// How far a bridge reaches into a landing. Spread placement sets the foot back
    /// as far as preferred, or centres it on a landing too short for that.
    fn tab(self, landing: &Landing) -> i32 {
        let room = (landing.hi - landing.lo - self.landing) / 2;
        self.landing + if self.spread { room.clamp(self.setback[0], self.setback[1]) } else { self.setback[0] }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Axis {
    X,
    Y,
}

impl Axis {
    /// In sweep coordinates, x runs along the bridge and y across it. The same
    /// operation puts a sweep point back in plate coordinates.
    fn orient(self, point: Point) -> Point {
        match self {
            Self::X => point,
            Self::Y => Point::new(point.y, point.x),
        }
    }
}

struct Edge {
    from: Point,
    to: Point,
    piece: usize,
}

struct Shadow {
    lo: i32,
    hi: i32,
    piece: usize,
    height: i32,
    /// Touches the strip at a tangent or along its edge rather than crossing it.
    grazes: bool,
    /// The one-based piece number if the edge crosses the strip's centre line, else 0.
    crossing: usize,
}

impl Edge {
    /// Project the section of this edge inside the strip, rounding outwards so
    /// the material left for an anchor cannot overhang the opening.
    fn shadow(&self, low: i32, high: i32, centre: i32) -> Shadow {
        let (a, b) = (self.from, self.to);
        let (enter, leave) = (low.max(a.y), high.min(b.y));
        let height = leave - enter;
        let grazes = height == 0 && (enter == low || leave == high);
        if a.y == b.y {
            return Shadow { lo: a.x.min(b.x), hi: a.x.max(b.x), piece: self.piece, height, grazes, crossing: 0 };
        }
        let rise = i64::from(b.y - a.y);
        let scaled_x = |y| i64::from(a.x) * rise + i64::from(b.x - a.x) * i64::from(y - a.y);
        let x0 = scaled_x(enter);
        let x1 = scaled_x(leave);
        // The projection stays between the edge's endpoints, in the plate's range.
        #[allow(clippy::cast_possible_truncation, reason = "projection stays in the plate's i32 coordinates")]
        let (lo, hi) = (x0.min(x1).div_euclid(rise) as i32, -(-x0.max(x1)).div_euclid(rise) as i32);
        let crossing = if (a.y..b.y).contains(&centre) { self.piece + 1 } else { 0 };
        Shadow { lo, hi, piece: self.piece, height, grazes, crossing }
    }
}

/// Space free of edges across the whole strip and inside a piece of the plate.
struct Landing {
    lo: i32,
    hi: i32,
    piece: usize,
}

#[derive(Clone, Copy)]
pub(crate) struct Bridge {
    axis: Axis,
    /// Opposite corners of the rectangle in plate coordinates.
    lo: Point,
    hi: Point,
    pub(crate) pieces: [usize; 2],
    pub(crate) gap: i32,
}

impl Bridge {
    fn overlaps(self, other: Self) -> bool {
        self.lo.x <= other.hi.x && other.lo.x <= self.hi.x && self.lo.y <= other.hi.y && other.lo.y <= self.hi.y
    }

    /// Its width, across the span.
    pub(crate) fn width(self) -> i32 {
        self.axis.orient(self.hi).y - self.axis.orient(self.lo).y
    }

    /// The middle of its strip.
    fn centre(self) -> i32 {
        i32::midpoint(self.axis.orient(self.lo).y, self.axis.orient(self.hi).y)
    }

    pub(crate) fn end(self, side: usize) -> Point {
        let (lo, hi) = (self.axis.orient(self.lo), self.axis.orient(self.hi));
        self.axis.orient(Point::new(if side == 0 { lo.x } else { hi.x }, i32::midpoint(lo.y, hi.y)))
    }

    pub(crate) fn shape(self) -> crate::geometry::Shape {
        vec![rectangle(self.lo.x, self.lo.y, self.hi.x, self.hi.y)]
    }

    /// Prefer a different side of the piece, with room between the tabs even
    /// when two spans set out from a corner. The original placement's rule, which
    /// measures from the outer ends and so turns away opposite feet on a small piece.
    fn apart(self, side: usize, other: Self, other_side: usize, width: i32) -> bool {
        let (a, b) = (self.end(side), other.end(other_side));
        (self.axis != other.axis || side != other_side) && (a.x - b.x).abs().max((a.y - b.y).abs()) >= width
    }

    /// Opposite corners of the foot at one end.
    fn foot(self, side: usize, landing: i32) -> (Point, Point) {
        let (lo, hi) = (self.axis.orient(self.lo), self.axis.orient(self.hi));
        let (from, to) = if side == 0 { (lo.x, lo.x + landing) } else { (hi.x - landing, hi.x) };
        (self.axis.orient(Point::new(from, lo.y)), self.axis.orient(Point::new(to, hi.y)))
    }

    /// Lies in the same strip, as two spans through one piece do.
    fn in_line(self, other: Self) -> bool {
        self.axis == other.axis && self.axis.orient(self.lo).y == other.axis.orient(other.lo).y
    }

    /// Spans in one strip on either side of a piece too short for two feet share one
    /// there: a single pillar holding the piece from both sides.
    fn shares_foot(self, other: Self) -> bool {
        self.in_line(other) && (self.pieces[1] == other.pieces[0] || self.pieces[0] == other.pieces[1])
    }

    /// Whether this span adds a useful support to a piece another span already holds.
    fn spaced(self, side: usize, other: Self, other_side: usize, layout: Layout, pass: Pass) -> bool {
        if clearance(self.foot(side, layout.landing), other.foot(other_side, layout.landing)) < FOOT_GAP_UM {
            return pass == Pass::Close && layout.shared_feet && self.in_line(other) && side != other_side;
        }
        if self.axis != other.axis || side != other_side {
            return true;
        }
        let across = |bridge: Self| bridge.axis.orient(bridge.lo).y;
        pass == Pass::Close && (across(self) - across(other)).abs() >= PARALLEL_UM
    }
}

/// The room between two rectangles, negative where they overlap.
fn clearance((a0, a1): (Point, Point), (b0, b1): (Point, Point)) -> i32 {
    (b0.x - a1.x).max(a0.x - b1.x).max((b0.y - a1.y).max(a0.y - b1.y))
}

/// The second supports spread placement looks for, in turn.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pass {
    /// A separate foot on another side of the piece.
    Apart,
    /// Failing that, a span through the piece sharing its foot, or a parallel one
    /// from the same side well to one side of the first.
    Close,
}

/// Each line across the strip from one landing to the other must leave one
/// piece and enter the other. If the edges of each cover exactly one strip width
/// in y, there can be no extra crossings of either piece. Exclude contacts with
/// any other piece or just touching the edge of the strip.
fn crosses_one_opening(shadows: &[Shadow], pieces: [usize; 2], width: i32) -> bool {
    let mut coverage = [0_i64; 2];
    for shadow in shadows {
        if shadow.grazes {
            return false;
        }
        let Some(side) = pieces.iter().position(|&piece| piece == shadow.piece) else {
            return false;
        };
        coverage[side] += i64::from(shadow.height);
    }
    coverage == [i64::from(width); 2]
}

fn across_strip(shadows: &mut [Shadow], axis: Axis, low: i32, high: i32, layout: Layout, out: &mut Vec<Bridge>) {
    shadows.sort_unstable_by_key(|shadow| shadow.lo);
    let mut shadow_end = 0;
    let mut piece = 0;
    let mut last: Option<(Landing, usize)> = None;
    for (i, shadow) in shadows.iter().enumerate() {
        if piece != 0 && shadow.lo - shadow_end > layout.least_tab() {
            let landing = Landing { lo: shadow_end, hi: shadow.lo, piece: piece - 1 };
            if let Some((left, start)) = &last
                && left.piece != landing.piece
                && crosses_one_opening(&shadows[*start..i], [left.piece, landing.piece], high - low)
            {
                out.push(Bridge {
                    axis,
                    lo: axis.orient(Point::new(left.hi - layout.tab(left), low)),
                    hi: axis.orient(Point::new(landing.lo + layout.tab(&landing), high)),
                    pieces: [left.piece, landing.piece],
                    gap: landing.lo - left.hi,
                });
            }
            last = Some((landing, i));
        }
        shadow_end = shadow_end.max(shadow.hi);
        // Each centre-line crossing toggles its own piece. Between shadows at most
        // one piece is present, so XOR of the toggled IDs gives its ID (or 0).
        piece ^= shadow.crossing;
    }
}

/// Every edge of the plate in sweep coordinates, in the order the sweep meets them.
fn edges_across(solid: &Shapes, axis: Axis) -> Vec<Edge> {
    let mut edges: Vec<Edge> = Vec::new();
    for (piece, shape) in solid.iter().enumerate() {
        for contour in shape {
            for (i, &point) in contour.iter().enumerate() {
                let (a, b) = (axis.orient(point), axis.orient(contour[(i + 1) % contour.len()]));
                let (from, to) = if a.y <= b.y { (a, b) } else { (b, a) };
                edges.push(Edge { from, to, piece });
            }
        }
    }
    edges.sort_unstable_by_key(|edge| edge.from.y);
    edges
}

fn scan(solid: &Shapes, extents: &[(Point, Point)], axis: Axis, size: Point, layout: Layout, out: &mut Vec<Bridge>) {
    let width = layout.width;
    let size = axis.orient(size).y;
    // Spread placement samples twice as finely, so fewer spans fall between bands.
    let fraction = if layout.spread { 4 } else { 2 };
    let step = (width / fraction).max((size + MAX_BANDS - 1) / MAX_BANDS);
    let centres = extents[1..].iter().map(|&(lo, hi)| i32::midpoint(axis.orient(lo).y, axis.orient(hi).y));
    // Also test the middle of each island, so a small island need not line up
    // with the regular bands to have a chance of getting a bridge.
    let mut bands: Vec<i32> = (0..=size - width)
        .step_by(usize::try_from(step).unwrap_or(1))
        .chain(centres.map(|centre| centre - width / 2).filter(|y| (0..=size - width).contains(y)))
        .collect();
    bands.sort_unstable();
    bands.dedup();

    let edges = edges_across(solid, axis);
    let mut remaining = edges.as_slice();
    let mut active: Vec<&Edge> = Vec::new();
    let mut shadows = Vec::new();
    for low in bands {
        let high = low + width;
        active.retain(|edge| edge.to.y >= low);
        let next = remaining.partition_point(|edge| edge.from.y <= high);
        let (arrived, later) = remaining.split_at(next);
        remaining = later;
        active.extend(arrived.iter().filter(|edge| edge.to.y >= low));
        shadows.clear();
        shadows.extend(active.iter().map(|edge| edge.shadow(low, high, low + width / 2)));
        across_strip(&mut shadows, axis, low, high, layout, out);
    }
}

/// What a selection may choose.
struct Rules<'a> {
    layout: Layout,
    /// Whether the feet would fit the finished plate, checked before a span is chosen.
    fits: &'a dyn Fn(Bridge) -> bool,
}

/// Chosen bridges and the ends they put on each piece.
struct Selection {
    picked: Vec<usize>,
    chosen: Vec<bool>,
    /// Spans already found not to fit the finished plate.
    unfit: Vec<bool>,
    /// Distance from the rim in the initial tree of bridges, or MAX if still loose.
    depth: Vec<usize>,
    /// Only ends leading towards the rim count as supports. Ends leading further
    /// into a nested group can't strengthen the group's connection to the rim.
    ends: Vec<Vec<(usize, usize)>>,
}

impl Selection {
    fn pick(&mut self, i: usize, sides: &[usize], candidates: &[Bridge], rules: &Rules<'_>) -> bool {
        let bridge = candidates[i];
        let (spread, shared) = (rules.layout.spread, rules.layout.spread && rules.layout.shared_feet);
        if self.chosen[i]
            || self.unfit[i]
            || self
                .picked
                .iter()
                .any(|&j| bridge.overlaps(candidates[j]) && !(shared && bridge.shares_foot(candidates[j])))
        {
            return false;
        }
        if spread && !(rules.fits)(bridge) {
            self.unfit[i] = true;
            return false;
        }
        self.picked.push(i);
        self.chosen[i] = true;
        for &side in sides {
            self.ends[bridge.pieces[side]].push((i, side));
        }
        true
    }
}

fn choose(candidates: &[Bridge], extents: &[(Point, Point)], rules: &Rules<'_>) -> Selection {
    let mut neighbours = vec![Vec::new(); extents.len()];
    for (i, bridge) in candidates.iter().enumerate() {
        for piece in bridge.pieces {
            neighbours[piece].push(i);
        }
    }
    let mut selected = Selection {
        picked: Vec::new(),
        chosen: vec![false; candidates.len()],
        unfit: vec![false; candidates.len()],
        depth: vec![usize::MAX; extents.len()],
        ends: vec![Vec::new(); extents.len()],
    };
    selected.depth[0] = 0;
    let mut reachable: BTreeSet<usize> = neighbours[0].iter().copied().collect();
    while let Some(i) = reachable.pop_first() {
        let pieces = candidates[i].pieces;
        let Some(side) = pieces.iter().position(|&piece| selected.depth[piece] == usize::MAX) else {
            continue;
        };
        if selected.pick(i, &[side], candidates, rules) {
            // The other end put this bridge on the frontier.
            let piece = pieces[side];
            selected.depth[piece] = selected.depth[pieces[1 - side]] + 1;
            reachable.extend(neighbours[piece].iter().copied());
        }
    }

    let wanted: Vec<usize> =
        extents.iter().map(|&(lo, hi)| if (hi.x - lo.x).max(hi.y - lo.y) >= LARGE_ISLAND_UM { 3 } else { 2 }).collect();
    let layout = rules.layout;
    if !layout.spread {
        for (i, &bridge) in candidates.iter().enumerate() {
            let [left, right] = bridge.pieces.map(|piece| selected.depth[piece]);
            let side = usize::from(right > left);
            let piece = bridge.pieces[side];
            let ends = &selected.ends[piece];
            if left != right
                && selected.depth[piece] != usize::MAX
                && ends.len() < wanted[piece]
                && ends.iter().all(|&(j, end)| bridge.apart(side, candidates[j], end, layout.width))
            {
                selected.pick(i, &[side], candidates, rules);
            }
        }
        return selected;
    }
    for pass in [Pass::Apart, Pass::Close] {
        for (i, &bridge) in candidates.iter().enumerate() {
            let depth = bridge.pieces.map(|piece| selected.depth[piece]);
            if selected.chosen[i] || depth.contains(&usize::MAX) {
                continue;
            }
            // The deeper end gains a support towards the rim. Between pieces at the
            // same depth, each gains a second way to the rim through the other.
            let sides: Vec<usize> = (0..2)
                .filter(|&side| {
                    let piece = bridge.pieces[side];
                    depth[side] >= depth[1 - side] && selected.ends[piece].len() < wanted[piece]
                })
                .collect();
            let spaced = sides.iter().all(|&side| {
                selected.ends[bridge.pieces[side]]
                    .iter()
                    .all(|&(j, end)| bridge.spaced(side, candidates[j], end, layout, pass))
            });
            if !sides.is_empty() && spaced {
                selected.pick(i, &sides, candidates, rules);
            }
        }
    }
    selected
}

/// The pieces of `count` that supports between the pairs `links` leave loose, and those
/// they hold to the rim, piece 0, through only one neighbour.
pub(crate) fn holds(count: usize, links: impl Iterator<Item = [usize; 2]>) -> (Vec<usize>, Vec<usize>) {
    let (mut loose, mut single) = (Vec::new(), Vec::new());
    if count < 2 {
        return (loose, single);
    }
    let mut neighbours = vec![Vec::new(); count];
    for [a, b] in links {
        neighbours[a].push(b);
        neighbours[b].push(a);
    }
    let paths = |without| {
        let mut reached = vec![false; count];
        reached[0] = true;
        let mut queue = VecDeque::from([0]);
        while let Some(piece) = queue.pop_front() {
            for &next in &neighbours[piece] {
                if !reached[next] && Some(next) != without {
                    reached[next] = true;
                    queue.push_back(next);
                }
            }
        }
        reached
    };
    let connected = paths(None);
    for piece in 1..count {
        if !connected[piece] {
            loose.push(piece);
        } else if neighbours[piece].len() == 1 || {
            let can_reach_rim = paths(Some(piece));
            neighbours[piece].iter().filter(|&&next| can_reach_rim[next]).take(2).count() == 1
        } {
            single.push(piece);
        }
    }
    (loose, single)
}

/// The suggested supports, and the pieces with one support towards the rim.
/// The first shape of `solid` is the rim.
pub(crate) fn suggestions(
    solid: &Shapes,
    size_um: (i32, i32),
    layout: Layout,
    fits: &dyn Fn(Bridge) -> bool,
) -> (Vec<Bridge>, Vec<usize>) {
    if solid.len() < 2 {
        return (Vec::new(), Vec::new());
    }
    let extents: Vec<_> = solid
        .iter()
        .map(|shape| bounds(std::slice::from_ref(shape)).unwrap_or((Point::new(0, 0), Point::new(0, 0))))
        .collect();
    let mut candidates = Vec::new();
    let size = Point::new(size_um.0, size_um.1);
    scan(solid, &extents, Axis::X, size, layout, &mut candidates);
    scan(solid, &extents, Axis::Y, size, layout, &mut candidates);
    // For equal gaps, prefer the island's centre line to a bridge near a corner.
    candidates.sort_by_key(|bridge| {
        let middle = i32::midpoint(bridge.axis.orient(bridge.lo).y, bridge.axis.orient(bridge.hi).y);
        let off_centre: i32 = bridge
            .pieces
            .iter()
            .filter(|&&piece| piece != 0)
            .map(|&piece| {
                let (lo, hi) = extents[piece];
                (middle - i32::midpoint(bridge.axis.orient(lo).y, bridge.axis.orient(hi).y)).abs()
            })
            .sum();
        (bridge.gap, off_centre)
    });
    let selected = choose(&candidates, &extents, &Rules { layout, fits });
    let chosen: Vec<Bridge> = selected.picked.iter().map(|&i| candidates[i]).collect();
    let single = if layout.spread {
        // Judged by the supports themselves, as a plate's report is.
        holds(solid.len(), chosen.iter().map(|bridge| bridge.pieces)).1
    } else {
        selected
            .ends
            .iter()
            .enumerate()
            .skip(1)
            .filter_map(|(piece, ends)| (ends.len() == 1).then_some(piece))
            .collect()
    };
    (chosen, single)
}

/// Lay each chosen bridge again on its own centre line, at the first of `sizes` that fits:
/// `fits` compares it with the bridge as chosen, and it must stay clear of the others.
/// Bridges that share a pillar grow together. One that fits none of them stays as it is.
pub(crate) fn grow(
    chosen: &mut [Bridge],
    solid: &Shapes,
    size_um: (i32, i32),
    sizes: &[Layout],
    fits: &dyn Fn(Bridge, Bridge) -> bool,
) {
    let widest = sizes.iter().map(|layout| layout.width).max().unwrap_or(0);
    let edges = [Axis::X, Axis::Y].map(|axis| edges_across(solid, axis));
    for group in pillar_groups(chosen) {
        let first = chosen[group[0]];
        let (axis, centre) = (first.axis, first.centre());
        let limit = axis.orient(Point::new(size_um.0, size_um.1)).y;
        let (from, to) = (centre - widest, centre + widest);
        let edges = &edges[usize::from(axis == Axis::Y)];
        let near: Vec<&Edge> =
            edges[..edges.partition_point(|edge| edge.from.y <= to)].iter().filter(|edge| edge.to.y >= from).collect();
        let grown = sizes.iter().find_map(|&layout| {
            let low = centre - layout.width / 2;
            let high = low + layout.width;
            if low < 0 || high > limit {
                return None;
            }
            let mut shadows: Vec<_> = near
                .iter()
                .filter(|edge| edge.to.y >= low && edge.from.y <= high)
                .map(|edge| edge.shadow(low, high, centre))
                .collect();
            let mut spans = Vec::new();
            across_strip(&mut shadows, axis, low, high, layout, &mut spans);
            let mut laid: Vec<Bridge> = group
                .iter()
                .map(|&i| {
                    spans.iter().copied().find(|span| span.pieces == chosen[i].pieces && span.overlaps(chosen[i]))
                })
                .collect::<Option<_>>()?;
            for i in 1..laid.len() {
                let (left, right) = laid.split_at_mut(i);
                share_pillar(&mut left[i - 1], &mut right[0], layout.landing);
            }
            let clear = |bridge: Bridge| {
                chosen.iter().enumerate().all(|(j, other)| {
                    group.contains(&j) || clearance((bridge.lo, bridge.hi), (other.lo, other.hi)) >= GROWN_GAP_UM
                })
            };
            group.iter().zip(&laid).all(|(&i, &bridge)| clear(bridge) && fits(bridge, chosen[i])).then_some(laid)
        });
        let laid = grown.unwrap_or_else(|| {
            // Too tight to grow, but its feet still become one pillar.
            let mut laid: Vec<Bridge> = group.iter().map(|&i| chosen[i]).collect();
            for i in 1..laid.len() {
                let (left, right) = laid.split_at_mut(i);
                share_pillar(&mut left[i - 1], &mut right[0], first.width());
            }
            laid
        });
        for (&i, bridge) in group.iter().zip(laid) {
            chosen[i] = bridge;
        }
    }
}

/// The chosen bridges, with those joined by shared pillars grouped in order along their line.
fn pillar_groups(chosen: &[Bridge]) -> Vec<Vec<usize>> {
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut order: Vec<usize> = (0..chosen.len()).collect();
    let along = |i: usize| chosen[i].axis.orient(chosen[i].lo).x;
    order.sort_by_key(|&i| along(i));
    for i in order {
        let shares = |group: &&mut Vec<usize>| {
            group.last().is_some_and(|&j| {
                let (a, b) = (chosen[i], chosen[j]);
                a.shares_foot(b) && clearance((a.lo, a.hi), (b.lo, b.hi)) < FOOT_GAP_UM
            })
        };
        if let Some(group) = groups.iter_mut().find(shares) {
            group.push(i);
        } else {
            groups.push(vec![i]);
        }
    }
    groups
}

/// Give two neighbours along a line one foot between them, midway between their own.
fn share_pillar(left: &mut Bridge, right: &mut Bridge, landing: i32) {
    let axis = left.axis;
    let (mut end, mut start) = (axis.orient(left.hi), axis.orient(right.lo));
    start.x = i32::midpoint(end.x - landing, start.x);
    end.x = start.x + landing;
    left.hi = axis.orient(end);
    right.lo = axis.orient(start);
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (i32, i32) = (30_000, 30_000);

    /// A 30 mm plate with one opening, given by two corners, round the islands given.
    fn plate(opening: [i32; 4], islands: &[[i32; 4]]) -> Shapes {
        let [x0, y0, x1, y1] = opening;
        let rim = vec![rectangle(0, 0, SIZE.0, SIZE.1), rectangle(x0, y0, x1, y1)];
        std::iter::once(rim).chain(islands.iter().map(|&[x0, y0, x1, y1]| vec![rectangle(x0, y0, x1, y1)])).collect()
    }

    fn raised(spread: bool) -> Layout {
        Layout {
            width: 1_200,
            landing: 1_200,
            setback: [100, if spread { 1_000 } else { 100 }],
            spread,
            shared_feet: true,
        }
    }

    fn centre(bridge: Bridge) -> i32 {
        i32::midpoint(bridge.axis.orient(bridge.lo).y, bridge.axis.orient(bridge.hi).y)
    }

    #[test]
    fn spans_whose_feet_would_not_fit_are_passed_over_before_choosing() {
        let solid = plate([10_500, 10_500, 19_500, 19_500], &[[12_000, 12_000, 18_000, 18_000]]);
        // As a chamfer might, turn away every span along the island's centre lines.
        let fits = |bridge: Bridge| centre(bridge) != 15_000;
        let (chosen, single) = suggestions(&solid, SIZE, raised(true), &fits);
        assert!(chosen.len() >= 2 && single.is_empty());
        assert!(chosen.iter().all(|&bridge| fits(bridge)));
        // The original placement chose first, and its caller then dropped what didn't fit.
        let (chosen, _) = suggestions(&solid, SIZE, raised(false), &fits);
        assert!(chosen.iter().any(|&bridge| !fits(bridge)));
    }

    #[test]
    fn neighbouring_islands_hold_each_other_on_shared_pillars() {
        // Two 3 mm islands 1 mm apart, 1 mm from the opening's sides, 8.5 mm from its ends.
        let solid = plate(
            [10_500, 5_000, 19_500, 25_000],
            &[[11_500, 13_500, 14_500, 16_500], [15_500, 13_500, 18_500, 16_500]],
        );
        let (chosen, single) = suggestions(&solid, SIZE, raised(false), &|_| true);
        assert_eq!((chosen.len(), single), (2, vec![1, 2]));
        // Spread, the span between them gives each a second way to the rim: one straight
        // line of beams, sharing a pillar on each island.
        let (chosen, single) = suggestions(&solid, SIZE, raised(true), &|_| true);
        assert_eq!((chosen.len(), single), (3, vec![]));
        assert!(chosen.windows(2).all(|pair| pair[0].in_line(pair[1])));
        assert!(chosen.iter().any(|bridge| bridge.pieces == [1, 2]));
    }
}
