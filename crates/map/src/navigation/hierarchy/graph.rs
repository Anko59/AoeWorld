use super::packed::PackedChunk;
use super::*;

#[derive(Debug)]
pub(crate) struct ChunkPortals {
    pub(super) portals: Vec<Portal>,
    pub(super) costs: OnceLock<Vec<Vec<Option<u32>>>>,
    pub(super) labels: grid::Labels,
    pub(super) components: u16,
    pub(super) links: Vec<(u16, u16)>,
    pub(super) packed: Option<PackedChunk>,
    /// Each component's entrances, listed once for every search that visits it.
    pub(super) steps: OnceLock<Steps>,
}

impl ChunkPortals {
    pub(super) fn from_packed(packed: PackedChunk) -> Self {
        Self {
            portals: Vec::new(),
            costs: OnceLock::new(),
            labels: grid::Labels::Empty,
            components: 0,
            links: Vec::new(),
            packed: Some(packed),
            steps: OnceLock::new(),
        }
    }
    pub(super) fn portal_count(&self) -> usize {
        self.packed
            .as_ref()
            .map_or(self.portals.len(), |p| p.view().portal_count())
    }
    pub(super) fn portals(&self) -> impl ExactSizeIterator<Item = Portal> + '_ {
        let view = self.packed.as_ref().map(PackedChunk::view);
        (0..self.portal_count()).map(move |at| match view {
            Some(p) => p.portal(at),
            None => self.portals[at],
        })
    }
    pub(super) fn first_tile(&self, label: u16) -> Option<usize> {
        match &self.packed {
            Some(p) => p.view().first_tile(label),
            None => self.labels.iter().position(|&local| local == label),
        }
    }

    pub(super) fn label(&self, at: usize) -> u16 {
        match &self.packed {
            Some(p) => p.view().label(at),
            None => self.labels[at],
        }
    }
    pub(super) fn labels(&self) -> impl Iterator<Item = u16> + '_ {
        let view = self.packed.as_ref().map(PackedChunk::view);
        self.labels
            .iter()
            .enumerate()
            .map(move |(at, label)| match view {
                Some(p) => p.label(at),
                None => *label,
            })
    }
    pub(super) fn components(&self) -> u16 {
        self.packed
            .as_ref()
            .map_or(self.components, |p| p.view().components())
    }
    pub(super) fn links(&self) -> impl Iterator<Item = (u16, u16)> + '_ {
        let view = self.packed.as_ref().map(PackedChunk::view);
        let count = view.map_or(self.links.len(), |p| p.link_count());
        (0..count).map(move |at| match view {
            Some(p) => p.link(at),
            None => self.links[at],
        })
    }
    pub(super) fn cost(&self, from: usize, to: usize) -> Option<u32> {
        match &self.packed {
            Some(p) => p.view().cost(from, to),
            None => self.costs.get()?.get(from)?.get(to).copied().flatten(),
        }
    }
    pub(super) fn bytes(&self) -> usize {
        let count = self.portals.capacity();
        size_of::<Self>()
            + count * size_of::<Portal>()
            + count * count * size_of::<Option<u32>>()
            + self.labels.bytes()
            + self.links.capacity() * size_of::<(u16, u16)>()
            + count * size_of::<Vec<Option<u32>>>()
            + 64
    }
}

/// A component proof needs only the immutable graph. On unchanged ground
/// borrow it straight from the map, without allocating a ChunkPortals and
/// pinning it in every search's local cache.
pub(super) enum ComponentGraph<'a> {
    Packed(packed::View<'a>, &'a OnceLock<Steps>),
    Shared(Arc<ChunkPortals>),
}

impl Ground<'_> {
    pub(super) fn component_graph(&self, key: Key) -> Result<ComponentGraph<'_>> {
        if let Some(snapshot) = self.generator.static_navigation().get()
            && self.overlay.navigation_key(key) == [0; 32]
            && let Some((view, steps)) = snapshot.packed_graph(key)
        {
            return Ok(ComponentGraph::Packed(view, steps));
        }
        self.portals(key).map(ComponentGraph::Shared)
    }
}

/// Where a component can be entered from, or left to, in the next chunk or
/// another component of the same one. Each list keeps the order in which
/// `links` and then `portals` yield its entrances.
#[derive(Debug, Default)]
struct Entrances {
    starts: Box<[u32]>,
    tiles: Box<[TileCoord]>,
}

impl Entrances {
    fn of(&self, label: u16) -> &[TileCoord] {
        let at = usize::from(label);
        match (self.starts.get(at), self.starts.get(at + 1)) {
            (Some(&from), Some(&to)) => &self.tiles[from as usize..to as usize],
            _ => &[],
        }
    }

    fn pack(lists: Vec<Vec<TileCoord>>) -> Self {
        let mut starts = Vec::with_capacity(lists.len() + 1);
        let mut tiles = Vec::new();
        for list in lists {
            starts.push(tiles.len() as u32);
            tiles.extend(list);
        }
        starts.push(tiles.len() as u32);
        Self {
            starts: starts.into(),
            tiles: tiles.into(),
        }
    }
}

/// The tiles a search enqueues when it settles a component, forward from the
/// origin and backward from the endpoint. Reading them is a slice, where
/// deriving them scanned every link and portal of the chunk, searching its
/// label runs for each, on each visit.
#[derive(Debug, Default)]
pub(super) struct Steps {
    outgoing: Entrances,
    incoming: Entrances,
    /// Labels reachable from a boundary portal, following directed links.
    /// Most chunks have one component and need no extra allocation.
    entered: Box<[bool]>,
}

