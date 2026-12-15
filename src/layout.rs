//! Automatic layout engine: hierarchical trees (balanced / compact with contour
//! packing), layered flow layout with crossing minimisation, grid and circular,
//! plus align / distribute / container fitting helpers.

use crate::model::*;
use std::collections::{HashMap, HashSet, VecDeque};

#[derive(Clone, Copy)]
struct Axis {
    dir: Direction,
}

impl Axis {
    /// (breadth size, depth size) of a node
    fn sizes(&self, n: &Node) -> (f32, f32) {
        match self.dir {
            Direction::TopDown | Direction::BottomUp => (n.w, n.h),
            _ => (n.h, n.w),
        }
    }
    /// convert abstract (breadth centre, depth top) into node x,y
    fn place(&self, n: &mut Node, b: f32, dtop: f32) {
        match self.dir {
            Direction::TopDown => {
                n.x = b - n.w * 0.5;
                n.y = dtop;
            }
            Direction::BottomUp => {
                n.x = b - n.w * 0.5;
                n.y = -dtop - n.h;
            }
            Direction::LeftRight => {
                n.y = b - n.h * 0.5;
                n.x = dtop;
            }
            Direction::RightLeft => {
                n.y = b - n.h * 0.5;
                n.x = -dtop - n.w;
            }
        }
    }
    fn depth_side(&self) -> Side {
        match self.dir {
            Direction::TopDown => Side::Bottom,
            Direction::BottomUp => Side::Top,
            Direction::LeftRight => Side::Right,
            Direction::RightLeft => Side::Left,
        }
    }
    fn breadth_neg_side(&self) -> Side {
        match self.dir {
            Direction::TopDown | Direction::BottomUp => Side::Left,
            _ => Side::Top,
        }
    }
}

fn layout_nodes(d: &Diagram) -> Vec<Id> {
    d.nodes.iter().filter(|n| !n.shape.is_container()).map(|n| n.id).collect()
}

/// Block boxes (x, y, w, h) before a layout runs, to tell afterwards which connectors really changed.
fn boxes(d: &Diagram) -> HashMap<Id, [f32; 4]> {
    d.nodes.iter().map(|n| (n.id, [n.x, n.y, n.w, n.h])).collect()
}

/// How much of a connector's hand-made shape survives a layout: 2 = both blocks kept their size
/// and their position relative to each other (leave the connector alone), 1 = same distance along
/// the layout's depth axis (keep the middle-segment position), 0 = start over.
fn kept(before: &HashMap<Id, [f32; 4]>, d: &Diagram, e: &Edge) -> u8 {
    let (Some(a0), Some(b0)) = (before.get(&e.from), before.get(&e.to)) else { return 0 };
    let (Some(a1), Some(b1)) = (d.node(e.from), d.node(e.to)) else { return 0 };
    let rel = |a: &[f32; 4], b: &[f32; 4]| [b[0] - a[0], b[1] - a[1], a[2], a[3], b[2], b[3]];
    let (r0, r1) = (rel(a0, b0), rel(&[a1.x, a1.y, a1.w, a1.h], &[b1.x, b1.y, b1.w, b1.h]));
    let same = |i: usize| (r0[i] - r1[i]).abs() < 0.5;
    if (0..6).all(|i| same(i)) {
        2
    } else if matches!(d.layout.direction, Direction::TopDown | Direction::BottomUp) {
        (same(1) && same(3) && same(5)) as u8
    } else {
        (same(0) && same(2) && same(4)) as u8
    }
}

/// Children map used for tree layouts: hierarchy edges if any exist, otherwise a
/// BFS spanning tree over all connectors.
fn tree_children(d: &Diagram, ids: &[Id]) -> (HashMap<Id, Vec<Id>>, Vec<Id>) {
    let set: HashSet<Id> = ids.iter().copied().collect();
    let has_h = d.edges.iter().any(|e| e.kind == EdgeKind::Hierarchy);
    let mut children: HashMap<Id, Vec<Id>> = HashMap::new();
    let mut has_parent: HashSet<Id> = HashSet::new();
    let pos: HashMap<Id, (f32, f32)> = d.nodes.iter().map(|n| (n.id, (n.x, n.y))).collect();
    if has_h {
        for e in &d.edges {
            if e.kind != EdgeKind::Hierarchy || !set.contains(&e.from) || !set.contains(&e.to) || e.from == e.to {
                continue;
            }
            if has_parent.contains(&e.to) {
                continue;
            }
            children.entry(e.from).or_default().push(e.to);
            has_parent.insert(e.to);
        }
    } else {
        // in-degree based roots, BFS spanning tree
        let mut indeg: HashMap<Id, usize> = HashMap::new();
        for e in &d.edges {
            if set.contains(&e.from) && set.contains(&e.to) && e.from != e.to {
                *indeg.entry(e.to).or_default() += 1;
            }
        }
        let mut order: Vec<Id> = ids.to_vec();
        order.sort_by(|a, b| {
            let ia = indeg.get(a).copied().unwrap_or(0);
            let ib = indeg.get(b).copied().unwrap_or(0);
            ia.cmp(&ib).then(pos[a].1.partial_cmp(&pos[b].1).unwrap_or(std::cmp::Ordering::Equal))
        });
        let mut seen: HashSet<Id> = HashSet::new();
        for r in order {
            if seen.contains(&r) {
                continue;
            }
            seen.insert(r);
            let mut q = VecDeque::from([r]);
            while let Some(c) = q.pop_front() {
                for e in &d.edges {
                    if e.from == c && set.contains(&e.to) && !seen.contains(&e.to) {
                        seen.insert(e.to);
                        has_parent.insert(e.to);
                        children.entry(c).or_default().push(e.to);
                        q.push_back(e.to);
                    }
                }
            }
        }
    }
    // break cycles: nodes reachable from multiple paths were filtered; cycles in hierarchy edges
    let mut roots: Vec<Id> = ids.iter().copied().filter(|i| !has_parent.contains(i)).collect();
    // nodes inside a pure cycle have parents but no root: promote one
    let mut reach: HashSet<Id> = HashSet::new();
    let mut stack = roots.clone();
    while let Some(c) = stack.pop() {
        if !reach.insert(c) {
            continue;
        }
        if let Some(ch) = children.get(&c) {
            stack.extend(ch.iter().copied());
        }
    }
    for i in ids {
        if !reach.contains(i) {
            // detach from its parent and make it a root
            for v in children.values_mut() {
                v.retain(|x| x != i);
            }
            roots.push(*i);
            let mut st = vec![*i];
            while let Some(c) = st.pop() {
                if !reach.insert(c) {
                    continue;
                }
                if let Some(ch) = children.get(&c) {
                    st.extend(ch.iter().copied());
                }
            }
        }
    }
    // order children by current breadth position
    for v in children.values_mut() {
        v.sort_by(|a, b| {
            let pa = pos[a];
            let pb = pos[b];
            pa.0.partial_cmp(&pb.0).unwrap_or(std::cmp::Ordering::Equal).then(pa.1.partial_cmp(&pb.1).unwrap_or(std::cmp::Ordering::Equal))
        });
    }
    roots.sort_by(|a, b| pos[a].0.partial_cmp(&pos[b].0).unwrap_or(std::cmp::Ordering::Equal));
    (children, roots)
}

