//! Map links (#699 phase 4): one axis pair of a Cartesian chart follows a
//! map chart's view, or the map follows the chart. A link holds the two
//! ids, the layer, the owner, the aspect flag and the revisions each side
//! had when it last synced (the generation pattern): no copy of a column,
//! a document or a tile. It syncs at the start of every prepare, export
//! and pick of either side, through the setters a host uses, so a follower
//! is validated and invalidated as after a host's own edit.

use super::*;
use crate::layout::{DataArea, FitStrategy, RectF};
use crate::map::placement::{self, Placement};
use crate::map::{MapConfig, MapError, MapLinkError};

/// A map link (#699 phase 4), issued by [`Renderer::link_map`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MapLinkId(ChartId);

/// Which side of a map link sets the view when both moved, and on the
/// first sync ([`Renderer::link_map`]). Otherwise the side that moved since
/// the last sync sets it: a pan of the follower makes it the owner for
/// that edit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum LinkOwner {
    /// The map's camera and data area set the chart's ranges and data area.
    Map,
    /// The chart's ranges and data area set the map's camera and data area.
    Chart,
}

/// One link's record.
pub(super) struct MapLink {
    id: MapLinkId,
    map: ChartId,
    chart: ChartId,
    layer: crate::LayerRef,
    owner: LinkOwner,
    aspect: bool,
    /// The map's and the chart's revisions after the last sync.
    seen: Option<(RenderRevision, RenderRevision)>,
}

/// A side of a link: the links a call syncs or forgets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Side {
    Map(ChartId),
    Chart(ChartId),
}

impl MapLink {
    fn touches(&self, side: Side) -> bool {
        match side {
            Side::Map(id) => self.map == id,
            Side::Chart(id) => self.chart == id,
        }
    }
}

fn refused(error: MapLinkError) -> FiggyError {
    FiggyError::Map(MapError::Link(error))
}

/// The plot a layer draws in: the chart's own (the base and its overlays
/// share it) or a subplot's. A plot follows at most one map.
fn plot_of(layer: crate::LayerRef) -> Result<Option<usize>> {
    match layer {
        crate::LayerRef::Base | crate::LayerRef::Overlay(_) => Ok(None),
        crate::LayerRef::Subplot(index) => Ok(Some(index)),
        _ => Err(refused(MapLinkError::Layer)),
    }
}

/// The x and y axes of `layer` in `config`, refused unless they can follow
/// a map.
fn axes(config: &Config, layer: crate::LayerRef) -> Result<(&AxisOptions, &AxisOptions)> {
    let (x, y) = match layer {
        crate::LayerRef::Base => (&config.bottom_x, &config.left_y),
        crate::LayerRef::Overlay(index) => {
            let overlay = config
                .overlays
                .get(index)
                .ok_or(refused(MapLinkError::Layer))?;
            (
                if overlay.link_x {
                    &config.bottom_x
                } else {
                    &overlay.x_axis
                },
                if overlay.link_y {
                    &config.left_y
                } else {
                    &overlay.y_axis
                },
            )
        }
        crate::LayerRef::Subplot(index) => {
            let subplot = config
                .subplots
                .get(index)
                .ok_or(refused(MapLinkError::Layer))?;
            if subplot.link_x.is_some() || subplot.link_y.is_some() {
                return Err(refused(MapLinkError::FollowsCell));
            }
            (&subplot.config.bottom_x, &subplot.config.left_y)
        }
        _ => return Err(refused(MapLinkError::Layer)),
    };
    if !matches!(x.scale, AxisScale::Linear)
        || !matches!(y.scale, AxisScale::WebMercator)
        || x.inverted
        || y.inverted
        || x.categories.is_some()
    {
        return Err(refused(MapLinkError::Axes));
    }
    Ok((x, y))
}

