//! The page's bio chart calls (#946): one per builder of
//! `figgy_renderer::bio`. Each takes the chart's id and the builder's
//! options as an object (the builder's fields in snake_case, columns by
//! their registered ids), builds the chart at its size from the page's
//! columns and installs it as the chart's config and series in one step.
//! The builders compute no data: the host registers what is drawn
//! (p values, densities, survival steps, ...). A column that is not
//! registered rejects with `UnknownColumn`, a streamed one with
//! `StreamedBioChart`; the chart is then left as it was.

use super::*;

#[wasm_bindgen]
impl FiggyPage {
    /// Volcano plot: fold change against -log10 p, classes coloured, thresholds dashed.
    ///
    /// JS: `page.setVolcano("a", options);`
    #[wasm_bindgen(js_name = setVolcano)]
    pub fn set_volcano(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyBioVolcano")] options: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .set_bio_chart(&options, renderer::bio::Volcano::build)
    }

    /// MA plot: fold change against mean expression.
    ///
    /// JS: `page.setMaPlot("a", options);`
    #[wasm_bindgen(js_name = setMaPlot)]
    pub fn set_ma_plot(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyBioMaPlot")] options: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .set_bio_chart(&options, renderer::bio::MaPlot::build)
    }

    /// Manhattan plot over a genomic axis, segments in alternating colours, significance lines.
    ///
    /// JS: `page.setManhattan("a", options);`
    #[cfg(feature = "genomic")]
    #[wasm_bindgen(js_name = setManhattan)]
    pub fn set_manhattan(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyBioManhattan")] options: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .set_bio_chart(&options, renderer::bio::Manhattan::build)
    }

    /// QQ plot of observed against expected -log10 p, with the y = x line.
    ///
    /// JS: `page.setQqPlot("a", options);`
    #[wasm_bindgen(js_name = setQqPlot)]
    pub fn set_qq_plot(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyBioQqPlot")] options: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .set_bio_chart(&options, renderer::bio::QqPlot::build)
    }

    /// Predicted aligned error matrix with its colour bar.
    ///
    /// JS: `page.setPaeMatrix("a", options);`
    #[cfg(feature = "field")]
    #[wasm_bindgen(js_name = setPaeMatrix)]
    pub fn set_pae_matrix(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyBioPaeMatrix")] options: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .set_bio_chart(&options, renderer::bio::PaeMatrix::build)
    }

    /// Predicted structure as a cartoon coloured by pLDDT bands.
    ///
    /// JS: `page.setPlddtStructure("a", options);`
    #[cfg(feature = "molecule")]
    #[wasm_bindgen(js_name = setPlddtStructure)]
    pub fn set_plddt_structure(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyBioPlddtStructure")] options: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .set_bio_chart(&options, renderer::bio::PlddtStructure::build)
    }

    /// Kaplan-Meier curves with censoring marks and a number-at-risk table.
    ///
    /// JS: `page.setKaplanMeier("a", options);`
    #[wasm_bindgen(js_name = setKaplanMeier)]
    pub fn set_kaplan_meier(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyBioKaplanMeier")] options: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .set_bio_chart(&options, renderer::bio::KaplanMeier::build)
    }

    /// Forest plot: estimates with intervals per row, pooled diamond, table.
    ///
    /// JS: `page.setForestPlot("a", options);`
    #[cfg(feature = "bar")]
    #[wasm_bindgen(js_name = setForestPlot)]
    pub fn set_forest_plot(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyBioForestPlot")] options: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .set_bio_chart(&options, renderer::bio::ForestPlot::build)
    }

    /// Swimmer plot: time on treatment per patient with response and events.
    ///
    /// JS: `page.setSwimmerPlot("a", options);`
    #[cfg(feature = "bar")]
    #[wasm_bindgen(js_name = setSwimmerPlot)]
    pub fn set_swimmer_plot(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyBioSwimmerPlot")] options: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .set_bio_chart(&options, renderer::bio::SwimmerPlot::build)
    }

    /// Spider plot: change from baseline per patient over time.
    ///
    /// JS: `page.setSpiderPlot("a", options);`
    #[wasm_bindgen(js_name = setSpiderPlot)]
    pub fn set_spider_plot(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyBioSpiderPlot")] options: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .set_bio_chart(&options, renderer::bio::SpiderPlot::build)
    }

    /// Embedding scatter (UMAP, t-SNE) by cluster or by a value.
    ///
    /// JS: `page.setEmbedding("a", options);`
    #[wasm_bindgen(js_name = setEmbedding)]
    pub fn set_embedding(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyBioEmbedding")] options: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .set_bio_chart(&options, renderer::bio::Embedding::build)
    }

    /// Ridgeline plot of densities the host computed, one ridge per group.
    ///
    /// JS: `page.setRidgelinePlot("a", options);`
    #[wasm_bindgen(js_name = setRidgelinePlot)]
    pub fn set_ridgeline_plot(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyBioRidgelinePlot")] options: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .set_bio_chart(&options, renderer::bio::RidgelinePlot::build)
    }