struct TreeCtx<'a> {
    d: &'a Diagram,
    axis: Axis,
    children: HashMap<Id, Vec<Id>>,
    compact: bool,
    gap: f32,
    vgap: f32,
    /// child centre offset relative to its parent centre (breadth axis)
    rel: HashMap<Id, f32>,
    stacked: HashSet<Id>,
    level_pitch: f32,
}

type Contour = Vec<(f32, f32)>;

impl<'a> TreeCtx<'a> {
    fn sizes(&self, id: Id) -> (f32, f32) {
        self.d.node(id).map(|n| self.axis.sizes(n)).unwrap_or((100.0, 50.0))
    }
    fn is_leaf(&self, id: Id) -> bool {
        self.children.get(&id).map(|v| v.is_empty()).unwrap_or(true)
    }
    fn subtree(&mut self, id: Id) -> Contour {
        let (sb, _sd) = self.sizes(id);
        let kids = self.children.get(&id).cloned().unwrap_or_default();
        if kids.is_empty() {
            return vec![(-sb * 0.5, sb * 0.5)];
        }
        // compact: stack leaf-only children vertically ("hanging" list)
        if self.compact && kids.len() >= 3 && kids.iter().all(|k| self.is_leaf(*k)) {
            self.stacked.insert(id);
            let indent = 14.0;
            let mut maxb: f32 = 0.0;
            let mut total_d = 0.0;
            for k in &kids {
                let (kb, kd) = self.sizes(*k);
                maxb = maxb.max(kb);
                total_d += kd + self.gap * 0.5;
                self.rel.insert(*k, indent + kb * 0.5);
            }
            let left = 0.0_f32.min(-sb * 0.5);
            let right = (indent + maxb).max(sb * 0.5);
            let levels = ((total_d + self.vgap * 0.5) / self.level_pitch).ceil().max(1.0) as usize;
            let mut c = vec![(-sb * 0.5, sb * 0.5)];
            for _ in 0..levels {
                c.push((left.min(indent - 2.0), right));
            }
            return c;
        }
        let contours: Vec<Contour> = kids.iter().map(|k| self.subtree(*k)).collect();
        let mut offsets = vec![0.0f32; kids.len()];
        if self.compact {
            let mut acc: Contour = contours[0].clone();
            for i in 1..kids.len() {
                let c = &contours[i];
                let mut shift = f32::NEG_INFINITY;
                for lv in 0..acc.len().min(c.len()) {
                    shift = shift.max(acc[lv].1 - c[lv].0 + self.gap);
                }
                offsets[i] = shift;
                for lv in 0..c.len() {
                    let (l, r) = (c[lv].0 + shift, c[lv].1 + shift);
                    if lv < acc.len() {
                        acc[lv].0 = acc[lv].0.min(l);
                        acc[lv].1 = acc[lv].1.max(r);
                    } else {
                        acc.push((l, r));
                    }
                }
            }
        } else {
            // balanced: each subtree takes its full width, uniform gaps
            let widths: Vec<(f32, f32)> = contours
                .iter()
                .map(|c| {
                    let l = c.iter().map(|x| x.0).fold(f32::INFINITY, f32::min);
                    let r = c.iter().map(|x| x.1).fold(f32::NEG_INFINITY, f32::max);
                    (l, r)
                })
                .collect();
            let mut cursor = 0.0;
            for i in 0..kids.len() {
                offsets[i] = cursor - widths[i].0;
                cursor += widths[i].1 - widths[i].0 + self.gap;
            }
        }
        let centre = (offsets[0] + offsets[kids.len() - 1]) * 0.5;
        let mut merged: Contour = vec![(-sb * 0.5, sb * 0.5)];
        for (i, k) in kids.iter().enumerate() {
            let o = offsets[i] - centre;
            self.rel.insert(*k, o);
            for (lv, (l, r)) in contours[i].iter().enumerate() {
                let idx = lv + 1;
                if idx < merged.len() {
                    merged[idx].0 = merged[idx].0.min(l + o);
                    merged[idx].1 = merged[idx].1.max(r + o);
                } else {
                    merged.push((l + o, r + o));
                }
            }
        }
        if !self.compact {
            // flatten so balanced trees never interleave
            let l = merged.iter().map(|x| x.0).fold(f32::INFINITY, f32::min);
            let r = merged.iter().map(|x| x.1).fold(f32::NEG_INFINITY, f32::max);
            for m in merged.iter_mut().skip(1) {
                *m = (l, r);
            }
        }
        merged
    }
}