/// [`axes`], to write.
fn axes_mut(
    config: &mut Config,
    layer: crate::LayerRef,
) -> Option<(&mut AxisOptions, &mut AxisOptions)> {
    match layer {
        crate::LayerRef::Base => Some((&mut config.bottom_x, &mut config.left_y)),
        crate::LayerRef::Overlay(index) => {
            // Disjoint field borrows: the base axes beside the overlay.
            let (bottom_x, left_y) = (&mut config.bottom_x, &mut config.left_y);
            let overlay = config.overlays.get_mut(index)?;
            let (link_x, link_y) = (overlay.link_x, overlay.link_y);
            Some((
                if link_x {
                    bottom_x
                } else {
                    &mut overlay.x_axis
                },
                if link_y { left_y } else { &mut overlay.y_axis },
            ))
        }
        crate::LayerRef::Subplot(index) => {
            let subplot = &mut config.subplots.get_mut(index)?.config;
            Some((&mut subplot.bottom_x, &mut subplot.left_y))
        }
        _ => None,
    }
}

/// The config whose data area the plot of `layer` is.
fn plot_config(config: &Config, plot: Option<usize>) -> Result<&Config> {
    match plot {
        None => Ok(config),
        Some(index) => config
            .subplots
            .get(index)
            .map(|subplot| &subplot.config)
            .ok_or(refused(MapLinkError::Layer)),
    }
}

fn plot_config_mut(config: &mut Config, plot: Option<usize>) -> Option<&mut Config> {
    match plot {
        None => Some(config),
        Some(index) => config
            .subplots
            .get_mut(index)
            .map(|subplot| &mut subplot.config),
    }
}

/// The chart's data area for `plot`, in the logical pixels of the canvas
/// its document covers (`Config::document_area` at the origin): the
/// canvas a linked map is drawn on.
fn plot_area(config: &Config, plot: Option<usize>) -> Result<RectF> {
    let document = config.document_area();
    let area = plot_config(config, plot)?
        .data_area()
        .map_err(|_| refused(MapLinkError::DataArea))?
        .0;
    Ok(RectF {
        x: area.x as f32 - document.x as f32,
        y: area.y as f32 - document.y as f32,
        width: area.width as f32,
        height: area.height as f32,
    })
}

impl Renderer {
    /// Links map chart `map` and the axis pair of `layer` in chart `chart`
    /// (#699 phase 4): the chart's x axis (longitude, linear) and y axis
    /// (latitude, [`AxisScale::WebMercator`]) and its data area follow the
    /// map's camera and data area, or the map follows them. `layer` is the
    /// chart's base, an overlay (its own axes, or the base's it links) or
    /// a subplot with its own axes.
    ///
    /// On each prepare, export and pick of either side the link syncs
    /// them: the side that moved since the last sync sets the view, and
    /// `owner` sets it on the first sync and when both moved. The follower
    /// is written through the setters a host uses ([`ChartMut::set_config`],
    /// [`MapChartMut::set_config`]), so its ranges, its data area and the
    /// map's camera stay in its document. Nothing else is copied.
    ///
    /// With `aspect`, the map keeps one scale: when the chart sets the
    /// view, its y range is widened or narrowed about its Mercator middle
    /// to match its x range over the data area. Without it the map is
    /// drawn stretched to the chart's y range; strokes and points stay
    /// round. Draw the map at the size of the chart's document and the
    /// chart over it, in the same region (rule 11); the map's data area is
    /// placed in that canvas.
    ///
    /// Refused ([`MapError::Link`]) for a layer whose x axis is not linear
    /// or whose y axis is not Web Mercator, an inverted axis, a subplot
    /// whose axis follows another cell, and a plot that already follows a
    /// map. A map may have any number of linked charts. A streamed chart
    /// has no Web Mercator axis and a monotonic or radial chart has its own
    /// id, so none can be linked. The first sync runs now: a link that
    /// cannot sync is refused and not kept.
    pub fn link_map(
        &mut self,
        map: MapChartId,
        chart: ChartId,
        layer: crate::LayerRef,
        owner: LinkOwner,
        aspect: bool,
    ) -> Result<MapLinkId> {
        let result = self.link_map_unreported(map, chart, layer, owner, aspect);
        self.reported(result)
    }

