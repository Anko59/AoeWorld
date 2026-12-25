//! What the blackboard remembers of soldiers, read along the army. The view
//! lists units by id and the memories are kept by id, so one walk along both
//! answers for every soldier what took a search of the tree for each.
use std::collections::btree_map::Range;
use std::collections::{BTreeMap, BTreeSet};
use std::iter::Peekable;

use crate::view::Unit;

/// Walk the two sorted rosters together. Other views may supply units
/// in any order, which must also be the order of the resulting commands.
pub fn membership<'a>(
    units: &'a [Unit],
    members: &'a BTreeSet<u32>,
) -> impl Iterator<Item = (&'a Unit, bool)> {
    let ordered = units.windows(2).all(|pair| pair[0].id < pair[1].id);
    let mut cursor = members.iter().copied().peekable();
    units.iter().map(move |unit| {
        let present = if ordered {
            while cursor.next_if(|&id| id < unit.id).is_some() {}
            cursor.next_if_eq(&unit.id).is_some()
        } else {
            members.contains(&unit.id)
        };
        (unit, present)
    })
}

/// Reads a memory at ids that mostly ascend. An id behind the walk is
/// searched for, so ids in any order get the answers of `BTreeMap::get`.
pub struct Cursor<'a, V> {
    memory: &'a BTreeMap<u32, V>,
    ahead: Peekable<Range<'a, u32, V>>,
    /// Every entry from this id on is still ahead.
    at: u32,
}

impl<'a, V> Cursor<'a, V> {
    /// A walk that begins at id `start`.
    pub fn new(memory: &'a BTreeMap<u32, V>, start: u32) -> Self {
        Self {
            memory,
            ahead: memory.range(start..).peekable(),
            at: start,
        }
    }

    pub fn get(&mut self, id: u32) -> Option<&'a V> {
        if id < self.at {
            return self.memory.get(&id);
        }
        self.at = id;
        while self.ahead.next_if(|(known, _)| **known < id).is_some() {}
        let (known, value) = self.ahead.peek()?;
        (**known == id).then_some(*value)
    }
}