/// Hierarchical tree layout of the whole diagram (or only the trees containing `only`).
pub fn tree_layout(d: &mut Diagram, compact: bool, only: Option<&[Id]>) {
    let before = boxes(d);
    // assistants (staff positions) are placed beside their manager afterwards
    let assistants: Vec<(Id, Id)> = d
        .nodes
        .iter()
        .filter(|n| n.org.as_ref().map(|o| o.assistant).unwrap_or(false))
        .filter_map(|n| d.parent_of(n.id).map(|p| (n.id, p)))
        .collect();
    let ids: Vec<Id> = layout_nodes(d).into_iter().filter(|i| !assistants.iter().any(|a| a.0 == *i)).collect();
    if ids.is_empty() {
        return;
    }
    let axis = Axis { dir: d.layout.direction };
    let (children, mut roots) = tree_children(d, &ids);
    // restrict to selected trees
    let mut tree_of: HashMap<Id, Id> = HashMap::new();
    for r in &roots {
        let mut st = vec![*r];
        while let Some(c) = st.pop() {
            tree_of.insert(c, *r);
            if let Some(ch) = children.get(&c) {
                st.extend(ch.iter().copied());
            }
        }
    }
    if let Some(only) = only {
        let wanted: HashSet<Id> = only.iter().filter_map(|i| tree_of.get(i).copied()).collect();
        roots.retain(|r| wanted.contains(r));
        if roots.is_empty() {
            return;
        }
    }
    // remember anchor: position of the first root (keeps the chart where the user put it)
    let anchor = d.node(roots[0]).map(|n| (n.x, n.y));
    let mut level_size: Vec<f32> = Vec::new();
    let mut levels: HashMap<Id, usize> = HashMap::new();
    for r in &roots {
        let mut st = vec![(*r, 0usize)];
        while let Some((c, l)) = st.pop() {
            levels.insert(c, l);
            if let Some(ch) = children.get(&c) {
                for k in ch {
                    st.push((*k, l + 1));
                }
            }
        }
    }
    let avg_d: f32 = {
        let v: Vec<f32> = levels.keys().filter_map(|i| d.node(*i)).map(|n| axis.sizes(n).1).collect();
        if v.is_empty() {
            60.0
        } else {
            v.iter().sum::<f32>() / v.len() as f32
        }
    };
    let mut ctx = TreeCtx {
        d,
        axis,
        children: children.clone(),
        compact,
        gap: d.layout.h_gap,
        vgap: d.layout.v_gap,
        rel: HashMap::new(),
        stacked: HashSet::new(),
        level_pitch: avg_d + d.layout.v_gap,
    };
    let mut root_contours = Vec::new();
    for r in &roots {
        root_contours.push(ctx.subtree(*r));
    }
    let rel = ctx.rel;
    let stacked = ctx.stacked;
    // place roots side by side
    let mut root_b: Vec<f32> = Vec::new();
    let mut acc: Contour = Vec::new();
    for (i, c) in root_contours.iter().enumerate() {
        let mut shift = 0.0f32;
        if i > 0 {
            shift = f32::NEG_INFINITY;
            let al = acc.iter().map(|x| x.1).fold(f32::NEG_INFINITY, f32::max);
            let cl = c.iter().map(|x| x.0).fold(f32::INFINITY, f32::min);
            shift = shift.max(al - cl + d.layout.h_gap * 2.0);
        }
        root_b.push(shift);
        for (lv, (l, r)) in c.iter().enumerate() {
            if lv < acc.len() {
                acc[lv].0 = acc[lv].0.min(l + shift);
                acc[lv].1 = acc[lv].1.max(r + shift);
            } else {
                acc.push((l + shift, r + shift));
            }
        }
    }
    // level depth sizes (stacked children excluded)
    let stacked_kids: HashSet<Id> = stacked.iter().flat_map(|p| children.get(p).cloned().unwrap_or_default()).collect();
    for (id, l) in &levels {
        if stacked_kids.contains(id) {
            continue;
        }
        let sd = d.node(*id).map(|n| axis.sizes(n).1).unwrap_or(50.0);
        if level_size.len() <= *l {
            level_size.resize(*l + 1, 0.0);
        }
        level_size[*l] = level_size[*l].max(sd);
    }
    // extra room below levels whose managers have assistants
    let mut extra = vec![0.0f32; level_size.len() + 1];
    for (a, m) in &assistants {
        if let (Some(l), Some(an)) = (levels.get(m), d.node(*a)) {
            let ad = axis.sizes(an).1;
            if *l < extra.len() {
                extra[*l] = extra[*l].max(ad + d.layout.v_gap * 0.3);
            }
        }
    }
    let mut level_top = vec![0.0f32; level_size.len() + 1];
    for i in 1..level_top.len() {
        level_top[i] = level_top[i - 1] + level_size.get(i - 1).copied().unwrap_or(0.0) + d.layout.v_gap + extra[i - 1];
    }
    // absolute positions
    let mut place: HashMap<Id, (f32, f32)> = HashMap::new();
    for (ri, r) in roots.iter().enumerate() {
        let mut st = vec![(*r, root_b[ri])];
        while let Some((c, b)) = st.pop() {
            let l = levels.get(&c).copied().unwrap_or(0);
            let dtop = if stacked_kids.contains(&c) {
                0.0 // filled in below
            } else {
                // centre smaller nodes in their level band
                let sd = d.node(c).map(|n| axis.sizes(n).1).unwrap_or(0.0);
                level_top[l] + (level_size.get(l).copied().unwrap_or(sd) - sd) * 0.5 * 0.0
            };
            place.insert(c, (b, dtop));
            if let Some(ch) = children.get(&c) {
                for k in ch {
                    let o = rel.get(k).copied().unwrap_or(0.0);
                    st.push((*k, b + o));
                }
            }
        }
    }
    // stacked children: below the parent, one after another
    for p in &stacked {
        let (pb, pd) = place[p];
        let (psb, psd) = d.node(*p).map(|n| axis.sizes(n)).unwrap_or((0.0, 0.0));
        let _ = psb;
        let mut cur = pd + psd + d.layout.v_gap * 0.5;
        for k in children.get(p).cloned().unwrap_or_default() {
            let (kb, kd) = d.node(k).map(|n| axis.sizes(n)).unwrap_or((0.0, 0.0));
            let _ = kb;
            let b = pb + rel.get(&k).copied().unwrap_or(0.0);
            place.insert(k, (b, cur));
            cur += kd + d.layout.h_gap * 0.5;
        }
    }
    // assistants: beside the manager, in the band reserved below its level
    let mut side_count: HashMap<Id, usize> = HashMap::new();
    for (a, m) in &assistants {
        let Some(&(mb, md)) = place.get(m) else { continue };
        let (msb, msd) = d.node(*m).map(|n| axis.sizes(n)).unwrap_or((0.0, 0.0));
        let (asb, asd) = d.node(*a).map(|n| axis.sizes(n)).unwrap_or((0.0, 0.0));
        let k = side_count.entry(*m).or_default();
        // alternate right / left of the manager's trunk
        let sign = if *k % 2 == 0 { 1.0 } else { -1.0 };
        let b = mb + sign * (msb * 0.5 + 24.0 + asb * 0.5 - msb * 0.25);
        let dt = md + msd + d.layout.v_gap * 0.3 + (*k / 2) as f32 * (asd + 8.0);
        *k += 1;
        place.insert(*a, (b, dt));
    }
    for (id, (b, dt)) in &place {
        if let Some(n) = d.node_mut(*id) {
            if n.locked {
                continue;
            }
            axis.place(n, *b, *dt);
        }
    }
    // translate so the first root stays put
    if let (Some((ax, ay)), Some(r0)) = (anchor, d.node(roots[0])) {
        let (dx, dy) = (ax - r0.x, ay - r0.y);
        let moved: HashSet<Id> = place.keys().copied().collect();
        for n in d.nodes.iter_mut() {
            if moved.contains(&n.id) && !n.locked {
                n.x += dx;
                n.y += dy;
            }
        }
    }
    // connector sides for stacked children; reset others in the laid-out trees
    let moved: HashSet<Id> = place.keys().copied().collect();
    let assistant_side: HashMap<(Id, Id), Side> = assistants
        .iter()
        .filter_map(|(a, m)| {
            let (pa, pm) = (place.get(a)?, place.get(m)?);
            let neg = axis.breadth_neg_side();
            let pos = match neg {
                Side::Left => Side::Right,
                _ => Side::Bottom,
            };
            Some(((*m, *a), if pa.0 >= pm.0 { neg } else { pos }))
        })
        .collect();
    // managers with assistants: run the bus to their subordinates below the assistant band
    let mut bus_mid: HashMap<(Id, Id), f32> = HashMap::new();
    for (a, m) in &assistants {
        let (Some(&(_, md)), Some(&(_, ad))) = (place.get(m), place.get(a)) else { continue };
        let msd = d.node(*m).map(|n| axis.sizes(n).1).unwrap_or(0.0);
        let asd = d.node(*a).map(|n| axis.sizes(n).1).unwrap_or(0.0);
        let mb = md + msd;
        let abot = ad + asd;
        for k in children.get(m).cloned().unwrap_or_default() {
            if let Some(&(_, kd)) = place.get(&k) {
                if kd > abot + 4.0 {
                    let bus = (abot + kd) * 0.5;
                    let v = ((bus - mb) / (kd - mb)).clamp(0.05, 0.95);
                    let cur = bus_mid.get(&(*m, k)).copied().unwrap_or(0.0);
                    bus_mid.insert((*m, k), v.max(cur));
                }
            }
        }
    }
    let keep: HashMap<Id, u8> = d.edges.iter().map(|e| (e.id, kept(&before, d, e))).collect();
    for e in d.edges.iter_mut() {
        if !moved.contains(&e.from) || !moved.contains(&e.to) {
            continue;
        }
        if let Some(v) = bus_mid.get(&(e.from, e.to)) {
            e.from_side = Side::Auto;
            e.to_side = Side::Auto;
            e.mid = *v;
            continue;
        }
        if let Some(s) = assistant_side.get(&(e.from, e.to)) {
            e.from_side = axis.depth_side();
            e.to_side = *s;
            e.routing = Routing::Orthogonal;
        } else if stacked.contains(&e.from) && stacked_kids.contains(&e.to) && e.kind == EdgeKind::Hierarchy {
            e.from_side = axis.depth_side();
            e.to_side = axis.breadth_neg_side();
            e.routing = Routing::Orthogonal;
        } else {
            // a connector whose two blocks stayed put keeps the shape the person gave it
            let k = keep.get(&e.id).copied().unwrap_or(0);
            if k < 2 {
                e.from_side = Side::Auto;
                e.to_side = Side::Auto;
            }
            if k == 0 {
                e.mid = 0.5;
            }
        }
    }
}