    fn link_map_unreported(
        &mut self,
        map: MapChartId,
        chart: ChartId,
        layer: crate::LayerRef,
        owner: LinkOwner,
        aspect: bool,
    ) -> Result<MapLinkId> {
        self.check_device_and_pool()?;
        if !self.map_charts.contains_key(&map.0) {
            return Err(FiggyError::UnknownChart { id: map.0 });
        }
        let state = self
            .chart_states
            .get(&chart)
            .ok_or(FiggyError::UnknownChart { id: chart })?;
        let plot = plot_of(layer)?;
        axes(&state.config, layer)?;
        let taken = self
            .map_links
            .iter()
            .any(|link| link.chart == chart && plot_of(link.layer).ok().flatten() == plot);
        if taken {
            return Err(refused(MapLinkError::Taken));
        }
        self.map_links
            .try_reserve(1)
            .map_err(|error| FiggyError::StateAllocationFailed {
                resource: "map link",
                reason: error.to_string(),
            })?;
        let id = MapLinkId(self.issue_chart_id()?);
        self.map_links.push(MapLink {
            id,
            map: map.0,
            chart,
            layer,
            owner,
            aspect,
            seen: None,
        });
        let index = self.map_links.len() - 1;
        if let Err(error) = self.sync_map_link(index) {
            self.map_links.pop();
            return Err(error);
        }
        Ok(id)
    }

    /// Removes link `link`. Both sides keep the view they have.
    pub fn unlink_map(&mut self, link: MapLinkId) -> Result<()> {
        let result = match self.map_links.iter().position(|l| l.id == link) {
            Some(index) => {
                let link = self.map_links.remove(index);
                if let Some(entry) = self.map_charts.get_mut(&link.map)
                    && !self
                        .map_links
                        .iter()
                        .any(|l| l.map == link.map && !l.aspect)
                {
                    entry.stretch = 1.0;
                }
                Ok(())
            }
            None => Err(refused(MapLinkError::Unknown)),
        };
        self.reported(result)
    }