    /// PCA biplot: scores per group and loading arrows.
    ///
    /// JS: `page.setBiplot("a", options);`
    #[wasm_bindgen(js_name = setBiplot)]
    pub fn set_biplot(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyBioBiplot")] options: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .set_bio_chart(&options, renderer::bio::Biplot::build)
    }

    /// Mutation lollipop over a protein with a domain track.
    ///
    /// JS: `page.setMutationLollipop("a", options);`
    #[wasm_bindgen(js_name = setMutationLollipop)]
    pub fn set_mutation_lollipop(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyBioMutationLollipop")] options: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .set_bio_chart(&options, renderer::bio::MutationLollipop::build)
    }

    /// MS/MS spectrum, mirrored against a library spectrum.
    ///
    /// JS: `page.setMirrorSpectrum("a", options);`
    #[wasm_bindgen(js_name = setMirrorSpectrum)]
    pub fn set_mirror_spectrum(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyBioMirrorSpectrum")] options: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .set_bio_chart(&options, renderer::bio::MirrorSpectrum::build)
    }

    /// SBS96 mutational spectrum: 96 trinucleotide contexts in six classes.
    ///
    /// JS: `page.setSbs96("a", options);`
    #[cfg(feature = "bar")]
    #[wasm_bindgen(js_name = setSbs96)]
    pub fn set_sbs96(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyBioSbs96")] options: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .set_bio_chart(&options, renderer::bio::Sbs96::build)
    }

    /// Sequence logo: stacked letters per position.
    ///
    /// JS: `page.setSequenceLogo("a", options);`
    #[cfg(all(feature = "bar", feature = "sequence"))]
    #[wasm_bindgen(js_name = setSequenceLogo)]
    pub fn set_sequence_logo(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyBioSequenceLogo")] options: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .set_bio_chart(&options, renderer::bio::SequenceLogo::build)
    }

    /// Oncoprint: an alteration glyph per gene and sample, the host's sorts as category orders, count bars beside.
    ///
    /// JS: `page.setOncoprint("a", options);`
    #[cfg(all(feature = "tile_matrix", feature = "tracks"))]
    #[wasm_bindgen(js_name = setOncoprint)]
    pub fn set_oncoprint(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyBioOncoprint")] options: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .set_bio_chart(&options, renderer::bio::Oncoprint::build)
    }

    /// UpSet plot: intersection sizes over the set membership matrix, set sizes beside it.
    ///
    /// JS: `page.setUpSet("a", options);`
    #[cfg(all(feature = "tile_matrix", feature = "tracks"))]
    #[wasm_bindgen(js_name = setUpSet)]
    pub fn set_up_set(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyBioUpSet")] options: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .set_bio_chart(&options, renderer::bio::UpSet::build)
    }

    /// Dot plot: a dot per gene and cell group, sized by fraction and coloured by mean.
    ///
    /// JS: `page.setDotPlot("a", options);`
    #[cfg(all(feature = "tile_matrix", feature = "tracks"))]
    #[wasm_bindgen(js_name = setDotPlot)]
    pub fn set_dot_plot(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyBioDotPlot")] options: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .set_bio_chart(&options, renderer::bio::DotPlot::build)
    }

    /// Clustered heat map: a dense value matrix ordered by the host's trees, dendrograms and strips docked to it.
    ///
    /// JS: `page.setClusteredHeatmap("a", options);`
    #[cfg(all(feature = "tile_matrix", feature = "tracks", feature = "hierarchy"))]
    #[wasm_bindgen(js_name = setClusteredHeatmap)]
    pub fn set_clustered_heatmap(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyBioClusteredHeatmap")] options: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .set_bio_chart(&options, renderer::bio::ClusteredHeatmap::build)
    }

    /// Multiple sequence alignment: residues coloured with their letters, gaps empty, conservation over it.
    ///
    /// JS: `page.setMsa("a", options);`
    #[cfg(all(feature = "tile_matrix", feature = "tracks"))]
    #[wasm_bindgen(js_name = setMsa)]
    pub fn set_msa(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyBioMsa")] options: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .set_bio_chart(&options, renderer::bio::Msa::build)
    }

    /// Genome browser tracks over one window of a genomic axis: gene models over coverage; with junctions and the genes below, a sashimi plot.
    ///
    /// JS: `page.setGenomeTracks("a", options);`
    #[cfg(all(feature = "genomic", feature = "ribbon"))]
    #[wasm_bindgen(js_name = setGenomeTracks)]
    pub fn set_genome_tracks(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyBioGenomeTracks")] options: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .set_bio_chart(&options, renderer::bio::GenomeTracks::build)
    }