/// Layered (Sugiyama-style) layout for flowcharts and general graphs.
pub fn layered_layout(d: &mut Diagram) {
    let ids = layout_nodes(d);
    if ids.is_empty() {
        return;
    }
    let axis = Axis { dir: d.layout.direction };
    let set: HashSet<Id> = ids.iter().copied().collect();
    let anchor = d.bounds().map(|b| (b[0], b[1]));
    let before = boxes(d);
    let mut edges: Vec<(Id, Id)> = d
        .edges
        .iter()
        .filter(|e| set.contains(&e.from) && set.contains(&e.to) && e.from != e.to)
        .map(|e| (e.from, e.to))
        .collect();
    edges.sort();
    edges.dedup();
    // cycle removal by DFS
    let mut adj: HashMap<Id, Vec<Id>> = HashMap::new();
    for (a, b) in &edges {
        adj.entry(*a).or_default().push(*b);
    }
    let mut state: HashMap<Id, u8> = HashMap::new();
    let mut reversed: HashSet<(Id, Id)> = HashSet::new();
    fn dfs(u: Id, adj: &HashMap<Id, Vec<Id>>, st: &mut HashMap<Id, u8>, rev: &mut HashSet<(Id, Id)>) {
        st.insert(u, 1);
        if let Some(vs) = adj.get(&u) {
            for v in vs {
                match st.get(v).copied().unwrap_or(0) {
                    0 => dfs(*v, adj, st, rev),
                    1 => {
                        rev.insert((u, *v));
                    }
                    _ => {}
                }
            }
        }
        st.insert(u, 2);
    }
    let mut start: Vec<Id> = ids.clone();
    start.sort_by(|a, b| {
        let na = d.node(*a).unwrap();
        let nb = d.node(*b).unwrap();
        (na.y, na.x).partial_cmp(&(nb.y, nb.x)).unwrap_or(std::cmp::Ordering::Equal)
    });
    for s in &start {
        if state.get(s).copied().unwrap_or(0) == 0 {
            dfs(*s, &adj, &mut state, &mut reversed);
        }
    }
    let dag: Vec<(Id, Id)> = edges.iter().map(|(a, b)| if reversed.contains(&(*a, *b)) { (*b, *a) } else { (*a, *b) }).collect();
    // longest path layering
    let mut layer: HashMap<Id, usize> = ids.iter().map(|i| (*i, 0)).collect();
    for _ in 0..ids.len() {
        let mut changed = false;
        for (a, b) in &dag {
            let la = layer[a];
            if layer[b] < la + 1 {
                layer.insert(*b, la + 1);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    let nlayers = layer.values().copied().max().unwrap_or(0) + 1;
    // virtual nodes for long edges: represented by negative ids
    let mut layers: Vec<Vec<i64>> = vec![Vec::new(); nlayers];
    let mut breadth_of: HashMap<i64, f32> = HashMap::new();
    for i in &ids {
        let n = d.node(*i).unwrap();
        let c = n.center();
        let b = match axis.dir {
            Direction::TopDown | Direction::BottomUp => c[0],
            _ => c[1],
        };
        breadth_of.insert(*i as i64, b);
        layers[layer[i]].push(*i as i64);
    }
    let mut links: Vec<(i64, i64)> = Vec::new();
    let mut vid: i64 = -1;
    for (a, b) in &dag {
        let (la, lb) = (layer[a], layer[b]);
        let mut prev = *a as i64;
        for l in la + 1..lb {
            layers[l].push(vid);
            breadth_of.insert(vid, (breadth_of[&(*a as i64)] + breadth_of[&(*b as i64)]) * 0.5);
            links.push((prev, vid));
            prev = vid;
            vid -= 1;
        }
        links.push((prev, *b as i64));
    }
    for l in layers.iter_mut() {
        l.sort_by(|a, b| breadth_of[a].partial_cmp(&breadth_of[b]).unwrap_or(std::cmp::Ordering::Equal));
    }
    let mut up: HashMap<i64, Vec<i64>> = HashMap::new();
    let mut down: HashMap<i64, Vec<i64>> = HashMap::new();
    for (a, b) in &links {
        down.entry(*a).or_default().push(*b);
        up.entry(*b).or_default().push(*a);
    }
    let crossings = |layers: &Vec<Vec<i64>>| -> usize {
        let mut total = 0;
        for l in 0..layers.len().saturating_sub(1) {
            let pos: HashMap<i64, usize> = layers[l + 1].iter().enumerate().map(|(i, v)| (*v, i)).collect();
            let mut segs: Vec<(usize, usize)> = Vec::new();
            for (i, v) in layers[l].iter().enumerate() {
                if let Some(ds) = down.get(v) {
                    for w in ds {
                        if let Some(p) = pos.get(w) {
                            segs.push((i, *p));
                        }
                    }
                }
            }
            for x in 0..segs.len() {
                for y in x + 1..segs.len() {
                    let (a, b) = (segs[x], segs[y]);
                    if (a.0 < b.0 && a.1 > b.1) || (a.0 > b.0 && a.1 < b.1) {
                        total += 1;
                    }
                }
            }
        }
        total
    };
    let mut best = layers.clone();
    let mut best_c = crossings(&layers);
    for it in 0..12 {
        let downward = it % 2 == 0;
        let range: Vec<usize> = if downward { (1..nlayers).collect() } else { (0..nlayers.saturating_sub(1)).rev().collect() };
        for l in range {
            let other = if downward { l - 1 } else { l + 1 };
            let pos: HashMap<i64, usize> = layers[other].iter().enumerate().map(|(i, v)| (*v, i)).collect();
            let nb = if downward { &up } else { &down };
            let cur_pos: HashMap<i64, usize> = layers[l].iter().enumerate().map(|(i, v)| (*v, i)).collect();
            let mut keyed: Vec<(f32, i64)> = layers[l]
                .iter()
                .map(|v| {
                    let ps: Vec<f32> = nb.get(v).map(|x| x.iter().filter_map(|w| pos.get(w)).map(|p| *p as f32).collect()).unwrap_or_default();
                    let k = if ps.is_empty() { cur_pos[v] as f32 } else { ps.iter().sum::<f32>() / ps.len() as f32 };
                    (k, *v)
                })
                .collect();
            keyed.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
            layers[l] = keyed.into_iter().map(|x| x.1).collect();
        }
        let c = crossings(&layers);
        if c < best_c {
            best_c = c;
            best = layers.clone();
        }
    }
    let layers = best;
    // coordinate assignment
    let size_b = |v: i64| -> f32 {
        if v < 0 {
            8.0
        } else {
            d.node(v as Id).map(|n| axis.sizes(n).0).unwrap_or(40.0)
        }
    };
    let gap = d.layout.h_gap;
    let mut bpos: HashMap<i64, f32> = HashMap::new();
    for l in &layers {
        let total: f32 = l.iter().map(|v| size_b(*v)).sum::<f32>() + gap * (l.len().saturating_sub(1)) as f32;
        let mut cur = -total * 0.5;
        for v in l {
            let s = size_b(*v);
            bpos.insert(*v, cur + s * 0.5);
            cur += s + gap;
        }
    }
    for it in 0..10 {
        let downward = it % 2 == 0;
        let order: Vec<usize> = if downward { (1..nlayers).collect() } else { (0..nlayers.saturating_sub(1)).rev().collect() };
        for l in order {
            let nb = if downward { &up } else { &down };
            let mut want: Vec<f32> = layers[l]
                .iter()
                .map(|v| {
                    let ps: Vec<f32> = nb.get(v).map(|x| x.iter().filter_map(|w| bpos.get(w).copied()).collect()).unwrap_or_default();
                    if ps.is_empty() {
                        bpos[v]
                    } else {
                        ps.iter().sum::<f32>() / ps.len() as f32
                    }
                })
                .collect();
            // resolve overlaps keeping order
            for i in 1..want.len() {
                let min = want[i - 1] + (size_b(layers[l][i - 1]) + size_b(layers[l][i])) * 0.5 + gap;
                if want[i] < min {
                    want[i] = min;
                }
            }
            for i in (0..want.len().saturating_sub(1)).rev() {
                let max = want[i + 1] - (size_b(layers[l][i + 1]) + size_b(layers[l][i])) * 0.5 - gap;
                if want[i] > max {
                    want[i] = max;
                }
            }
            for (i, v) in layers[l].iter().enumerate() {
                bpos.insert(*v, want[i]);
            }
        }
    }
    // depth
    let mut lsize = vec![0.0f32; nlayers];
    for i in &ids {
        let sd = axis.sizes(d.node(*i).unwrap()).1;
        lsize[layer[i]] = lsize[layer[i]].max(sd);
    }
    let mut ltop = vec![0.0f32; nlayers];
    for l in 1..nlayers {
        ltop[l] = ltop[l - 1] + lsize[l - 1] + d.layout.v_gap;
    }
    for i in &ids {
        let b = bpos[&(*i as i64)];
        let l = layer[i];
        let n = d.node_mut(*i).unwrap();
        if n.locked {
            continue;
        }
        let sd = axis.sizes(n).1;
        axis.place(n, b, ltop[l] + (lsize[l] - sd) * 0.5);
    }
    if let (Some((ax, ay)), Some(nb)) = (anchor, d.bounds()) {
        let (dx, dy) = (ax - nb[0], ay - nb[1]);
        for n in d.nodes.iter_mut() {
            if !n.shape.is_container() && !n.locked {
                n.x += dx;
                n.y += dy;
            }
        }
    }
    let keep: HashMap<Id, u8> = d.edges.iter().map(|e| (e.id, kept(&before, d, e))).collect();
    for e in d.edges.iter_mut() {
        let k = keep.get(&e.id).copied().unwrap_or(0);
        if k < 2 {
            e.from_side = Side::Auto;
            e.to_side = Side::Auto;
        }
        if k == 0 {
            e.mid = 0.5;
        }
    }
}

pub fn grid_layout(d: &mut Diagram) {
    let mut ids = layout_nodes(d);
    if ids.is_empty() {
        return;
    }
    let anchor = d.bounds().map(|b| (b[0], b[1])).unwrap_or((0.0, 0.0));
    let before = boxes(d);
    ids.sort_by(|a, b| {
        let na = d.node(*a).unwrap();
        let nb = d.node(*b).unwrap();
        ((na.y / 40.0).round(), na.x).partial_cmp(&((nb.y / 40.0).round(), nb.x)).unwrap_or(std::cmp::Ordering::Equal)
    });
    let cols = (ids.len() as f32).sqrt().ceil() as usize;
    let cw = ids.iter().map(|i| d.node(*i).unwrap().w).fold(0.0, f32::max) + d.layout.h_gap;
    let ch = ids.iter().map(|i| d.node(*i).unwrap().h).fold(0.0, f32::max) + d.layout.v_gap * 0.6;
    let hg = d.layout.h_gap;
    for (k, id) in ids.iter().enumerate() {
        let n = d.node_mut(*id).unwrap();
        if n.locked {
            continue;
        }
        let (c, r) = (k % cols, k / cols);
        n.x = anchor.0 + c as f32 * cw + (cw - hg - n.w) * 0.5;
        n.y = anchor.1 + r as f32 * ch;
    }
    let keep: HashMap<Id, u8> = d.edges.iter().map(|e| (e.id, kept(&before, d, e))).collect();
    for e in d.edges.iter_mut().filter(|e| keep.get(&e.id).copied().unwrap_or(0) < 2) {
        e.from_side = Side::Auto;
        e.to_side = Side::Auto;
    }
}

pub fn circular_layout(d: &mut Diagram) {
    let ids = layout_nodes(d);
    if ids.is_empty() {
        return;
    }
    let anchor = d.bounds().map(|b| (b[0], b[1])).unwrap_or((0.0, 0.0));
    let before = boxes(d);
    let per: f32 = ids.iter().map(|i| d.node(*i).unwrap().w.max(d.node(*i).unwrap().h) + d.layout.h_gap).sum();
    let r = (per / std::f32::consts::TAU).max(120.0);
    let n = ids.len();
    for (k, id) in ids.iter().enumerate() {
        let a = std::f32::consts::TAU * k as f32 / n as f32 - std::f32::consts::FRAC_PI_2;
        let nd = d.node_mut(*id).unwrap();
        if nd.locked {
            continue;
        }
        nd.x = anchor.0 + r + r * a.cos() - nd.w * 0.5 + 100.0;
        nd.y = anchor.1 + r + r * a.sin() - nd.h * 0.5 + 50.0;
    }
    let keep: HashMap<Id, u8> = d.edges.iter().map(|e| (e.id, kept(&before, d, e))).collect();
    for e in d.edges.iter_mut().filter(|e| keep.get(&e.id).copied().unwrap_or(0) < 2) {
        e.routing = if e.routing == Routing::Orthogonal { Routing::Straight } else { e.routing };
        e.from_side = Side::Auto;
        e.to_side = Side::Auto;
    }
}

/// Containers keep the nodes that were inside them: remember membership, then refit.
pub fn container_members(d: &Diagram) -> Vec<(Id, Vec<Id>)> {
    let mut out = Vec::new();
    for c in d.nodes.iter().filter(|n| n.shape.is_container()) {
        let members: Vec<Id> = d
            .nodes
            .iter()
            .filter(|n| n.id != c.id && !n.shape.is_container() && c.contains(n.center()))
            .map(|n| n.id)
            .collect();
        out.push((c.id, members));
    }
    out
}

pub fn fit_containers(d: &mut Diagram, members: &[(Id, Vec<Id>)]) {
    for (cid, ms) in members {
        if ms.is_empty() {
            continue;
        }
        let mut b = [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY];
        for m in ms {
            if let Some(n) = d.node(*m) {
                b[0] = b[0].min(n.x);
                b[1] = b[1].min(n.y);
                b[2] = b[2].max(n.x + n.w);
                b[3] = b[3].max(n.y + n.h);
            }
        }
        if !b[0].is_finite() {
            continue;
        }
        if let Some(c) = d.node_mut(*cid) {
            if c.locked {
                continue;
            }
            let pad = 20.0;
            c.x = b[0] - pad;
            c.y = b[1] - pad - crate::geometry::HEADER_H;
            c.w = b[2] - b[0] + pad * 2.0;
            c.h = b[3] - b[1] + pad * 2.0 + crate::geometry::HEADER_H;
        }
    }
}

/// Run the diagram's chosen layout algorithm.
pub fn apply_layout(d: &mut Diagram) {
    let members = container_members(d);
    match d.layout.algo {
        LayoutAlgo::TreeBalanced => tree_layout(d, false, None),
        LayoutAlgo::TreeCompact => tree_layout(d, true, None),
        LayoutAlgo::Layered => layered_layout(d),
        LayoutAlgo::Grid => grid_layout(d),
        LayoutAlgo::Circular => circular_layout(d),
    }
    fit_containers(d, &members);
}

/// Incremental re-layout after an org change: only the tree containing `id` moves,
/// anchored at its root, so the rest of the drawing is untouched.
pub fn relayout_around(d: &mut Diagram, id: Id) {
    let members = container_members(d);
    match d.layout.algo {
        LayoutAlgo::TreeCompact => tree_layout(d, true, Some(&[id])),
        LayoutAlgo::TreeBalanced => tree_layout(d, false, Some(&[id])),
        _ => return,
    }
    fit_containers(d, &members);
}

pub enum Align {
    Left,
    HCenter,
    Right,
    Top,
    VMiddle,
    Bottom,
}

pub fn align(d: &mut Diagram, ids: &[Id], how: Align) {
    let ns: Vec<&Node> = d.nodes.iter().filter(|n| ids.contains(&n.id)).collect();
    if ns.len() < 2 {
        return;
    }
    let minx = ns.iter().map(|n| n.x).fold(f32::INFINITY, f32::min);
    let maxx = ns.iter().map(|n| n.x + n.w).fold(f32::NEG_INFINITY, f32::max);
    let miny = ns.iter().map(|n| n.y).fold(f32::INFINITY, f32::min);
    let maxy = ns.iter().map(|n| n.y + n.h).fold(f32::NEG_INFINITY, f32::max);
    for n in d.nodes.iter_mut().filter(|n| ids.contains(&n.id) && !n.locked) {
        match how {
            Align::Left => n.x = minx,
            Align::Right => n.x = maxx - n.w,
            Align::HCenter => n.x = (minx + maxx) * 0.5 - n.w * 0.5,
            Align::Top => n.y = miny,
            Align::Bottom => n.y = maxy - n.h,
            Align::VMiddle => n.y = (miny + maxy) * 0.5 - n.h * 0.5,
        }
    }
}

pub fn distribute(d: &mut Diagram, ids: &[Id], horizontal: bool) {
    let mut ns: Vec<(Id, f32, f32)> = d
        .nodes
        .iter()
        .filter(|n| ids.contains(&n.id))
        .map(|n| if horizontal { (n.id, n.x, n.w) } else { (n.id, n.y, n.h) })
        .collect();
    if ns.len() < 3 {
        return;
    }
    ns.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    let start = ns[0].1;
    let end = ns.last().map(|x| x.1 + x.2).unwrap();
    let total: f32 = ns.iter().map(|x| x.2).sum();
    let gap = (end - start - total) / (ns.len() - 1) as f32;
    let mut cur = start;
    for (id, _, s) in ns {
        if let Some(n) = d.node_mut(id) {
            if !n.locked {
                if horizontal {
                    n.x = cur
                } else {
                    n.y = cur
                }
            }
        }
        cur += s + gap;
    }
}

pub fn same_size(d: &mut Diagram, ids: &[Id]) {
    let Some(first) = ids.first().and_then(|i| d.node(*i)).map(|n| (n.w, n.h)) else { return };
    for n in d.nodes.iter_mut().filter(|n| ids.contains(&n.id) && !n.locked) {
        let c = n.center();
        n.w = first.0;
        n.h = first.1;
        n.x = c[0] - n.w * 0.5;
        n.y = c[1] - n.h * 0.5;
    }
}

pub fn snap_all(d: &mut Diagram) {
    let g = d.grid.max(1.0);
    for n in d.nodes.iter_mut().filter(|n| !n.locked) {
        n.x = (n.x / g).round() * g;
        n.y = (n.y / g).round() * g;
        n.w = (n.w / g).round().max(1.0) * g;
        n.h = (n.h / g).round().max(1.0) * g;
    }
}

/// Equalise sizes of nodes on the same hierarchy level (largest wins).
pub fn equalize_levels(d: &mut Diagram) {
    let lv = crate::theme::levels(d);
    let mut maxs: HashMap<usize, (f32, f32)> = HashMap::new();
    for n in d.nodes.iter().filter(|n| !n.shape.is_container() && n.shape != ShapeKind::Text) {
        let l = lv.get(&n.id).copied().unwrap_or(0);
        let e = maxs.entry(l).or_insert((0.0, 0.0));
        e.0 = e.0.max(n.w);
        e.1 = e.1.max(n.h);
    }
    for n in d.nodes.iter_mut().filter(|n| !n.shape.is_container() && n.shape != ShapeKind::Text && !n.locked) {
        let l = lv.get(&n.id).copied().unwrap_or(0);
        if let Some((w, h)) = maxs.get(&l) {
            let c = n.center();
            n.w = *w;
            n.h = *h;
            n.x = c[0] - w * 0.5;
            n.y = c[1] - h * 0.5;
        }
    }
}

/// Checks for an org chart: cycles in the hierarchy and positions with several managers.
pub fn validate(d: &Diagram) -> Vec<String> {
    let mut out = Vec::new();
    let mut parents: HashMap<Id, usize> = HashMap::new();
    for e in d.edges.iter().filter(|e| e.kind == EdgeKind::Hierarchy) {
        *parents.entry(e.to).or_default() += 1;
    }
    for (id, c) in &parents {
        if *c > 1 {
            if let Some(n) = d.node(*id) {
                out.push(format!("'{}': {} solid managers (use dotted lines for functional reporting)", n.label(), c));
            }
        }
    }
    for n in &d.nodes {
        let mut seen = HashSet::new();
        let mut cur = n.id;
        while let Some(p) = d.parent_of(cur) {
            if !seen.insert(p) || p == n.id {
                out.push(format!("Reporting cycle through '{}'", n.label()));
                break;
            }
            cur = p;
        }
    }
    out.sort();
    out.dedup();
    out
}
