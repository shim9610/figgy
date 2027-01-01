# figgy

[![Rust packages](https://github.com/shim9610/figgy/actions/workflows/ci.yml/badge.svg)](https://github.com/shim9610/figgy/actions/workflows/ci.yml)

**Charts in Rust, rendered with wgpu.** Draw scientific plots, style small-data charts,
export PNGs, or embed interactive charts in your own application.

**[Try it in your browser → figgyplot.com](https://figgyplot.com/)**

[Quick start](#quick-start) · [Examples](#run-the-examples) · [Documentation](#documentation) · [한국어](README.ko.md)

## Gallery

Charts are grouped by kind. **Click a thumbnail** to open its category page
with the large image, a short description and the command that draws it;
**click the large image** to open the example code. All data is synthetic
except the energy-level diagram (the bundled NIST ASD exports for He I); the
images are actual native renderer output. GIFs show exported animation frames.

### [Lines, areas and stems](crates/renderer/gallery/lines.md)

<table>
<tr>
<td align="center" width="20%"><a href="crates/renderer/gallery/lines.md#sine-curve"><img src="crates/renderer/assets/thumbs/gallery-line.png" alt="Sine curve" width="160"></a><br><sub>Sine curve</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/lines.md#error-bars"><img src="crates/renderer/assets/thumbs/gallery-errorbars.png" alt="Response curves with error bars" width="160"></a><br><sub>Error bars</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/lines.md#forecast-bands"><img src="crates/renderer/assets/thumbs/gallery-forecast.png" alt="Forecast bands" width="160"></a><br><sub>Forecast bands</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/lines.md#step-schedule"><img src="crates/renderer/assets/thumbs/gallery-thermostat.png" alt="Step schedule" width="160"></a><br><sub>Step schedule</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/lines.md#stem-plot"><img src="crates/renderer/assets/thumbs/gallery-stem.png" alt="Stem plot of a filter impulse response" width="160"></a><br><sub>Stem plot</sub></td>
</tr>
<tr>
<td align="center" width="20%"><a href="crates/renderer/gallery/lines.md#lollipop-chart"><img src="crates/renderer/assets/thumbs/gallery-lollipop.png" alt="Ranked lollipop chart" width="160"></a><br><sub>Lollipop chart</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/lines.md#travelling-waves"><img src="crates/renderer/assets/thumbs/gallery-wave.gif" alt="Travelling waves" width="160"></a><br><sub>Travelling waves</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/lines.md#animated-orbit"><img src="crates/renderer/assets/thumbs/gallery-orbit.gif" alt="Lissajous orbit" width="160"></a><br><sub>Animated orbit</sub></td>
</tr>
</table>

### [Bars and distributions](crates/renderer/gallery/distributions.md)

<table>
<tr>
<td align="center" width="20%"><a href="crates/renderer/gallery/distributions.md#grouped-bars"><img src="crates/renderer/assets/thumbs/gallery-categorical.png" alt="Grouped bars" width="160"></a><br><sub>Grouped bars</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/distributions.md#histogram"><img src="crates/renderer/assets/thumbs/gallery-histogram.png" alt="Vertical histogram" width="160"></a><br><sub>Histogram</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/distributions.md#horizontal-histogram"><img src="crates/renderer/assets/thumbs/gallery-histogram-horizontal.png" alt="Horizontal histogram" width="160"></a><br><sub>Horizontal histogram</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/distributions.md#box-plot"><img src="crates/renderer/assets/thumbs/gallery-boxplot.png" alt="Box plot" width="160"></a><br><sub>Box plot</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/distributions.md#split-violins"><img src="crates/renderer/assets/thumbs/gallery-violin.png" alt="Split violins of reaction times" width="160"></a><br><sub>Split violins</sub></td>
</tr>
<tr>
<td align="center" width="20%"><a href="crates/renderer/gallery/distributions.md#raincloud-plot"><img src="crates/renderer/assets/thumbs/gallery-raincloud.png" alt="Raincloud plot of commute times" width="160"></a><br><sub>Raincloud plot</sub></td>
</tr>
</table>

### [Ranges and timelines](crates/renderer/gallery/ranges.md)

<table>
<tr>
<td align="center" width="20%"><a href="crates/renderer/gallery/ranges.md#waterfall"><img src="crates/renderer/assets/thumbs/gallery-waterfall.png" alt="Profit bridge waterfall" width="160"></a><br><sub>Waterfall</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/ranges.md#candlesticks"><img src="crates/renderer/assets/thumbs/gallery-candlestick.png" alt="Candlestick chart with a moving average" width="160"></a><br><sub>Candlesticks</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/ranges.md#gantt-chart"><img src="crates/renderer/assets/thumbs/gallery-gantt.png" alt="Gantt chart of a release plan" width="160"></a><br><sub>Gantt chart</sub></td>
</tr>
</table>

### [Fields and maps](crates/renderer/gallery/fields.md)

<table>
<tr>
<td align="center" width="20%"><a href="crates/renderer/gallery/fields.md#heatmap-with-contours"><img src="crates/renderer/assets/thumbs/gallery-contours.png" alt="Heatmap with labelled contours" width="160"></a><br><sub>Heatmap with contours</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/fields.md#hexbin"><img src="crates/renderer/assets/thumbs/gallery-hexbin.png" alt="Hexbin of taxi pickups" width="160"></a><br><sub>Hexbin</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/fields.md#colour-image"><img src="crates/renderer/assets/thumbs/gallery-imshow.png" alt="Planetary nebula as an RGB image" width="160"></a><br><sub>Colour image</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/fields.md#triangle-mesh"><img src="crates/renderer/assets/thumbs/gallery-trimesh.png" alt="Stress around a hole on a triangle mesh" width="160"></a><br><sub>Triangle mesh</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/fields.md#wind-field"><img src="crates/renderer/assets/thumbs/gallery-wind.png" alt="Wind field over a heatmap" width="160"></a><br><sub>Wind field</sub></td>
</tr>
<tr>
<td align="center" width="20%"><a href="crates/renderer/gallery/fields.md#surface-currents"><img src="crates/renderer/assets/thumbs/gallery-currents.png" alt="Surface currents" width="160"></a><br><sub>Surface currents</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/fields.md#colour-mapped-points"><img src="crates/renderer/assets/thumbs/gallery-colormap.png" alt="Colour-mapped particles" width="160"></a><br><sub>Colour-mapped points</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/fields.md#bubble-chart"><img src="crates/renderer/assets/thumbs/gallery-bubbles.png" alt="Bubble chart" width="160"></a><br><sub>Bubble chart</sub></td>
</tr>
</table>

### [3D](crates/renderer/gallery/3d.md)

<table>
<tr>
<td align="center" width="20%"><a href="crates/renderer/gallery/3d.md#3d-surface"><img src="crates/renderer/assets/thumbs/gallery-surface.png" alt="3D terrain surface with a trail" width="160"></a><br><sub>3D surface</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/3d.md#3d-triangle-surface"><img src="crates/renderer/assets/thumbs/gallery-trisurf.png" alt="Drum vibration mode as a 3D triangle surface" width="160"></a><br><sub>3D triangle surface</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/3d.md#3d-vector-field"><img src="crates/renderer/assets/thumbs/gallery-quiver3d.png" alt="3D vector field of a vortex" width="160"></a><br><sub>3D vector field</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/3d.md#molecule"><img src="crates/renderer/assets/thumbs/gallery-molecule.png" alt="B-DNA as ball-and-stick" width="160"></a><br><sub>Molecule</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/3d.md#cartoon"><img src="crates/renderer/assets/thumbs/gallery-cartoon.png" alt="U1A–RNA complex 1URN as a cartoon" width="160"></a><br><sub>Cartoon</sub></td>
</tr>
</table>

### [Polar and radial](crates/renderer/gallery/polar.md)

<table>
<tr>
<td align="center" width="20%"><a href="crates/renderer/gallery/polar.md#polar-plot"><img src="crates/renderer/assets/thumbs/gallery-polar.png" alt="Antenna pattern in polar coordinates" width="160"></a><br><sub>Polar plot</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/polar.md#compass-rose"><img src="crates/renderer/assets/thumbs/gallery-polar-compass.png" alt="Compass rose" width="160"></a><br><sub>Compass rose</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/polar.md#polar-heatmap"><img src="crates/renderer/assets/thumbs/gallery-polar-heatmap.png" alt="Directional wave spectrum on polar axes" width="160"></a><br><sub>Polar heatmap</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/polar.md#wind-rose"><img src="crates/renderer/assets/thumbs/gallery-rose.png" alt="Wind rose" width="160"></a><br><sub>Wind rose</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/polar.md#radar-chart"><img src="crates/renderer/assets/thumbs/gallery-radar.png" alt="Radar chart" width="160"></a><br><sub>Radar chart</sub></td>
</tr>
<tr>
<td align="center" width="20%"><a href="crates/renderer/gallery/polar.md#radar-with-value-labels"><img src="crates/renderer/assets/thumbs/gallery-radar-circle.png" alt="Radar chart with value labels" width="160"></a><br><sub>Radar with value labels</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/polar.md#donut"><img src="crates/renderer/assets/thumbs/gallery-donut.png" alt="Ceramic donut" width="160"></a><br><sub>Donut</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/polar.md#sunburst"><img src="crates/renderer/assets/thumbs/gallery-sunburst.png" alt="Sunburst of electricity generation" width="160"></a><br><sub>Sunburst</sub></td>
</tr>
</table>

### [Science diagrams](crates/renderer/gallery/science.md)

<table>
<tr>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#energy-levels"><img src="crates/renderer/assets/thumbs/gallery-grotrian.png" alt="Grotrian diagram of He I" width="160"></a><br><sub>Energy levels</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#feynman-diagrams"><img src="crates/renderer/assets/thumbs/gallery-feynman.png" alt="Six Feynman diagrams" width="160"></a><br><sub>Feynman diagrams</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#ternary-plot"><img src="crates/renderer/assets/thumbs/gallery-ternary.png" alt="Soil texture triangle with three cores" width="160"></a><br><sub>Ternary plot</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#probability-paper"><img src="crates/renderer/assets/thumbs/gallery-probability.png" alt="Probability paper" width="160"></a><br><sub>Probability paper</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#parallel-coordinates"><img src="crates/renderer/assets/thumbs/gallery-parallel.png" alt="Parallel coordinates of a hyperparameter sweep" width="160"></a><br><sub>Parallel coordinates</sub></td>
</tr>
<tr>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#manhattan-plot"><img src="crates/renderer/assets/thumbs/gallery-manhattan.png" alt="Manhattan plot of a genome-wide association study" width="160"></a><br><sub>Manhattan plot</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#qq-plot"><img src="crates/renderer/assets/thumbs/gallery-qq.png" alt="QQ plot of the association p-values" width="160"></a><br><sub>QQ plot</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#genome-browser-tracks"><img src="crates/renderer/assets/thumbs/gallery-genome-tracks.png" alt="Gene models over RNA-seq coverage in a 400 kb window of chromosome 7" width="160"></a><br><sub>Genome browser tracks</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#volcano-plot"><img src="crates/renderer/assets/thumbs/gallery-volcano.png" alt="Volcano plot of a differential expression study" width="160"></a><br><sub>Volcano plot</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#ma-plot"><img src="crates/renderer/assets/thumbs/gallery-ma.png" alt="MA plot of the same study" width="160"></a><br><sub>MA plot</sub></td>
</tr>
<tr>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#single-cell-embedding-by-cluster"><img src="crates/renderer/assets/thumbs/gallery-umap-clusters.png" alt="One million cells of a single-cell embedding coloured by cluster" width="160"></a><br><sub>Single-cell clusters</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#single-cell-embedding-by-expression"><img src="crates/renderer/assets/thumbs/gallery-umap-expression.png" alt="The same cells coloured by one gene's expression" width="160"></a><br><sub>Single-cell expression</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#oncoprint"><img src="crates/renderer/assets/thumbs/gallery-oncoprint.png" alt="Oncoprint of alterations in 12 genes across 48 tumours" width="160"></a><br><sub>Oncoprint</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#upset-plot"><img src="crates/renderer/assets/thumbs/gallery-upset.png" alt="UpSet plot of four gene lists" width="160"></a><br><sub>UpSet plot</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#single-cell-dot-plot"><img src="crates/renderer/assets/thumbs/gallery-dotplot.png" alt="Dot plot of marker genes by cell type" width="160"></a><br><sub>Single-cell dot plot</sub></td>
</tr>
<tr>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#circular-synteny-plot"><img src="crates/renderer/assets/thumbs/gallery-synteny-circos.png" alt="Circular synteny plot of two genomes" width="160"></a><br><sub>Circular synteny</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#genome-dot-plot"><img src="crates/renderer/assets/thumbs/gallery-genome-dot-plot.png" alt="Whole-genome dot plot of genome A against genome B" width="160"></a><br><sub>Genome dot plot</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#sashimi-plot"><img src="crates/renderer/assets/thumbs/gallery-sashimi.png" alt="Sashimi plot of a gene in two conditions" width="160"></a><br><sub>Sashimi plot</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#sankey-diagram"><img src="crates/renderer/assets/thumbs/gallery-sankey.png" alt="Sankey diagram of haematopoietic differentiation" width="160"></a><br><sub>Sankey diagram</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#chord-diagram"><img src="crates/renderer/assets/thumbs/gallery-chord.png" alt="Chord diagram of ligand-receptor interactions between cell types" width="160"></a><br><sub>Chord diagram</sub></td>
</tr>
<tr>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#linear-synteny-plot"><img src="crates/renderer/assets/thumbs/gallery-linear-synteny.png" alt="Three genomes stacked as rows with syntenic blocks between them" width="160"></a><br><sub>Linear synteny</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#sashimi-plot-with-compressed-introns"><img src="crates/renderer/assets/thumbs/gallery-sashimi-compressed.png" alt="Sashimi plot of a gene with its introns compressed" width="160"></a><br><sub>Compressed sashimi</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#ridgeline-plot"><img src="crates/renderer/assets/thumbs/gallery-ridgeline.png" alt="Ridgeline plot of one gene's expression across eight cell types" width="160"></a><br><sub>Ridgeline plot</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#pca-biplot"><img src="crates/renderer/assets/thumbs/gallery-biplot.png" alt="PCA biplot of 150 samples with gene loadings" width="160"></a><br><sub>PCA biplot</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#swimmer-plot"><img src="crates/renderer/assets/thumbs/gallery-swimmer.png" alt="Swimmer plot of 28 patients' time on treatment" width="160"></a><br><sub>Swimmer plot</sub></td>
</tr>
<tr>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#spider-plot"><img src="crates/renderer/assets/thumbs/gallery-spider.png" alt="Spider plot of the same patients' change in target lesions" width="160"></a><br><sub>Spider plot</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#phylogeny-with-annotation-tracks"><img src="crates/renderer/assets/thumbs/gallery-phylo-tracks.png" alt="Dated phylogeny of 48 genomes with region and mutation tracks" width="160"></a><br><sub>Phylogeny with tracks</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#circular-phylogeny"><img src="crates/renderer/assets/thumbs/gallery-phylo-circular.png" alt="The same tree drawn as a circular tree" width="160"></a><br><sub>Circular phylogeny</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#clustered-heatmap"><img src="crates/renderer/assets/thumbs/gallery-clustered-heatmap.png" alt="Clustered heatmap of 30 genes in 16 samples with dendrograms and sample strips" width="160"></a><br><sub>Clustered heatmap</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#sbs96-mutational-spectrum"><img src="crates/renderer/assets/thumbs/gallery-sbs96.png" alt="SBS96 mutational spectrum of one tumour" width="160"></a><br><sub>SBS96 spectrum</sub></td>
</tr>
<tr>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#multiple-sequence-alignment"><img src="crates/renderer/assets/thumbs/gallery-msa.png" alt="Multiple sequence alignment of 24 protein sequences coloured by residue with a conservation track" width="160"></a><br><sub>Sequence alignment</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#kaplan-meier-survival"><img src="crates/renderer/assets/thumbs/gallery-kaplan-meier.png" alt="Kaplan-Meier survival of two trial arms with a number-at-risk table" width="160"></a><br><sub>Kaplan-Meier survival</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#forest-plot"><img src="crates/renderer/assets/thumbs/gallery-forest.png" alt="Forest plot of nine studies' hazard ratios with estimate and weight columns" width="160"></a><br><sub>Forest plot</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#sequence-logo"><img src="crates/renderer/assets/thumbs/gallery-sequence-logo.png" alt="Sequence logo of a 16-position transcription factor binding motif" width="160"></a><br><sub>Sequence logo</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#mutation-lollipop-plot"><img src="crates/renderer/assets/thumbs/gallery-mutation-lollipop.png" alt="Mutation lollipop plot of a protein with its domains" width="160"></a><br><sub>Mutation lollipop</sub></td>
</tr>
<tr>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#annotated-msms-spectrum"><img src="crates/renderer/assets/thumbs/gallery-msms.png" alt="Annotated MS/MS spectrum over a mirrored library spectrum" width="160"></a><br><sub>MS/MS spectrum</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#single-cell-trajectory"><img src="crates/renderer/assets/thumbs/gallery-trajectory.png" alt="Cells of a branching differentiation coloured by pseudotime under the fitted trajectory" width="160"></a><br><sub>Cell trajectory</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#gene-trends-along-pseudotime"><img src="crates/renderer/assets/thumbs/gallery-pseudotime.png" alt="Three genes' expression against pseudotime with smoothed trends" width="160"></a><br><sub>Pseudotime trends</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#clonal-evolution-fish-plot"><img src="crates/renderer/assets/thumbs/gallery-fish.png" alt="A tumour's clones over 100 weeks as a fish plot, a resistant subclone taking over after therapy" width="160"></a><br><sub>Fish plot</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#clonal-evolution-muller-plot"><img src="crates/renderer/assets/thumbs/gallery-muller.png" alt="The same clones stacked from their parents' bottom edge as a Muller plot" width="160"></a><br><sub>Muller plot</sub></td>
</tr>
<tr>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#circos-plot"><img src="crates/renderer/assets/thumbs/gallery-circos.png" alt="Circos plot of a synthetic human genome: cytoband ideogram, copy-number, heatmap and coverage rings, and structural-variant links" width="160"></a><br><sub>Circos plot</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#spatial-omics-cells-by-type"><img src="crates/renderer/assets/thumbs/gallery-spatial-cells.png" alt="A synthetic tissue section with segmented cells coloured by cell type" width="160"></a><br><sub>Spatial omics cells</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#spatial-omics-transcripts"><img src="crates/renderer/assets/thumbs/gallery-spatial-transcripts.png" alt="Transcripts coloured by gene over the cell outlines" width="160"></a><br><sub>Spatial omics transcripts</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#karyotype-ideogram"><img src="crates/renderer/assets/thumbs/gallery-karyotype.png" alt="The 24 human chromosomes with their cytogenetic bands" width="160"></a><br><sub>Karyotype ideogram</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#multichannel-fluorescence-image"><img src="crates/renderer/assets/thumbs/gallery-fluorescence.png" alt="Cultured cells in three fluorescence channels" width="160"></a><br><sub>Fluorescence channels</sub></td>
</tr>
<tr>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#hi-c-contact-map"><img src="crates/renderer/assets/thumbs/gallery-hic.png" alt="Hi-C contact map of a 2 Mb region" width="160"></a><br><sub>Hi-C contact map</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#hi-c-contact-map-turned-45"><img src="crates/renderer/assets/thumbs/gallery-hic-triangle.png" alt="The same Hi-C matrix turned 45 degrees" width="160"></a><br><sub>Hi-C triangle</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#predicted-aligned-error-pae"><img src="crates/renderer/assets/thumbs/gallery-pae-matrix.png" alt="Predicted aligned error matrix of the U1A protein" width="160"></a><br><sub>PAE matrix</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#structure-coloured-by-plddt"><img src="crates/renderer/assets/thumbs/gallery-pae-structure.png" alt="The U1A protein as a cartoon coloured by pLDDT" width="160"></a><br><sub>pLDDT structure</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#pathway-network"><img src="crates/renderer/assets/thumbs/gallery-pathway.png" alt="EGFR signalling pathway coloured by fold change" width="160"></a><br><sub>Pathway network</sub></td>
</tr>
<tr>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#interactome"><img src="crates/renderer/assets/thumbs/gallery-interactome.png" alt="A synthetic interactome of 19,700 proteins and 283,000 interactions" width="160"></a><br><sub>Interactome</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#linked-selection-cell-embedding"><img src="crates/renderer/assets/thumbs/gallery-linked-embedding.png" alt="Cells in an embedding with one cluster selected" width="160"></a><br><sub>Linked selection</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/science.md#linked-selection-quality-metrics"><img src="crates/renderer/assets/thumbs/gallery-linked-qc.png" alt="The same cells as quality metrics, the selected cells highlighted" width="160"></a><br><sub>Linked highlight</sub></td>
</tr>
</table>

### [Layouts and annotations](crates/renderer/gallery/layouts.md)

<table>
<tr>
<td align="center" width="20%"><a href="crates/renderer/gallery/layouts.md#twin-axes"><img src="crates/renderer/assets/thumbs/gallery-twin-axes.png" alt="Twin Y axes" width="160"></a><br><sub>Twin axes</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/layouts.md#small-multiples"><img src="crates/renderer/assets/thumbs/gallery-subplots.png" alt="Small multiples" width="160"></a><br><sub>Small multiples</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/layouts.md#broken-axis"><img src="crates/renderer/assets/thumbs/gallery-broken-axes.png" alt="Gamma spectrum on a broken axis" width="160"></a><br><sub>Broken axis</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/layouts.md#shape-annotations"><img src="crates/renderer/assets/thumbs/gallery-shapes.png" alt="Flow cytometry gates as shape annotations" width="160"></a><br><sub>Shape annotations</sub></td>
</tr>
</table>

### [Styles and visual concepts](crates/renderer/gallery/styles.md)

<table>
<tr>
<td align="center" width="20%"><a href="crates/renderer/gallery/styles.md#precise-style"><img src="crates/renderer/assets/thumbs/style-growth-response-precise.png" alt="Precise style" width="160"></a><br><sub>Precise style</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/styles.md#sketch-style"><img src="crates/renderer/assets/thumbs/style-growth-response-sketch.png" alt="Sketch style" width="160"></a><br><sub>Sketch style</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/styles.md#milkyway-style"><img src="crates/renderer/assets/thumbs/style-growth-response-milkyway.png" alt="Milkyway style" width="160"></a><br><sub>Milkyway style</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/styles.md#constellation-style"><img src="crates/renderer/assets/thumbs/style-growth-response-constellation.png" alt="Constellation style" width="160"></a><br><sub>Constellation style</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/styles.md#dark-dashboard"><img src="crates/renderer/assets/thumbs/concept-observability.png" alt="Dark dashboard" width="160"></a><br><sub>Dark dashboard</sub></td>
</tr>
<tr>
<td align="center" width="20%"><a href="crates/renderer/gallery/styles.md#revenue-stacks"><img src="crates/renderer/assets/thumbs/concept-revenue.png" alt="Revenue stacks" width="160"></a><br><sub>Revenue stacks</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/styles.md#editorial-sketch"><img src="crates/renderer/assets/thumbs/concept-editorial.png" alt="Editorial sketch" width="160"></a><br><sub>Editorial sketch</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/styles.md#toon-pie"><img src="crates/renderer/assets/thumbs/concept-pop-art.png" alt="Toon pie" width="160"></a><br><sub>Toon pie</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/styles.md#pearl-donut"><img src="crates/renderer/assets/thumbs/concept-portfolio.png" alt="Pearl donut" width="160"></a><br><sub>Pearl donut</sub></td>
<td align="center" width="20%"><a href="crates/renderer/gallery/styles.md#terrain"><img src="crates/renderer/assets/thumbs/concept-terrain.png" alt="Terrain" width="160"></a><br><sub>Terrain</sub></td>
</tr>
</table>

[Six editable visual recipes](crates/renderer/GALLERY.md#visual-concepts) show how
palettes, axes, materials and labels restyle charts built with the same APIs.
The [example index](crates/renderer/examples/README.md#gallery-images) lists
every image with its function, and [the gallery notes](crates/renderer/GALLERY.md)
give the reproduction commands.

## Chart types

| Chart | Input | Guide |
|---|---|---|
| Lines and scatter | `f64` columns through `ColumnSource` | [Usage](crates/renderer/USAGE.md) · [Series schema](crates/renderer/CONFIG.md#data_config--declarative-series-schema-the-active-api) |
| Area fills and step lines | A line's `fill` (to a baseline or another series) and `interpolation` | [Area fill and step lines](crates/renderer/CONFIG.md#area-fill-and-step-lines) · [area_step.rs](crates/renderer/examples/area_step.rs) |
| Monotonic-x lines (large, evenly spaced signals) | Samples at `start + i × interval`, lent on every call through a `MonotonicSource` and not retained after the call; each pixel column draws its first, lowest, highest and last sample (`MonotonicLine` series in a chart from `Renderer::register_monotonic_chart`; `set_monotonic`, `append_monotonic`) | [Monotonic-x lines](crates/renderer/USAGE.md#monotonic-x-lines) · [MONOTONIC.md](crates/model/MONOTONIC.md) |
| Error bars | X, Y and error columns | [error_bars.rs](crates/renderer/examples/error_bars.rs) |
| Stems and lollipops | An `XySeries` with markers and a `stem`: one stroke per point from a baseline, along y for an impulse response, along x for a ranked lollipop | [Stems](crates/renderer/CONFIG.md#stems) |
| Histograms | Bin edges and counts | [Histograms](crates/renderer/HISTOGRAM.md) |
| Heatmaps and contours | X and Y coordinate columns and one z column per grid row or column (`MatrixRef`) | [heatmap_contours.rs](crates/renderer/examples/heatmap_contours.rs) |
| Hexbins | Host-binned counts on a `Hexagonal` grid of flat-topped hexagons (`MatrixRef.grid_layout`) | [Hexagonal grids](crates/renderer/CONFIG.md#hexagonal-grids-hexbins) |
| Colour images (imshow) | Three channel grids on one lattice, mapped from a `range` (`RgbImage`) | [Colour images](crates/renderer/CONFIG.md#colour-images-imshow) |
| Parallel coordinates | One column per axis (`Parallel`) on a chart with `Config.parallel`, each axis its own range | [Parallel coordinates](crates/renderer/CONFIG.md#parallel-coordinates) |
| Vector fields (quiver) | Anchors and (u, v) columns, or two matrices on a grid | [Vector fields](crates/renderer/CONFIG.md#vector-fields) · [vector_field.rs](crates/renderer/examples/vector_field.rs) |
| Colour and size maps (bubbles) | A value column per point, mapped by `PointColorMap` through the colorbar (`Config.colorbar`) or by `PointSizeMap` through its size domain | [Point colour and size maps](crates/renderer/CONFIG.md#point-colour-and-size-maps) · [value_maps.rs](crates/renderer/examples/value_maps.rs) |
| Probability axes | `AxisScale::Probability` (normal, Weibull or logistic paper) on a value axis; the host computes the plotting positions and any fit | [Axis options](crates/renderer/CONFIG.md#axisoptions-top_x--bottom_x--left_y--right_y) · [probability_paper.rs](crates/renderer/examples/probability_paper.rs) |
| Broken axes | `AxisBreaks` on a value axis: ranges cut out, each cut marked as a gap, the pieces sized by span, equally or by weight | [Axis breaks](crates/renderer/CONFIG.md#axisbreaks) |
| Insets | A subplot drawn over its parent with an `InsetMarker`: the magnified window and connectors on the parent, dragged and resized like any subplot | [Subplots and insets](crates/renderer/CONFIG.md#subplot-configsubplots) |
| Overlay axes, subplots, annotations | Overlay layers with their own Y axis on the right and, when unlinked, their own X axis on the top, a grid of panels, reference lines, spans, text, arrows and shapes (rectangles, ellipses, polygons) | [Overlays](crates/renderer/INTERACTION.md#overlay-layers) · [Subplots](crates/renderer/INTERACTION.md#subplots) · [Annotations](crates/renderer/INTERACTION.md#annotation-layer) |
| Polar plots | (angle, radius) columns and `Config.polar`; heatmaps and contours draw as annular cells | [Polar](crates/renderer/POLAR.md) · [Heatmaps](crates/renderer/POLAR.md#heatmaps-and-contours) |
| Ternary plots | Three component columns per `Ternary` series and `Config.ternary`; region fills of the polygons a series outlines | [Ternary](crates/renderer/TERNARY.md) |
| Triangle meshes (tripcolor, tricontour, trisurf) | Vertex coordinate and value columns and a triangle index column (`TriMesh`, `Renderer::upsert_triangles`): the host's triangulation, a colour field and contour lines over it; with `Config.view_3d` and a `z_column` a surface in the box | [Triangle meshes](crates/renderer/TRIMESH.md) |
| Filled polygons (cell boundaries, regions) | A ragged vertex x column and a y column (`Polygons`, `Renderer::upsert_ragged`): many polygons with holes (even-odd), in painter's order, coloured singly, by value through the colourbar or by category, with an optional outline | [Polygon series](crates/renderer/BIO.md#polygons-fish-and-muller-plots) · [spatial_omics.rs](crates/renderer/examples/spatial_omics.rs) |
| Networks (pathways, interaction maps) | Edges between the rows of a scatter series (`Edges`): source and target row columns, cut at the node markers, with arrow or bar heads, bends, and colour and width columns | [Networks](crates/renderer/BIO.md#networks) · [pathway_network.rs](crates/renderer/examples/pathway_network.rs) |
| 3D surfaces | A heatmap's grid or a triangle mesh drawn as a surface in a box with `Config.view_3d`, with points and trajectories from a `z_column`, and vector fields as arrows along `(u, v, w)` | [Surface](crates/renderer/SURFACE.md) |
| Molecules (ball-and-stick, spacefill, licorice) | Atom coordinate, element and optional radius, chain, residue and value columns, and the host's bonds as two atom index columns (`Molecule`), in the box of a 3D chart; atoms and bonds are ray-cast sphere and cylinder impostors | [Molecules](crates/renderer/MOLECULE.md) · [molecule_dna.rs](crates/renderer/examples/molecule_dna.rs) |
| Cartoons (coil, helices, strands, nucleic acids) | One trace atom per residue, the host's secondary-structure codes and an optional chain column (`Cartoon`), in the box of a 3D chart; tubes, ribbons, cylinders and arrows built in the vertex shader from the trace | [Cartoons](crates/renderer/MOLECULE.md#cartoon) · [cartoon_complex.rs](crates/renderer/examples/cartoon_complex.rs) |
| Categorical bars | A categorical axis, category positions and one value column per bar series (`CategoryBars`); legacy `CategoricalChart` documents open through `Config::from_categorical`; on a polar chart the bars are a rose | [Bars](crates/renderer/CATEGORICAL.md) · [Roses](crates/renderer/POLAR.md#roses-polar-bars) |
| Box plots, violins, rainclouds | A categorical axis, category positions, one record of supplied box statistics and one ragged outlier column per box series (`BoxPlot`), with the host's density curves as ragged columns for violins and two point columns for raw points; legacy `BoxPlotChart` documents open through `Config::from_boxplot` | [Boxes](crates/renderer/BOXPLOT.md) |
| Waterfalls, candlesticks, Gantt charts | A position column and start and end columns per range bar series (`RangeBars`), with optional low/high, total-flag or state and progress columns | [Range bars](crates/renderer/RANGEBARS.md) |
| Radar charts | A categorical angle axis on a polar chart, category positions and one value column per radar series (`Radar`); legacy `RadarChart` documents open through `Config::from_radar` | [Radar](crates/renderer/RADAR.md) |
| Energy-level (Grotrian) diagrams | `EnergyLevels` records in the document: levels in term columns of a categorical axis and the transitions the host lists, parsed by the host from NIST Atomic Spectra Database exports; labels are placed automatically, and an inset can magnify the fine structure | [Energy levels](crates/renderer/CONFIG.md#energy-levels-datarendertypeenergylevels) · [nist_grotrian.rs](crates/renderer/examples/nist_grotrian.rs) |
| Feynman diagrams | `Feynman` records in the document: vertices and the propagators joining them, each stroke naming its particle (fermion, photon, gluon, scalar and more); a vertex without a position is laid out automatically | [Feynman diagrams](crates/renderer/FEYNMAN.md) |
| Genomic coordinate axes (Manhattan plots, genome tracks) | A segment table on the axis (`AxisOptions::genomic`) and, per series, a segment column beside each position column | [Genomic axes](crates/renderer/BIO.md#genomic-coordinate-axes) · [manhattan_qq.rs](crates/renderer/examples/manhattan_qq.rs) |
| Trees and dendrograms | A tree column (`Renderer::upsert_tree`: each node's parent row, in pre-order) and a distance column (`Tree`) | [Trees](crates/renderer/BIO.md#trees-and-dendrograms) · [phylo_tree.rs](crates/renderer/examples/phylo_tree.rs) |
| Tracks docked beside a plot | A subplot with `dock: TrackDock`: annotation strips, bar tracks and dendrograms that follow the parent's plot; rings round a polar chart | [Tracks](crates/renderer/BIO.md#tracks-docked-beside-a-plot) |
| Tile matrices (oncoprints, clustered heatmaps, dot plots, UpSet, alignments) | Category index columns and a glyph code column over a glyph table (`TileMatrix`) | [Tile matrices](crates/renderer/BIO.md#tile-matrices) · [bio_matrices.rs](crates/renderer/examples/bio_matrices.rs) |
| Ribbons, arcs, Sankey and chord diagrams | Two intervals per row (`Ribbon`), or a flow column of links (`Renderer::upsert_flow`) | [Ribbons](crates/renderer/BIO.md#ribbons-arcs-sankey-and-chord-diagrams) · [flow_charts.rs](crates/renderer/examples/flow_charts.rs) |
| Fish and Muller plots | A fish column: each clone's parent and its fractions over time (`Fish`, `Renderer::upsert_fish`) | [fish_plot.rs](crates/renderer/examples/fish_plot.rs) |
| Multichannel fluorescence images | One grayscale matrix per channel, each through its window, colour and gamma (`ChannelImage`) | [Channel images](crates/renderer/CONFIG.md#channel-images-fluorescence) · [fluorescence_channels.rs](crates/renderer/examples/fluorescence_channels.rs) |
| Linked, lasso and box selection | Row sets (`upsert_row_set`, `highlight_rows`) and `ChartMut::select_region` | [Selection](crates/renderer/BIO.md#linked-lasso-and-box-selection) · [linked_selection.rs](crates/renderer/examples/linked_selection.rs) |
| Biology charts in one call | Registered column ids passed to a `renderer::bio` builder | [Builders](crates/renderer/BIO.md#one-call-per-chart-figgy_rendererbio) |
| Map charts (off by default, `map` feature) | Vector tiles in the FGM format, lent through a `MapSource` (`Renderer::register_map_chart`) | [MAP.md](crates/model/MAP.md) |
| Pies and donuts | `RadialChart` values | [Radial](crates/renderer/RADIAL.md) |
| Sunbursts | `RadialChart` slices with `children`: nested rings over their parents' spans | [Radial](crates/renderer/RADIAL.md#sunbursts-nested-rings) |

Every row above pies and donuts is drawn by `Renderer`. Their per-point data
enters through `ColumnSource`, except that monotonic-x lines lend their samples
through a `MonotonicSource`, map charts read their tiles through a `MapSource`,
and energy-level and Feynman diagrams are records in the chart's configuration.
The 0.20 biology parts (genomic axes, trees, tile matrices, ribbons, polygons,
fish, networks, channel images) refuse streamed sources with an explicit error. Overlay axes and subplots work with these charts,
except that a polar chart takes no overlay axes. Streamed, non-resident
sources draw lines, scatter, error bars and heatmaps in a single-panel
document. Contours, fills and step lines, vector fields, colour and size maps,
polar plots, and documents with overlays or subplots reject streamed sources
with an explicit error, and so do histograms, categorical bars, box plots,
range bars and radar series. Streaming is an experimental feature: a streamed line is still drawn segment by segment, so where its pieces overlap a dense line looks thicker and a translucent line darker than the same data uploaded as columns, which draws each line as one shape ([#1028](https://github.com/shim9610/figgy/issues/1028)). Pies and donuts keep their values in their own model
(`RadialChart`), with no `ColumnSource`, and are a chart kind of the same
`Renderer` (`register_radial_chart`). The annotation layer works with both.

## Quick start

Use **Rust 1.99 or later** and a working GPU driver. The repository pins Rust 1.99.0.

The latest release on crates.io is
[figgy-renderer](https://crates.io/crates/figgy-renderer) 0.19.8 with
figgy-model 0.13.4. This README and the guides describe the repository's
`master`, 0.20.0-beta.2 (figgy-model 0.14.0-beta.2), which is not published
yet: what is new in 0.20 (the biology charts and builders, genomic axes,
trees, tile matrices, ribbons, polygons, networks, linked and lasso
selection) needs a `git` or `path` dependency, shown below. Add the release
to your application's `Cargo.toml`:

```toml
[dependencies]
renderer = { package = "figgy-renderer", version = "0.19" }
```

The default features bundle three fonts, about 3 MB in all: Liberation Sans for
text (`font-sans`), New Computer Modern Math for formulas (`font-math`) and
Dewdrop Pen for sketch charts (`font-handwritten`). A host that ships its own
fonts turns them off and registers its faces with `register_font_bytes`; text
no face can draw then fails with `FiggyError::NoFont` instead of drawing
boxes. Keep `helpers` for the `Default` impls the examples use:

```toml
renderer = { package = "figgy-renderer", version = "0.19", default-features = false, features = ["helpers", "font-math"] }
```

One more font is optional and off by default: `font-dashboard` bundles Figgy
Dashboard Sans (four weights, about 350 KB, tabular figures), the face of the
`dashboard` and `dashboard-dark` theme families. Text names it by family: `"Figgy Dashboard Sans"`
(Regular, Bold for a bold segment), `"Figgy Dashboard Sans Medium"` and
`"Figgy Dashboard Sans SemiBold"`. Without the feature those names fall back
to the default face, as any unknown family does:

```toml
renderer = { package = "figgy-renderer", version = "0.19", features = ["font-dashboard"] }
```

To build against the repository's default branch, `master` (0.20.0-beta.2),
replace `version` with `git = "https://github.com/shim9610/figgy"`; with a
local checkout, use `path = "../figgy/crates/renderer"` (relative to your
application). In 0.20 the series kinds are Cargo features, on by default: with
`default-features = false`, also enable the kinds you draw (`bar`, `field`,
...; see [Cargo features](crates/renderer/API.md#cargo-features)). Code
written for 0.18 needs the changes listed in the 0.19 entry of the
[changelog](CHANGELOG.md), and code written for 0.19 those of the
0.20.0-beta.2 entry; each breaking change there names its migration.

Copy this into `src/main.rs`, then run `cargo run`. It writes `line.png` without
opening a window. `renderer` is the Rust import name of the `figgy-renderer` package.

```rust
use renderer::{Chart, Color, ExportOptions, ExportSource, Renderer, SeriesConfig};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut renderer = Renderer::headless_blocking(renderer::HeadlessOptions::new())?;
    let x: Vec<f64> = (0..=100).map(|i| f64::from(i) / 10.0).collect();
    let f = 0.2;
    let y: Vec<f64> = x
        .iter()
        .map(|t| (std::f64::consts::TAU * f * t).sin())
        .collect();
    renderer.add_column("x", &x)?;
    renderer.add_column("y", &y)?;

    let mut series = [SeriesConfig::line("sine", "x", "y")
        .color(Color::from_rgb8(34, 104, 198))
        .width(2.5)];
    let mut chart = Chart::sized(960, 600)
        .with_title("A 0.2 Hz sine wave")
        .with_x_title("Time (s)")
        // A `$…$` span in a title is TeX.
        .with_y_title(r"$\sin(2\pi f t)$");
    // A chart starts at a 0..1 placeholder range: fit the axes to the data.
    renderer.fit_ranges(&mut chart, &mut series)?;
    chart.fit_layout();

    let output = std::env::args_os()
        .nth(1)
        .unwrap_or_else(|| "line.png".into());
    let options = ExportOptions::panel(1.0).with_clear(Color::WHITE);
    renderer.save_blocking(ExportSource::chart(&chart, &series), options, &output)?;
    println!("{}", std::path::Path::new(&output).display());
    Ok(())
}
```

`Renderer::fit_ranges` fits every axis the series use (the base chart, overlays
and subplots) to the registered columns, with 5% padding; for a range of your
own, call `chart.set_x_range(0.0, 10.0)` and `chart.set_y_range(-1.2, 1.2)`
instead, as the [line example](crates/renderer/examples/line.rs) does. That
example is the same chart with hand-set ranges and a theme.
`Renderer::headless_blocking` makes the GPU device itself, and `save_blocking`
writes the format the file name's extension names (`.png`, `.svg` or `.pdf`).
A host that also wants the bytes or pixels calls `export_png_blocking` or
`export_rgba_blocking` instead. A host that embeds figgy in its own window adds a
`wgpu = "30"` dependency and shares its device through `RendererDevice`; on
Vulkan the bundle can also save and reload its
[pipeline cache](crates/renderer/API.md#pipeline-cache-native). On Windows,
give wgpu DXC (its `static-dxc` feature or `dxcompiler.dll`): without it wgpu
falls back to FXC, which compiles several times slower
([Windows (DX12) shader compiler](crates/renderer/USAGE.md#windows-dx12-shader-compiler)).
For your own data, replace the `x`/`y` vectors or implement
[`ColumnSource`](crates/renderer/USAGE.md#columnsource--the-data-adapter-trait).

### Bio charts in one call

With the default `bio` feature, `figgy_renderer::bio` builds the common
biology charts from columns you have registered: volcano and MA plots,
Manhattan and QQ plots, PAE and pLDDT, Kaplan-Meier, forest, swimmer and
spider plots, embeddings, ridgelines, PCA biplots, mutation lollipops, MS/MS
mirror spectra, SBS96 and sequence logos, oncoprints, UpSet plots, single-cell
dot plots, clustered heat maps, sequence alignments, genome browser tracks
and sashimi plots, karyotypes, linear and circular synteny, genome dot plots,
Circos plots, Hi-C contact maps, multichannel fluorescence images, spatial
omics sections, single-cell trajectories and pseudotime trends, phylogenies
with tip tracks and pathway networks. You compute the values (p values,
densities, survival steps); the builder only lays them out.

```rust,ignore
let (chart, series) = figgy_renderer::bio::Volcano::new("fold", "logp")
    .with_class("class")
    .build(&renderer, 1000, 800)?;
let id = renderer.register_chart(chart.config().clone(), series)?;
```

In the browser (build the wasm package with `--features bio`) the same builders are page calls:
`page.setVolcano("a", { fold: "fold", log_p: "logp", class: "class" })`.

### Polar plots and radar charts in a few lines

A polar plot is a Cartesian chart with `Config.polar` set. `x_column` holds the
angle (in degrees by default) and `y_column` the radius; the angle axis becomes
the outer ring and the radius axis a labelled ray. `set_y_range` sets the radius
axis. `set_x_range` only chooses which angle ticks, spokes and labels are drawn:
one turn is always 360° (or 2π) from `zero_angle_degrees`, so a range such as
0..180 does not stretch onto the full circle; the `sector` field of
`PolarOptions` shows part of it. To turn the quick start into a polar plot,
upload angle and radius columns in place of the sine and set up the chart like
this:

```rust,ignore
use renderer::{format::LabelFormat, PolarOptions};

chart.config_mut().set_polar(Some(PolarOptions::default())); // 0° right, counter-clockwise
chart.set_x_range(0.0, 360.0); // which angle ticks and spokes are drawn
chart.set_y_range(0.0, 1.0); // radius axis
// The range helpers choose tick spacing and label format, so set these after them.
chart.config_mut().bottom_x.major_spacing = 30.0; // spokes every 30°
chart.config_mut().bottom_x.label_style.format = LabelFormat::Degrees; // "30°"
```

A radar chart is a polar chart whose angle axis is categorical, drawn with
`DataRenderType::Radar` series. A `RadarChart` document opens through
`Config::from_radar`, which returns the chart, its series and the columns to
upload, borrowed from the document:

```rust,ignore
use renderer::legacy::RadarSeries;
use renderer::RadarChart;
use renderer::{Category, Chart, Color, config::Config, encode_png};

let mut chart = RadarChart::default();
chart.categories = ["Speed", "Safety", "Size", "Docs", "Tests"]
    .iter()
    .map(|c| Category::new(c.to_lowercase(), *c))
    .collect();
chart.series = vec![
    RadarSeries::new("v1", "Release 1", vec![6.0, 8.0, 4.0, 5.0, 7.0], Color::from_rgb8(60, 110, 200)),
    RadarSeries::new("v2", "Release 2", vec![8.0, 7.0, 6.0, 8.0, 9.0], Color::from_rgb8(220, 90, 70)),
];
chart.value_range = Some([0.0, 10.0]);
chart.validate()?;
// `renderer` is the quick start's `Renderer`.
let (mut config, series, uploads) = Config::from_radar(&chart);
config.chart_area = renderer::layout::ChartArea(renderer::layout::Rect { x: 0, y: 0, width: 720, height: 520 });
for upload in &uploads {
    renderer.add_column(upload.column.clone(), &upload.values)?;
}
let chart = Chart::new(config);
let image = renderer.export_rgba_blocking(
    renderer::ExportSource::chart(&chart, &series),
    renderer::ExportOptions::panel(1.0),
)?;
std::fs::write("radar.png", encode_png(&image)?)?;
```

The complete programs are [polar_plot.rs](crates/renderer/examples/polar_plot.rs)
and [radar_gallery.rs](crates/renderer/examples/radar_gallery.rs); the guides are
[Polar](crates/renderer/POLAR.md) and [Radar](crates/renderer/RADAR.md).

## Run the examples

From a checkout of this repository:

```bash
cargo run --locked -p figgy-renderer --example line
cargo run --locked -p figgy-renderer --example gallery_concepts -- target/concepts
cargo run --locked -p figgy-renderer --example vector_field -- target/vector-field
cargo run --locked -p figgy-renderer --example value_maps -- target/value-maps
cargo run --locked -p figgy-renderer --example area_step -- target/area-step
cargo run --locked -p figgy-renderer --example overlay_axes -- target/overlay-axes
cargo run --locked -p figgy-renderer --example subplots -- target/subplots
cargo run --locked -p figgy-renderer --example error_bars -- target/error-bars
cargo run --locked -p figgy-renderer --example histogram -- target/histogram
cargo run --locked -p figgy-renderer --example heatmap_contours -- target/heatmap-contours
cargo run --locked -p figgy-renderer --example radial_gallery -- target/radial-gallery
cargo run --locked -p figgy-renderer --example categorical_gallery -- target/categorical-gallery
cargo run --locked -p figgy-renderer --example boxplot_gallery -- target/boxplot-gallery
cargo run --locked -p figgy-renderer --example radar_gallery -- target/radar-gallery
cargo run --locked -p figgy-renderer --example polar_plot -- target/polar-plot
```

See the [example index](crates/renderer/examples/README.md) for the function and
command behind every gallery image, the outputs of every headless example,
animations and interactive examples.

## Embed and edit

| Goal | Example or guide |
|---|---|
| Draw in a native window | [winit_simple.rs](crates/renderer/examples/winit_simple.rs) |
| Draw in a window and pick what is clicked | [winit_pick.rs](crates/renderer/examples/winit_pick.rs) |
| Embed in egui | The [egui_figure](crates/egui/README.md) widgets: live monotonic plots, line, scatter, bar, box, candle and heatmap charts with annotations, polar plots, radar charts, pies and 3D plots, styles from `egui::Visuals`; [egui_embed.rs](examples/egui/examples/egui_embed.rs) in the [egui example crate](examples/egui/README.md) |
| Edit pies or donuts | [Native editors](crates/renderer/examples/README.md#interactive-examples) |
| Connect picking, dragging and plot-area resizing | [Interaction guide](crates/renderer/INTERACTION.md) |
| Fit margins, title offsets and label formats so labels and titles do not overlap | `layout::auto_layout` in the [convenience helpers](crates/renderer/API.md#direct-ssot-edits-and-convenience-helpers); `autoLayout(config)` in the browser |
| Render data that does not fit in GPU memory | [Streaming and residency](crates/renderer/ARCHITECTURE.md#exact-streaming-and-residency) |

The Rust renderer can share a device with a **wgpu 30** host. It has no GUI
framework dependency; the egui examples are a separate crate with their own
lockfile.

## WebAssembly and the browser

The Rust renderer also compiles to `wasm32-unknown-unknown` and renders through
WebGPU. [`crates/web`](crates/web/README.md) is figgy's **browser product**: the
wasm-bindgen wrapper and the `<figgy-chart>` custom element, which connect a
canvas, events and async calls. It is developed alongside the renderer and has
wrapper methods for every renderer feature. Its JavaScript API is its own,
separate from the Rust library's API. One `FiggyPage` owns the device, the
renderer and the columns of every chart on a page (#722). Its charts
(`page.chart(id)`) and the `<figgy-chart>` element cover Cartesian charts (categorical bars and box plots
included) and polar charts (radar charts included, through
`setRadarDocument`). Its radial charts (`page.radial(id)`) cover pies
and donuts; your page handles their canvas events. Every export uses
camelCase names, takes and returns objects, and ships TypeScript
declarations. The wrapper is the Cargo package `figgy`, built from
this repository (`publish = false`); the `figgy` crate on crates.io and the
`figgy` package on npm are unrelated projects.

[Build and run figgy in the browser](crates/web/README.md).
[figgyplot.com Studio](https://figgyplot.com/) is a separate web application, not
part of the `figgy-renderer` crate or the browser product.

## Documentation

| Topic | Guide |
|---|---|
| Native setup, data adapters, embedding and export | [Usage](crates/renderer/USAGE.md) |
| Browser JSON document format | [JSON schema](crates/web/SCHEMA.md) |
| Selection, dragging and resizing | [Interaction](crates/renderer/INTERACTION.md) |
| Axes, labels, legends, series and color maps | [Configuration reference](crates/renderer/CONFIG.md) |
| Pies/donuts · categorical bars · box plots · range bars · radar · polar · histograms | [Radial](crates/renderer/RADIAL.md) · [Bars](crates/renderer/CATEGORICAL.md) · [Boxes](crates/renderer/BOXPLOT.md) · [Range bars](crates/renderer/RANGEBARS.md) · [Radar](crates/renderer/RADAR.md) · [Polar](crates/renderer/POLAR.md) · [Histograms](crates/renderer/HISTOGRAM.md) |
| Ternary plots · 3D surfaces · triangle meshes · molecules · Feynman diagrams · monotonic-x lines | [Ternary](crates/renderer/TERNARY.md) · [Surface](crates/renderer/SURFACE.md) · [Triangle meshes](crates/renderer/TRIMESH.md) · [Molecules and cartoons](crates/renderer/MOLECULE.md) · [Feynman](crates/renderer/FEYNMAN.md) · [Monotonic-x lines](crates/model/MONOTONIC.md) |
| Biology and genomics charts, the `bio` builders | [Biology guide](crates/renderer/BIO.md) |
| Maps (off by default) | [Map format and renderer](crates/model/MAP.md) |
| Ownership, prepared frames and API compatibility | [API contracts](crates/renderer/API.md) |
| Memory flow, caching, streaming and shader details | [Architecture](crates/renderer/ARCHITECTURE.md) |
| Source versions and migration notes | [Changelog](CHANGELOG.md) |
| Platform checks and known limits | [CI results](ci/STATUS.md) |

Linux/Vulkan and Windows/DX12 are covered by native rendering and pixel tests.
**macOS/Metal support remains experimental.** CI uses software or virtual GPU
adapters; its results do not establish coverage of every physical GPU driver.

## Contributing and security

See [CONTRIBUTING.md](CONTRIBUTING.md) for bug reports, development checks and pull
requests. Report suspected vulnerabilities privately using [SECURITY.md](SECURITY.md).

## License

Code: [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE).
Bundled fonts retain their own notices: [Liberation Sans](crates/renderer/fonts/LICENSE-LiberationSans.txt)
(SIL OFL 1.1), [Dewdrop Pen](crates/renderer/fonts/LICENSE-DewdropPen.txt) (MIT), the
handwritten face of sketch charts, and
[New Computer Modern Math](crates/renderer/fonts/LICENSE-NewCMMath.txt) (GUST Font License),
the face used for formulas in rich text, and, with the optional `font-dashboard`
feature, [Figgy Dashboard Sans](crates/renderer/fonts/LICENSE-FiggyDashboardSans.txt) (MIT).
The palette presets ([`ColorCycle`](crates/renderer/USAGE.md#palette-presets)) keep their
sources' terms: ColorBrewer Set2 and Dark2 (Apache-2.0; this product includes color
specifications and designs developed by Cynthia Brewer, http://colorbrewer.org/),
D3 category10 and Tableau 10 from d3-scale-chromatic (ISC), Plotly and Dark24 from
plotly.py (MIT), and the Okabe–Ito palette.