    /// The charts linked to map `map`, in link order.
    pub(super) fn linked_charts(&self, map: ChartId) -> impl Iterator<Item = ChartId> + '_ {
        self.map_links
            .iter()
            .filter(move |link| link.map == map)
            .map(|link| link.chart)
    }

    /// Drops the links of a removed chart or map.
    pub(super) fn forget_map_links(&mut self, side: Side) {
        self.map_links.retain(|link| !link.touches(side));
    }

    /// Syncs every link of `side` (#699 phase 4). Cheap when neither side
    /// moved: two revision compares per link.
    pub(super) fn sync_map_links(&mut self, side: Side) -> Result<()> {
        for index in 0..self.map_links.len() {
            if self.map_links[index].touches(side) {
                self.sync_map_link(index)?;
            }
        }
        Ok(())
    }

    fn revisions(&self, link: &MapLink) -> Result<(RenderRevision, RenderRevision)> {
        let map = self
            .map_charts
            .get(&link.map)
            .ok_or(FiggyError::UnknownChart { id: link.map })?;
        let chart = self
            .chart_states
            .get(&link.chart)
            .ok_or(FiggyError::UnknownChart { id: link.chart })?;
        Ok((map.revision, chart.revisions.config))
    }

    fn sync_map_link(&mut self, index: usize) -> Result<()> {
        let link = &self.map_links[index];
        let now = self.revisions(link)?;
        let source = match link.seen {
            None => link.owner,
            Some(seen) if seen == now => return Ok(()),
            Some((map, chart)) => match (map != now.0, chart != now.1) {
                (true, false) => LinkOwner::Map,
                (false, true) => LinkOwner::Chart,
                _ => link.owner,
            },
        };
        let (map, chart, layer, aspect) = (link.map, link.chart, link.layer, link.aspect);
        match source {
            LinkOwner::Map => self.map_to_chart(map, chart, layer)?,
            LinkOwner::Chart => self.chart_to_map(map, chart, layer, aspect)?,
        }
        let seen = self.revisions(&self.map_links[index])?;
        self.map_links[index].seen = Some(seen);
        Ok(())
    }

    /// The map's camera and data area set the chart's: the chart's data
    /// area is the map's, cut to the rows the world covers, and its ranges
    /// are the longitudes and latitudes at its edges.
    fn map_to_chart(&mut self, map: ChartId, chart: ChartId, layer: crate::LayerRef) -> Result<()> {
        let entry = self
            .map_charts
            .get(&map)
            .ok_or(FiggyError::UnknownChart { id: map })?;
        let state = self
            .chart_states
            .get(&chart)
            .ok_or(FiggyError::UnknownChart { id: chart })?;
        let plot = plot_of(layer)?;
        axes(&state.config, layer)?;
        let document = state.config.document_area();
        let area =
            crate::map::decorate::data_area(&entry.config, (document.width, document.height))
                .ok_or(refused(MapLinkError::DataArea))?;
        let view = Placement {
            camera: entry.config.camera,
            area,
            stretch: entry.stretch,
        };
        let [north, south] = view.world_rows();
        let x0 = f64::from(area.x).round();
        let x1 = (f64::from(area.x) + f64::from(area.width)).round();
        let y0 = f64::from(area.y).max(north).round();
        let y1 = (f64::from(area.y) + f64::from(area.height))
            .min(south)
            .round();
        if !(x1 > x0 && y1 > y0 && x0 >= 0.0 && y0 >= 0.0 && x1 <= f64::from(u32::MAX)) {
            return Err(refused(MapLinkError::DataArea));
        }
        let target = crate::layout::Rect {
            x: document.x + x0 as u32,
            y: document.y + y0 as u32,
            width: (x1 - x0) as u32,
            height: (y1 - y0) as u32,
        };
        let mut config = state.config.clone();
        let plotted = plot_config_mut(&mut config, plot).ok_or(refused(MapLinkError::Layer))?;
        if plotted.data_area().map(|area| area.0) != Ok(target) {
            plotted
                .fit_to_data_area(DataArea(target), FitStrategy::PreserveTitles)
                .map_err(|_| refused(MapLinkError::DataArea))?;
        }
        let (x, y) = axes_mut(&mut config, layer).ok_or(refused(MapLinkError::Layer))?;
        x.min = view.lon_at(x0);
        x.max = view.lon_at(x1);
        y.min = view.lat_at(y1);
        y.max = view.lat_at(y0);
        if config != state.config {
            self.set_chart_config_unreported(chart, config)?;
        }
        Ok(())
    }

    /// The chart's ranges and data area set the map's camera and data
    /// area; with `aspect` the chart's y range first takes the map's one
    /// scale, otherwise the map takes the chart's stretch.
    fn chart_to_map(
        &mut self,
        map: ChartId,
        chart: ChartId,
        layer: crate::LayerRef,
        aspect: bool,
    ) -> Result<()> {
        let state = self
            .chart_states
            .get(&chart)
            .ok_or(FiggyError::UnknownChart { id: chart })?;
        let plot = plot_of(layer)?;
        let (x, y) = axes(&state.config, layer)?;
        let (x, mut y) = ([x.min, x.max], [y.min, y.max]);
        let area = plot_area(&state.config, plot)?;
        if aspect {
            let conformal =
                placement::conformal_y(f64::from(area.width), f64::from(area.height), x, y);
            if conformal != y {
                let mut config = state.config.clone();
                let (_, axis) = axes_mut(&mut config, layer).ok_or(refused(MapLinkError::Layer))?;
                axis.min = conformal[0];
                axis.max = conformal[1];
                self.set_chart_config_unreported(chart, config)?;
                y = conformal;
            }
        }
        let max_zoom = f64::from(model::map::tile::MAX_LEVEL);
        let (camera, stretch) =
            placement::view_of(area, x, y, max_zoom).ok_or(refused(MapLinkError::View))?;
        let stretch = if aspect { 1.0 } else { stretch };
        let entry = self
            .map_charts
            .get_mut(&map)
            .ok_or(FiggyError::UnknownChart { id: map })?;
        let mut config: MapConfig = entry.config.clone();
        config.camera = camera;
        config.decorations.data_area = Some(area);
        if config != entry.config {
            config
                .validate()
                .map_err(|error| FiggyError::Map(MapError::Invalid(error)))?;
            entry.replace(config)?;
        }
        entry.stretch = stretch;
        Ok(())
    }
}
