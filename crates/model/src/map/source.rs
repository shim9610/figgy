//! Where a map's tiles come from (#699): the host's archive, lent to each
//! renderer call that reads tiles and never retained (G1).

use super::tile::TileId;

/// What a [`MapSource`] has for one tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileReply<'a> {
    /// The tile's FGM payload, borrowed for the call that asked.
    Ready(&'a [u8]),
    /// Not available yet (a fetch in flight). The renderer draws the
    /// nearest ancestor the source has in the tile's place and counts the
    /// tile as pending; the host prepares again once it arrives.
    Pending,
    /// The archive has nothing in this tile: nothing is drawn there.
    Empty,
}

/// The tiles of one map archive, lent to every call that reads tiles and
/// never retained (G1). A map chart reads one archive: the tiles it has
/// copied to the GPU are reused by id, so a source lent to the chart serves
/// the same payload for the same id every time. To show another archive,
/// register another chart.
pub trait MapSource {
    /// The deepest level the archive holds. A camera zoomed deeper draws
    /// the tiles of this level, enlarged (overzoom).
    fn max_level(&self) -> u8;

    /// Tile `id`'s payload.
    fn tile(&self, id: TileId) -> TileReply<'_>;

    /// How many features layer `layer` holds (its ids are `0..count`), or
    /// `None` when the source does not know. Stepping the selection wraps
    /// at the count; without one it stops at id 0 and never wraps forward.
    fn feature_count(&self, layer: u32) -> Option<u64> {
        let _ = layer;
        None
    }
}
