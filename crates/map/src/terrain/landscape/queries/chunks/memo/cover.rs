//! Snow and bare rock per tile, once: their rule reads the land around it.
use super::*;
use crate::terrain::relief::Cover;

impl<const N: usize, const W: usize> Memo<'_, N, W> {
    pub(in super::super) fn cancelled(&self) -> &dyn Fn() -> bool {
        self.cancelled
    }
    /// Snow or bare rock on a tile, whose shape of land takes eight heights.
    pub(in super::super) fn cover(
        &self,
        position: TileCoord,
        base: Tile,
    ) -> Result<Option<Cover>, EnvironmentPageError> {
        let index = self.index(position);
        if let Some(index) = index
            && let Some(cover) = self.entries.borrow()[index].cover
        {
            return Ok(cover);
        }
        let cover = self.generator.ground_cover(
            position,
            base.geographic_height_centimeters,
            base.biome,
            self.cancelled,
        )?;
        if let Some(index) = index {
            self.put(index, position, |entry| entry.cover = Some(cover));
        }
        Ok(cover)
    }
}