impl Steps {
    pub(super) fn outgoing(&self, label: u16) -> &[TileCoord] {
        self.outgoing.of(label)
    }

    pub(super) fn incoming(&self, label: u16) -> &[TileCoord] {
        self.incoming.of(label)
    }

    fn build(graph: &ComponentGraph<'_>, key: Key) -> Self {
        let mut outgoing = vec![Vec::new(); usize::from(graph.components()) + 1];
        let mut incoming = outgoing.clone();
        let add = |lists: &mut Vec<Vec<TileCoord>>, label: u16, tile: TileCoord| {
            let at = usize::from(label);
            if at >= lists.len() {
                lists.resize(at + 1, Vec::new());
            }
            lists[at].push(tile);
        };
        for (from, to) in graph.links() {
            if let Some(at) = graph.first_tile(to) {
                add(&mut outgoing, from, grid::tile(key, at));
            }
            if let Some(at) = graph.first_tile(from) {
                add(&mut incoming, to, grid::tile(key, at));
            }
        }
        let mut entered = if graph.components() > 1 {
            vec![false; outgoing.len()]
        } else {
            Vec::new()
        };
        for portal in graph.portals() {
            let label = graph.label(grid::index(portal.tile));
            if label != 0
                && let Some(slot) = entered.get_mut(usize::from(label))
            {
                *slot = true;
            }
            // A one-way portal has a positive outgoing entry at the source
            // and a zero-cost incoming entry at the destination.
            if portal.crossing_cost > 0 {
                add(&mut outgoing, label, portal.cross);
            }
            if portal.bidirectional || portal.crossing_cost == 0 {
                add(&mut incoming, label, portal.cross);
            }
        }
        let mut steps = Self {
            outgoing: Entrances::pack(outgoing),
            incoming: Entrances::pack(incoming),
            entered: Box::default(),
        };
        if !entered.is_empty() {
            if graph.links().next().is_some() {
                let seeds = (1..=graph.components())
                    .filter(|&label| entered[usize::from(label)])
                    .collect();
                steps.follow_links(graph, key, &mut entered, seeds);
            }
            steps.entered = entered.into();
        }
        steps
    }

    fn follow_links(
        &self,
        graph: &ComponentGraph<'_>,
        key: Key,
        entered: &mut [bool],
        mut seeds: Vec<u16>,
    ) {
        while let Some(label) = seeds.pop() {
            // Local links come before crossings in each list.
            for &tile in self.outgoing(label) {
                if !inside(key, tile) {
                    break;
                }
                let next = graph.label(grid::index(tile));
                if !std::mem::replace(&mut entered[usize::from(next)], true) {
                    seeds.push(next);
                }
            }
        }
    }
}

impl ComponentGraph<'_> {
    /// Local islands cannot be entered unless the search starts there.
    /// In that case include just the extra directed successors of the start.
    pub(super) fn entered(&self, key: Key, origin: u16) -> std::borrow::Cow<'_, [bool]> {
        use std::borrow::Cow;
        if self.components() <= 1 {
            return if origin != 0 || self.portals().next().is_some() {
                Cow::Borrowed(&[false, true])
            } else {
                Cow::Borrowed(&[false, false])
            };
        }
        let steps = self.steps(key);
        if origin == 0 || steps.entered[usize::from(origin)] {
            return Cow::Borrowed(&steps.entered);
        }
        let mut entered = steps.entered.to_vec();
        entered[usize::from(origin)] = true;
        steps.follow_links(self, key, &mut entered, vec![origin]);
        Cow::Owned(entered)
    }

    pub(super) fn steps(&self, key: Key) -> &Steps {
        let cell = match self {
            Self::Packed(_, steps) => steps,
            Self::Shared(chunk) => &chunk.steps,
        };
        cell.get_or_init(|| Steps::build(self, key))
    }

    pub(super) fn label(&self, at: usize) -> u16 {
        match self {
            Self::Packed(view, _) => view.label(at),
            Self::Shared(chunk) => chunk.label(at),
        }
    }

    pub(super) fn first_tile(&self, label: u16) -> Option<usize> {
        match self {
            Self::Packed(view, _) => view.first_tile(label),
            Self::Shared(chunk) => chunk.first_tile(label),
        }
    }

    pub(super) fn components(&self) -> u16 {
        match self {
            Self::Packed(view, _) => view.components(),
            Self::Shared(chunk) => chunk.components(),
        }
    }

    fn sources(&self) -> (Option<packed::View<'_>>, Option<&ChunkPortals>) {
        match self {
            Self::Packed(view, _) => (Some(*view), None),
            Self::Shared(chunk) => (None, Some(chunk)),
        }
    }

    pub(super) fn portals(&self) -> impl Iterator<Item = Portal> + '_ {
        let (packed, shared) = self.sources();
        packed
            .into_iter()
            .flat_map(|view| (0..view.portal_count()).map(move |at| view.portal(at)))
            .chain(shared.into_iter().flat_map(|chunk| chunk.portals()))
    }

    pub(super) fn links(&self) -> impl Iterator<Item = (u16, u16)> + '_ {
        let (packed, shared) = self.sources();
        packed
            .into_iter()
            .flat_map(|view| view.links())
            .chain(shared.into_iter().flat_map(|chunk| chunk.links()))
    }
}
