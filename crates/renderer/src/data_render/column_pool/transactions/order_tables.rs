//! Shared inverse category order tables (#647).
//!
//! An axis with a [`crate::config::AxisOptions::category_order`] draws
//! category `order[s]` in slot `s`. The families that read the order (tile
//! matrices, category bars) need the inverse, the slot of each category.
//! The pool holds it once per order allocation: one internal `u32` index
//! column per distinct `category_order` `Arc`, keyed by the `Arc`'s
//! allocation identity (ARCHITECTURE.md, "Identity and staleness checks").
//! Every series and docked track drawn on that order reads the same table,
//! so ten tracks beside a heatmap add no copy of it.
//!
//! The entry holds a `Weak` of the order, which pins the allocation so its
//! address cannot be reused while the entry stands, and tells when the
//! order is gone: [`ColumnPool::stale_order_table`] names an entry whose
//! order has no strong reference left, for the renderer to release.

use super::*;

/// A resident inverse order table: the order it inverts and its member
/// column, `[u32]` index lanes, value `c` the slot of category `c`.
#[derive(Debug, Clone)]
#[cfg_attr(not(any(feature = "bar", feature = "tile_matrix")), allow(dead_code))]
pub(crate) struct OrderTableSlot {
    pub order: std::sync::Weak<[u32]>,
    pub column: ColumnId,
}

/// The key of an order's table: the address of its allocation, pinned by
/// the entry's `Weak`.
#[cfg(any(feature = "bar", feature = "tile_matrix"))]
fn order_key(order: &Arc<[u32]>) -> usize {
    Arc::as_ptr(order).cast::<u32>() as usize
}

/// The inverse of `order` as a column source: row `order[s]` holds `s`.
/// The rows are written in slot order, so the writer's random access does
/// the inversion; nothing is buffered.
#[cfg(any(feature = "bar", feature = "tile_matrix"))]
struct InverseOrder<'a>(&'a [u32]);

#[cfg(any(feature = "bar", feature = "tile_matrix"))]
impl ColumnSource for InverseOrder<'_> {
    fn len(&self) -> usize {
        self.0.len()
    }

    fn write_pairs(&self, dst: &mut ColumnPairWriter<'_>) {
        for (slot, &category) in self.0.iter().enumerate() {
            dst.write_value(category as usize, slot as f64);
        }
    }

    fn lanes(&self) -> crate::ColumnLanes {
        crate::ColumnLanes::Single
    }
}

impl ColumnPool {
    /// The handle of `order`'s inverse table, when one is resident.
    #[cfg(any(feature = "bar", feature = "tile_matrix"))]
    pub(crate) fn order_table(&self, order: &Arc<[u32]>) -> Option<ColumnHandle> {
        self.order_tables
            .get(&order_key(order))
            .filter(|slot| std::ptr::eq(slot.order.as_ptr(), Arc::as_ptr(order)))
            .and_then(|slot| self.handle_for(&slot.column))
    }

    test_internals_pub! {
        /// The inverse category order tables resident (#647): one per
        /// order allocation a configuration drew on, however many series
        /// and tracks share it. Test support.
        test fn order_table_count(&self) -> usize {
            self.order_tables.len()
        }
    }

    test_internals_pub! {
        /// The values of every resident order table: one `u32` slot per
        /// category of each order. Test support.
        test fn order_table_values(&self) -> usize {
            self.order_tables
                .values()
                .filter_map(|slot| self.slot(&slot.column))
                .map(|column| column.len_values)
                .sum()
        }
    }

    /// Whether `id` is the member column of an order table.
    pub(crate) fn is_order_table_column(&self, id: &str) -> bool {
        self.order_tables.values().any(|slot| slot.column == id)
    }

    /// Upload `order`'s inverse table unless it is resident. `prepare` runs
    /// on the pool as it will be published, with whether the upload moved
    /// other columns, as for [`Self::upsert_triangles_with`]; `None` when
    /// the table was already resident or the order is empty. The order is
    /// a permutation of the axis' categories (the model's validation); a
    /// value past its length fails the upload.
    #[cfg(any(feature = "bar", feature = "tile_matrix"))]
    pub(crate) fn insert_order_table_with<T>(
        &mut self,
        order: &Arc<[u32]>,
        ctx: GpuAllocCtx<'_>,
        prepare: impl FnOnce(&ColumnPool, bool) -> crate::Result<T>,
    ) -> crate::Result<Option<T>> {
        if order.is_empty() || self.order_table(order).is_some() {
            return Ok(None);
        }
        let token = self.member_token()?;
        let id = format!("{MEMBER_SEPARATOR}order{MEMBER_SEPARATOR}{token}");
        let source = InverseOrder(order);
        let columns: [(&str, &dyn ColumnSource); 1] = [(id.as_str(), &source)];
        self.order_tables.try_reserve(1).map_err(|error| {
            crate::FiggyError::StateAllocationFailed {
                resource: "category order table registry",
                reason: error.to_string(),
            }
        })?;
        let layout_before = self.layout_generation;
        let batch = self.begin_add_columns_observed(&columns, ctx, None, Some(0))?;
        let relocated = batch.pool.layout_generation != layout_before;
        let value = finish_member_batch(batch, &[], |pool| prepare(pool, relocated))?;
        self.order_tables.insert(
            order_key(order),
            OrderTableSlot {
                order: Arc::downgrade(order),
                column: id,
            },
        );
        Ok(Some(value))
    }

    /// The member column of an order table whose order is gone: no strong
    /// reference to it is left, so no chart can draw on it again.
    #[cfg(any(feature = "bar", feature = "tile_matrix"))]
    pub(crate) fn stale_order_table(&self) -> Option<&str> {
        self.order_tables
            .values()
            .find(|slot| slot.order.strong_count() == 0)
            .map(|slot| slot.column.as_str())
    }

    /// Free the order table whose member column is `column`. `prepare` runs
    /// on the pool as it will be published, as for
    /// [`Self::remove_triangles_with`]; `None` when no table has it.
    #[cfg(any(feature = "bar", feature = "tile_matrix"))]
    pub(crate) fn remove_order_table_with<T>(
        &mut self,
        column: &str,
        prepare: impl FnOnce(&ColumnPool) -> crate::Result<T>,
    ) -> crate::Result<Option<T>> {
        let Some(key) = self
            .order_tables
            .iter()
            .find(|(_, slot)| slot.column == column)
            .map(|(key, _)| *key)
        else {
            return Ok(None);
        };
        let removal = self.begin_remove_columns(&[column])?;
        let value = prepare(&*removal.pool)?;
        removal.commit();
        self.order_tables.remove(&key);
        Ok(Some(value))
    }
}