    /// A karyotype: the host's band polygons by stain, chromosome outlines and calls beside them.
    ///
    /// JS: `page.setKaryotype("a", options);`
    #[cfg(feature = "polygon")]
    #[wasm_bindgen(js_name = setKaryotype)]
    pub fn set_karyotype(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyBioKaryotype")] options: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .set_bio_chart(&options, renderer::bio::Karyotype::build)
    }

    /// Genomes stacked as the rows of one genomic axis, syntenic blocks as ribbons between them.
    ///
    /// JS: `page.setLinearSynteny("a", options);`
    #[cfg(all(feature = "genomic", feature = "ribbon"))]
    #[wasm_bindgen(js_name = setLinearSynteny)]
    pub fn set_linear_synteny(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyBioLinearSynteny")] options: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .set_bio_chart(&options, renderer::bio::LinearSynteny::build)
    }

    /// A whole-genome dot plot: block anchors on two genomic axes.
    ///
    /// JS: `page.setGenomeDotPlot("a", options);`
    #[cfg(all(feature = "genomic", feature = "ribbon"))]
    #[wasm_bindgen(js_name = setGenomeDotPlot)]
    pub fn set_genome_dot_plot(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyBioGenomeDotPlot")] options: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .set_bio_chart(&options, renderer::bio::GenomeDotPlot::build)
    }

    /// A Circos plot: an ideogram round a circle, data rings inside it and links through the middle.
    ///
    /// JS: `page.setCircos("a", options);`
    #[cfg(all(feature = "genomic", feature = "ribbon", feature = "tracks"))]
    #[wasm_bindgen(js_name = setCircos)]
    pub fn set_circos(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyBioCircos")] options: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .set_bio_chart(&options, renderer::bio::Circos::build)
    }

    /// A Hi-C contact map, square or turned 45 degrees.
    ///
    /// JS: `page.setHicMap("a", options);`
    #[cfg(feature = "field")]
    #[wasm_bindgen(js_name = setHicMap)]
    pub fn set_hic_map(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyBioHicMap")] options: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .set_bio_chart(&options, renderer::bio::HicMap::build)
    }

    /// A multichannel fluorescence image: each channel's photon counts added in its own colour.
    ///
    /// JS: `page.setFluorescenceImage("a", options);`
    #[cfg(feature = "field")]
    #[wasm_bindgen(js_name = setFluorescenceImage)]
    pub fn set_fluorescence_image(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyBioFluorescenceImage")] options: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .set_bio_chart(&options, renderer::bio::FluorescenceImage::build)
    }

    /// A spatial omics section: a tissue image, cell outlines coloured by cluster and transcripts as points.
    ///
    /// JS: `page.setSpatialOmics("a", options);`
    #[cfg(all(feature = "field", feature = "polygon"))]
    #[wasm_bindgen(js_name = setSpatialOmics)]
    pub fn set_spatial_omics(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyBioSpatialOmics")] options: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .set_bio_chart(&options, renderer::bio::SpatialOmics::build)
    }

    /// A single-cell trajectory: cells coloured by pseudotime, the host's curves, arrows and named nodes.
    ///
    /// JS: `page.setTrajectory("a", options);`
    #[cfg(feature = "field")]
    #[wasm_bindgen(js_name = setTrajectory)]
    pub fn set_trajectory(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyBioTrajectory")] options: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .set_bio_chart(&options, renderer::bio::Trajectory::build)
    }

    /// Gene trends along pseudotime: each gene's smoothed curve over its cells, branch points marked.
    ///
    /// JS: `page.setPseudotimeTrends("a", options);`
    #[cfg(feature = "field")]
    #[wasm_bindgen(js_name = setPseudotimeTrends)]
    pub fn set_pseudotime_trends(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyBioPseudotimeTrends")] options: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .set_bio_chart(&options, renderer::bio::PseudotimeTrends::build)
    }

    /// A phylogeny, rectangular or circular, with a class strip and bars beside the tips.
    ///
    /// JS: `page.setPhylogeny("a", options);`
    #[cfg(all(feature = "hierarchy", feature = "tile_matrix", feature = "tracks"))]
    #[wasm_bindgen(js_name = setPhylogeny)]
    pub fn set_phylogeny(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyBioPhylogeny")] options: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .set_bio_chart(&options, renderer::bio::Phylogeny::build)
    }

    /// A pathway or interaction network: nodes coloured by fold change, edges grouped by kind.
    ///
    /// JS: `page.setPathwayNetwork("a", options);`
    #[cfg(feature = "network")]
    #[wasm_bindgen(js_name = setPathwayNetwork)]
    pub fn set_pathway_network(
        &mut self,
        chart: &str,
        #[wasm_bindgen(unchecked_param_type = "FiggyBioPathwayNetwork")] options: JsValue,
    ) -> Result<(), JsValue> {
        self.chart(chart)?
            .set_bio_chart(&options, renderer::bio::PathwayNetwork::build)
    }
}
