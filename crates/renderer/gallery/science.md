# Science diagrams

[← Gallery](../../../README.md#gallery) · [Lines, areas and stems](lines.md) · [Bars and distributions](distributions.md) · [Ranges and timelines](ranges.md) · [Fields and maps](fields.md) · [3D](3d.md) · [Polar and radial](polar.md) · **Science diagrams** · [Layouts and annotations](layouts.md) · [Styles and visual concepts](styles.md)

Click an image to open the example code that draws it. All data is synthetic
except the energy-level diagram, which draws the bundled NIST ASD exports for
He I; the images are native renderer output.
Each entry names the theme its example applies ([Themes](../USAGE.md#themes)):
a theme family, or a custom theme the example builds in its support code
(`examples/support/looks.rs`); some examples edit a copy first, such as the
palette order.
Most biology charts here also have a one-call builder in
`figgy_renderer::bio` (#946): volcano, MA, Manhattan, QQ, PAE, pLDDT,
Kaplan-Meier, forest, swimmer, spider, embedding, ridgeline, biplot,
mutation lollipop, MS/MS, SBS96, sequence logo, oncoprint, UpSet, dot plot,
clustered heatmap, sequence alignment, genome tracks and sashimi, karyotype,
linear synteny, genome dot plot, Circos, Hi-C, fluorescence image, spatial
omics, trajectory, pseudotime trends, phylogeny and pathway network (34 in
all; see the [biology guide](../BIO.md#one-call-per-chart-figgy_rendererbio)).

## Energy levels

<a href="../examples/nist_grotrian_gallery.rs"><img src="../assets/gallery-grotrian.png" alt="Grotrian diagram of He I" width="760"></a>

A Grotrian diagram of He I from NIST data: singlet and triplet term columns headed by their term symbols (<sup>1</sup>P°), levels labelled by configuration (1s<sup>2</sup>), all written as rich-text script segments, transitions labelled with their wavelengths to one decimal, the unit once in a corner note, and the ground state below a broken energy axis. The Grotrian frame draws the energy axis alone; the host derives the break from its own levels (#357).

**Code:** [nist_grotrian_gallery.rs](../examples/nist_grotrian_gallery.rs), case `he-i` (`he-i-1x.png`); the diagram is `helium` in [support/grotrian_sets.rs](../examples/support/grotrian_sets.rs)

**Theme:** the `gallery` family

**Run:** `cargo run --locked -p figgy-renderer --example nist_grotrian_gallery -- target/nist-grotrian-gallery`

## Feynman diagrams

<a href="../examples/feynman.rs"><img src="../assets/gallery-feynman.png" alt="Six Feynman diagrams" width="760"></a>

Six processes on cards: annihilation, Compton scattering, gluon fusion through a top loop, beta decay through a W, the electron's one-loop vertex and a three-jet event.

**Code:** [feynman.rs](../examples/feynman.rs), `render`

**Theme:** the `warm-paper` family

**Run:** `cargo run --locked -p figgy-renderer --example feynman -- target/feynman`

## Ternary plot

<a href="../examples/ternary.rs"><img src="../assets/gallery-ternary.png" alt="Soil texture triangle with three cores" width="760"></a>

The USDA soil texture triangle: twelve texture classes as filled region polygons named by text annotations, and three soil cores sampled every 10 cm as lines whose markers grow with depth (`point_size_map`).

**Code:** [ternary.rs](../examples/ternary.rs), `render`

**Theme:** the `warm-paper` family

**Run:** `cargo run --locked -p figgy-renderer --example ternary -- target/ternary`

## Probability paper

<a href="../examples/probability_paper.rs"><img src="../assets/gallery-probability.png" alt="Probability paper" width="760"></a>

Normal and Weibull probability axes (#209), the Weibull panel over a log time axis.

**Code:** [probability_paper.rs](../examples/probability_paper.rs), `probability_paper`

**Theme:** the `warm-paper` family

**Run:** `cargo run --locked -p figgy-renderer --example probability_paper -- target/probability`

## Parallel coordinates

<a href="../examples/parallel.rs"><img src="../assets/gallery-parallel.png" alt="Parallel coordinates of a hyperparameter sweep" width="760"></a>

A 120-run hyperparameter sweep across six axes (two of them logarithmic), each run coloured by its validation accuracy through the colourbar, the best drawn last.

**Code:** [parallel.rs](../examples/parallel.rs), `render`

**Theme:** the `midnight` family

**Run:** `cargo run --locked -p figgy-renderer --example parallel -- target/parallel`

## Manhattan plot

<a href="../examples/manhattan_qq.rs"><img src="../assets/gallery-manhattan.png" alt="Manhattan plot of a genome-wide association study" width="760"></a>

A synthetic genome-wide association study of 1,000,000 SNPs over GRCh38's chromosomes 1–22 and X on a genomic x axis (#645): each SNP is a chromosome index and a position, the host splits the rows by chromosome parity into two marker series for the alternating colours, and reference lines mark genome-wide (5 × 10⁻⁸) and suggestive (10⁻⁵) significance.

**Code:** [manhattan_qq.rs](../examples/manhattan_qq.rs), `manhattan`

**Theme:** the `gallery` family, with a two-blue palette

**Run:** `cargo run --locked --release -p figgy-renderer --example manhattan_qq -- target/manhattan-qq`

## QQ plot

<a href="../examples/manhattan_qq.rs"><img src="../assets/gallery-qq.png" alt="QQ plot of the association p-values" width="760"></a>

The same study's observed −log10 p against the expected uniform quantiles, both computed and sorted by the host, with the y = x line as a two-row line series.

**Code:** [manhattan_qq.rs](../examples/manhattan_qq.rs), `qq`

**Theme:** the `gallery` family

**Run:** `cargo run --locked --release -p figgy-renderer --example manhattan_qq -- target/manhattan-qq`

## Genome browser tracks

<a href="../examples/genome_tracks.rs"><img src="../assets/gallery-genome-tracks.png" alt="Gene models over RNA-seq coverage in a 400 kb window of chromosome 7" width="760"></a>

A 400 kb window of chromosome 7 on a genomic x axis (#665): gene models from existing series (exons as horizontal range bars, introns as a line, strand arrows as triangle markers), in lanes the host packs, over the read depth as a filled line in a subplot that follows the same x. Inside one chromosome the axis ticks base-pair positions (`chr7:55.00 Mb`, `55.05 Mb`, ...).

**Code:** [genome_tracks.rs](../examples/genome_tracks.rs), `main`

**Theme:** the documented look (`Theme::default()`), with the series' own colours

**Run:** `cargo run --locked --release -p figgy-renderer --example genome_tracks -- target/genome-tracks`

## Phylogeny with annotation tracks

<a href="../examples/phylo_tree.rs"><img src="../assets/gallery-phylo-tracks.png" alt="Dated phylogeny of 48 genomes with region and mutation tracks" width="760"></a>

A dated phylogeny of 48 synthetic genomes (#664) from existing parts: a tree series (#646) with each node at its date on a calendar axis, the tip names just past the deepest tip with dotted leaders from each tip (`TreeSeries::tip_leaders`; the names are the leaf categories on the right axis, its `cross_at` set to the latest date and its labels on that line), each branch in its region's colour (`TreeSeries::node_colors`, codes the host gives per node), and one clade collapsed into a wedge in its colour. Two tracks docked beside the tips (#647) share the leaf axis: the sampling region as a one-column tile matrix and the mutation count from the root as bars. The host gives the nodes in pre-order and the tracks' rows in the same leaf order, so they line up.

**Code:** [phylo_tree.rs](../examples/phylo_tree.rs), `rectangular`

**Theme:** the documented look (`Theme::default()`), with the regions' own colours

**Run:** `cargo run --locked -p figgy-renderer --example phylo_tree -- target/phylo-tree`

## Circular phylogeny

<a href="../examples/phylo_tree.rs"><img src="../assets/gallery-phylo-circular.png" alt="The same tree drawn as a circular tree" width="760"></a>

The same tree on a polar chart, its branches coloured by region: the dates along the radius, the tip names round the rim with leaders out to it, the elbows as arcs.

**Code:** [phylo_tree.rs](../examples/phylo_tree.rs), `circular`

**Theme:** the documented look (`Theme::default()`)

**Run:** `cargo run --locked -p figgy-renderer --example phylo_tree -- target/phylo-tree`

## Volcano plot

<a href="../examples/volcano_ma.rs"><img src="../assets/gallery-volcano.png" alt="Volcano plot of a differential expression study" width="760"></a>

A synthetic differential expression study of 20,000 genes (#652): log2 fold change against −log10 p, in three marker series the host splits by significance class, the fold change and p thresholds as dashed reference lines, and the ten most significant genes named by text annotations with leaders, placed by the host.

**Code:** [volcano_ma.rs](../examples/volcano_ma.rs), `main`

**Theme:** the documented look (`Theme::default()`), with the classes' own colours

**Run:** `cargo run --locked --release -p figgy-renderer --example volcano_ma -- target/volcano-ma`

## MA plot

<a href="../examples/volcano_ma.rs"><img src="../assets/gallery-ma.png" alt="MA plot of the same study" width="760"></a>

The same genes' mean log2 expression against log2 fold change, in the same classes, with the fold change thresholds.

**Code:** [volcano_ma.rs](../examples/volcano_ma.rs), `main`

**Theme:** the documented look (`Theme::default()`), with the classes' own colours

**Run:** `cargo run --locked --release -p figgy-renderer --example volcano_ma -- target/volcano-ma`

## Single-cell embedding by cluster

<a href="../examples/single_cell.rs"><img src="../assets/gallery-umap-clusters.png" alt="One million cells of a single-cell embedding coloured by cluster" width="760"></a>

A synthetic single-cell embedding of 1,000,000 cells in 14 clusters (#653), every cell drawn. One scatter series over two `f32` coordinate columns (4 bytes a value in the pool): each cell's colour comes from its cluster code, a column that picks a slot of the series' point style table, and the cluster names sit at medians the host computes.

**Code:** [single_cell.rs](../examples/single_cell.rs), `main`

**Theme:** the documented look (`Theme::default()`), with the clusters' own colours

**Run:** `cargo run --locked --release -p figgy-renderer --example single_cell -- target/single-cell`

## Single-cell embedding by expression

<a href="../examples/single_cell.rs"><img src="../assets/gallery-umap-expression.png" alt="The same cells coloured by one gene's expression" width="760"></a>

The same coordinate columns coloured by one gene's expression (log of one plus the counts) through the colourbar. Both views read the same registered columns.

**Code:** [single_cell.rs](../examples/single_cell.rs), `main`

**Theme:** the documented look (`Theme::default()`), with a custom grey-to-red colour map

**Run:** `cargo run --locked --release -p figgy-renderer --example single_cell -- target/single-cell`

## Oncoprint

<a href="../examples/bio_matrices.rs"><img src="../assets/gallery-oncoprint.png" alt="Oncoprint of alterations in 12 genes across 48 tumours" width="760"></a>

Alterations in 12 genes across 48 synthetic tumours as one tile matrix series (#648, #660): amplifications and deep deletions fill the cell, missense and truncating mutations are a bar across its middle third, fusions a triangle, over grey background cells. A cell with two alterations draws both, in entry order. The host sorts the genes by frequency and the samples by their altered genes; the entries keep their indices and both axes' `category_order` places them. The gene labels carry the host's frequencies. Two tracks docked to the plot (#647) draw the host's counts as category bars: the altered genes of each sample above the matrix and each gene's share of altered samples to its right. The bars keep their sample and gene indices, and the order shared with the matrix places them over their cells. The legend lists each glyph.

**Code:** [bio_matrices.rs](../examples/bio_matrices.rs), `oncoprint`

**Theme:** the documented look (`Theme::default()`), with the glyphs' own colours

**Run:** `cargo run --locked -p figgy-renderer --example bio_matrices -- target/bio-matrices`

## UpSet plot

<a href="../examples/bio_matrices.rs"><img src="../assets/gallery-upset.png" alt="UpSet plot of four gene lists" width="760"></a>

The overlap of four synthetic gene lists (#660): the host's intersections, largest first, as category bars, over the membership matrix in a subplot that follows their x. The matrix is a tile matrix with a dot in every cell, dark where the set is a member, and a line series joins each intersection's members. A track docked to the matrix's left (#647) draws the host's set sizes as bars that grow to the left on an inverted axis.

**Code:** [bio_matrices.rs](../examples/bio_matrices.rs), `upset`

**Theme:** the documented look (`Theme::default()`)

**Run:** `cargo run --locked -p figgy-renderer --example bio_matrices -- target/bio-matrices`

## Single-cell dot plot

<a href="../examples/bio_matrices.rs"><img src="../assets/gallery-dotplot.png" alt="Dot plot of marker genes by cell type" width="760"></a>

Eight marker genes in six cell types (#654): each dot's area follows the fraction of cells expressing the gene (`TileSizeMap`) and its colour the mean expression through the colourbar, both host values. The size key is a second tile matrix with the same size map, in a subplot.

**Code:** [bio_matrices.rs](../examples/bio_matrices.rs), `dot_plot`

**Theme:** the documented look (`Theme::default()`)

**Run:** `cargo run --locked -p figgy-renderer --example bio_matrices -- target/bio-matrices`

## Circular synteny plot

<a href="../examples/comparative_genomics.rs"><img src="../assets/gallery-synteny-circos.png" alt="Circular synteny plot of two genomes" width="760"></a>

Two synthetic genomes as the segments of one circular genomic axis (#668, #649): a ring of chromosomes (a thick line that follows the circle) and the syntenic blocks as ribbons through the centre, coloured by genome A's chromosome; inverted blocks twist.

**Code:** [comparative_genomics.rs](../examples/comparative_genomics.rs), `synteny_circos`

**Theme:** the documented look (`Theme::default()`)

**Run:** `cargo run --locked --release -p figgy-renderer --example comparative_genomics -- target/comparative-genomics`

## Linear synteny plot

<a href="../examples/comparative_genomics.rs"><img src="../assets/gallery-linear-synteny.png" alt="Three genomes stacked as rows with syntenic blocks between them" width="760"></a>

Three synthetic genomes stacked as the rows of one genomic axis (#668): each row lays its chromosomes out from the left with the same scale and names them on its own line, the left axis names the rows, and the blocks between neighbouring rows are ribbons, coloured by the upper chromosome. The chromosomes are horizontal range bars.

**Code:** [comparative_genomics.rs](../examples/comparative_genomics.rs), `linear_synteny`

**Theme:** the documented look (`Theme::default()`)

**Run:** `cargo run --locked --release -p figgy-renderer --example comparative_genomics -- target/comparative-genomics`

## Genome dot plot

<a href="../examples/comparative_genomics.rs"><img src="../assets/gallery-genome-dot-plot.png" alt="Whole-genome dot plot of genome A against genome B" width="760"></a>

The same blocks as anchor points on two genomic axes (#668): genome A along x, genome B along y; inverted blocks run down.

**Code:** [comparative_genomics.rs](../examples/comparative_genomics.rs), `dot_plot`

**Theme:** the documented look (`Theme::default()`)

**Run:** `cargo run --locked --release -p figgy-renderer --example comparative_genomics -- target/comparative-genomics`

## Sashimi plot

<a href="../examples/comparative_genomics.rs"><img src="../assets/gallery-sashimi.png" alt="Sashimi plot of a gene in two conditions" width="760"></a>

RNA-seq coverage of one gene in two conditions (#670): the splice junctions are ribbon arcs rising from the coverage at their ends, their stroke width from the read count, over the gene's exons in a subplot.

**Code:** [comparative_genomics.rs](../examples/comparative_genomics.rs), `sashimi`

**Theme:** the documented look (`Theme::default()`)

**Run:** `cargo run --locked --release -p figgy-renderer --example comparative_genomics -- target/comparative-genomics`

## Sashimi plot with compressed introns

<a href="../examples/comparative_genomics.rs"><img src="../assets/gallery-sashimi-compressed.png" alt="Sashimi plot of a gene with its introns compressed" width="760"></a>

The same sashimi plot with the gene's introns compressed (#670): the axis keeps each exon at full scale and draws every intron and flank at 3% of the exons' length. The columns are the same; the ticks print base pairs in the exons.

**Code:** [comparative_genomics.rs](../examples/comparative_genomics.rs), `sashimi`

**Theme:** the documented look (`Theme::default()`)

**Run:** `cargo run --locked --release -p figgy-renderer --example comparative_genomics -- target/comparative-genomics`

## Sankey diagram

<a href="../examples/flow_charts.rs"><img src="../assets/gallery-sankey.png" alt="Sankey diagram of haematopoietic differentiation" width="760"></a>

Cells moving between states at three time points (#678): the host gives each link's count; the renderer sums them per node and lays out the nodes and the bands in them. Each band takes the colour of the state it leaves; the names are the node series' value labels and can be dragged.

**Code:** [flow_charts.rs](../examples/flow_charts.rs), `sankey`

**Theme:** the documented look (`Theme::default()`)

**Run:** `cargo run --locked --release -p figgy-renderer --example flow_charts -- target/flow-charts`

## Chord diagram

<a href="../examples/flow_charts.rs"><img src="../assets/gallery-chord.png" alt="Chord diagram of ligand-receptor interactions between cell types" width="760"></a>

Ligand-receptor interactions between eight cell types (#677) on a polar chart: one ring sector per cell type, sized by its interactions, and a band from each sender's ligands to each receiver's receptors, in the sender's colour; the names sit past the rim.

**Code:** [flow_charts.rs](../examples/flow_charts.rs), `chord`

**Theme:** the documented look (`Theme::default()`)

**Run:** `cargo run --locked --release -p figgy-renderer --example flow_charts -- target/flow-charts`
## Ridgeline plot

<a href="../examples/ridgeline_biplot.rs"><img src="../assets/gallery-ridgeline.png" alt="Ridgeline plot of one gene's expression across eight cell types" width="760"></a>

One gene's expression in eight cell types (#681). Each ridge is the host's density curve over a shared grid, a line series filled to its baseline; the chart's line offsets stack the ridges a fixed step apart, so the y axis carries no values. The names sit at each ridge's baseline as text annotations.

**Code:** [ridgeline_biplot.rs](../examples/ridgeline_biplot.rs), `ridgeline`

**Theme:** the documented look (`Theme::default()`), with the cell types' own colours

**Run:** `cargo run --locked -p figgy-renderer --example ridgeline_biplot -- target/ridgeline-biplot`

## PCA biplot

<a href="../examples/ridgeline_biplot.rs"><img src="../assets/gallery-biplot.png" alt="PCA biplot of 150 samples with gene loadings" width="760"></a>

The first two principal components of 150 samples in three conditions (#682), with the explained variance in the axis titles. The genes' loadings are one vector series: the host scales each loading into score units once, and that column is both the arrow's anchor (its tip sits there) and its components, so every arrow runs back to the origin and a click picks the gene whose tip is nearest. Gene names sit beyond the tips.

**Code:** [ridgeline_biplot.rs](../examples/ridgeline_biplot.rs), `biplot`

**Theme:** the documented look (`Theme::default()`)

**Run:** `cargo run --locked -p figgy-renderer --example ridgeline_biplot -- target/ridgeline-biplot`

## Swimmer plot

<a href="../examples/clinical_trials.rs"><img src="../assets/gallery-swimmer.png" alt="Swimmer plot of 28 patients' time on treatment" width="760"></a>

28 synthetic patients' time on treatment, longest first (#675). The bars are one range bar series on a categorical patient axis, coloured by best response through a state column; first response, progression, death and ongoing treatment are marker series on the patients' rows.

**Code:** [clinical_trials.rs](../examples/clinical_trials.rs), `swimmer`

**Theme:** the documented look (`Theme::default()`)

**Run:** `cargo run --locked -p figgy-renderer --example clinical_trials -- target/clinical-trials`

## Spider plot

<a href="../examples/clinical_trials.rs"><img src="../assets/gallery-spider.png" alt="Spider plot of the same patients' change in target lesions" width="760"></a>

The same patients' change in the sum of target lesions at each scan (#683). Each response class is one line series with markers, its patients separated by NaN rows; reference lines mark the baseline and the +20 % progression and −30 % response thresholds.

**Code:** [clinical_trials.rs](../examples/clinical_trials.rs), `spider`

**Theme:** the documented look (`Theme::default()`)

**Run:** `cargo run --locked -p figgy-renderer --example clinical_trials -- target/clinical-trials`

## Kaplan-Meier survival

<a href="../examples/survival_forest.rs"><img src="../assets/gallery-kaplan-meier.png" alt="Kaplan-Meier survival of two trial arms with a number-at-risk table" width="760"></a>

Two synthetic arms of 120 patients (#655). The host computes each arm's Kaplan-Meier estimate: a `StepPost` line series per arm and a marker series of crosses at the censored patients. The number at risk every six months is one table annotation (`AnnotationKind::Table`) under the time axis: each cell is centred on its month, a cell zoomed out of view is not drawn, and the fitted layout keeps room for the table past the axis title.

**Code:** [survival_forest.rs](../examples/survival_forest.rs), `kaplan_meier`

**Theme:** the documented look (`Theme::default()`), with the arms' colours

**Run:** `cargo run --locked -p figgy-renderer --example survival_forest -- target/survival-forest`

## Forest plot

<a href="../examples/survival_forest.rs"><img src="../assets/gallery-forest.png" alt="Forest plot of nine studies' hazard ratios with estimate and weight columns" width="760"></a>

Nine synthetic studies and their pooled estimate (#676) on a logarithmic hazard-ratio axis with labelled extra ticks. The intervals are one line series broken by NaN, the estimates a square marker series on a categorical study axis, the pooled estimate a polygon annotation and the line of no effect a reference line. The ratios and the weights are a table annotation right of the plot, one column per line, each cell on its study's row.

**Code:** [survival_forest.rs](../examples/survival_forest.rs), `forest`

**Theme:** the documented look (`Theme::default()`)

**Run:** `cargo run --locked -p figgy-renderer --example survival_forest -- target/survival-forest`

## Clustered heatmap

<a href="../examples/bio_matrices.rs"><img src="../assets/gallery-clustered-heatmap.png" alt="Clustered heatmap of 30 genes in 16 samples with dendrograms and sample strips" width="760"></a>

The z-scores of 30 synthetic genes in 16 samples (#659) as a dense tile matrix through a blue-to-red colourbar, with the host's average-linkage clusterings of the genes and the samples as dendrograms (#646) in tracks docked to the left and the top (#647), and the samples' tissue and batch as two strips between the sample tree and the matrix. Each tree's leaf order is its axis' `category_order`, so the matrix keeps the host's gene-major value column and the trees, strips and labels line up with its reordered rows and columns.

**Code:** [bio_matrices.rs](../examples/bio_matrices.rs), `clustered_heatmap`

**Theme:** the documented look (`Theme::default()`), with a custom diverging ramp

**Run:** `cargo run --locked -p figgy-renderer --example bio_matrices -- target/bio-matrices`

## SBS96 mutational spectrum

<a href="../examples/sbs96.rs"><img src="../assets/gallery-sbs96.png" alt="SBS96 mutational spectrum of one tumour" width="760"></a>

One synthetic tumour's single base substitutions in the 96 trinucleotide contexts (#673), as the host's shares: one category bar series, each substitution class in its conventional colour through per-bar overrides. A track docked above the plot (#647) draws the class bands as a one-row tile matrix (#648). Each context label stacks its three bases top to bottom, and the x axis' `category_groups` name the six classes.

**Code:** [sbs96.rs](../examples/sbs96.rs)

**Theme:** the documented look (`Theme::default()`), with the classes' colours

**Run:** `cargo run --locked -p figgy-renderer --example sbs96 -- target/sbs96`

## Multiple sequence alignment

<a href="../examples/bio_matrices.rs"><img src="../assets/gallery-msa.png" alt="Multiple sequence alignment of 24 protein sequences with residue letters coloured by residue, and a conservation track" width="760"></a>

24 synthetic sequences of a protein family over 120 alignment columns (#672): a dense tile matrix whose glyph column is the host's residue code, one glyph per amino acid coloured by property class in the manner of the ClustalX scheme, and a gap's code past the glyph table, so it leaves the background cell. The host's conservation score (the share of the column's most common residue) is a step line with a fill in a track docked above the alignment (#647). The x axis prints columns from 1 through its unit. The residue letters are a second tile matrix over the same code column, with `TileShape::Letter` glyphs in dark ink: each letter is as tall as its cell and hidden where the cell is shorter than `letter_min_px`.

**Code:** [bio_matrices.rs](../examples/bio_matrices.rs), `alignment`

**Theme:** the documented look (`Theme::default()`), with the residue colours

**Run:** `cargo run --locked -p figgy-renderer --example bio_matrices -- target/bio-matrices`

## Mutation lollipop plot

<a href="../examples/mutation_lollipop.rs"><img src="../assets/gallery-mutation-lollipop.png" alt="Mutation lollipop plot of a protein with its domains" width="760"></a>

The somatic mutations of a synthetic 600-residue protein across a cohort (#656): each mutated residue is a stem as tall as the number of samples mutated there, its head in the colour of the class most of them carry (one stem series per class, the host's split), and the hotspots are named by their protein change in text annotations the host places. Under the plot, a subplot that follows the same x draws the protein as a backbone line with its domains as range bars, coloured by row and labelled with their names.

**Code:** [mutation_lollipop.rs](../examples/mutation_lollipop.rs), `main`

**Theme:** the documented look (`Theme::default()`), with the classes' and domains' own colours

**Run:** `cargo run --locked --release -p figgy-renderer --example mutation_lollipop -- target/mutation-lollipop`

## Annotated MS/MS spectrum

<a href="../examples/msms_spectrum.rs"><img src="../assets/gallery-msms.png" alt="Annotated MS/MS spectrum over a mirrored library spectrum" width="760"></a>

The fragment spectrum of the tryptic peptide LGEYGFQNALIVR (#657): peaks as stems without heads, those the host matched to b ions in blue and to y ions in red, the unmatched peaks in grey, each matched peak named. The m/z of every fragment is the host's, from the residue masses. Below, a library spectrum of the same peptide hangs down from zero: a subplot on the same m/z axis whose intensity axis is inverted, so its values stay positive and read in percent.

**Code:** [msms_spectrum.rs](../examples/msms_spectrum.rs), `main`

**Theme:** the documented look (`Theme::default()`), with the ion classes' own colours

**Run:** `cargo run --locked --release -p figgy-renderer --example msms_spectrum -- target/msms`

## Single-cell trajectory

<a href="../examples/trajectory.rs"><img src="../assets/gallery-trajectory.png" alt="Cells of a branching differentiation coloured by pseudotime under the fitted trajectory" width="760"></a>

40,000 synthetic cells of a differentiation that branches into two fates (#680), in a 2D embedding, each coloured by its pseudotime through the colourbar. The trajectory the host fitted runs over them as line series, a trunk and one curve per fate, with arrowhead annotations pointing the way time runs; the root, the branch point and the fates are marked and named.

**Code:** [trajectory.rs](../examples/trajectory.rs), `main`

**Theme:** the documented look (`Theme::default()`), with viridis on the colourbar

**Run:** `cargo run --locked --release -p figgy-renderer --example trajectory -- target/trajectory`

## Gene trends along pseudotime

<a href="../examples/trajectory.rs"><img src="../assets/gallery-pseudotime.png" alt="Three genes' expression against pseudotime with smoothed trends" width="760"></a>

The same cells' expression of three genes against pseudotime, faint: a progenitor gene in every cell, and a gene for each fate in the cells of its lineage. Over each, the host's trend, a Gaussian kernel mean over pseudotime; the branch point is a dashed reference line.

**Code:** [trajectory.rs](../examples/trajectory.rs), `main`

**Theme:** the documented look (`Theme::default()`), with the genes' own colours

**Run:** `cargo run --locked --release -p figgy-renderer --example trajectory -- target/trajectory`

## Clonal evolution (fish plot)

<a href="../examples/fish_plot.rs"><img src="../assets/gallery-fish.png" alt="A tumour's clones over 100 weeks as a fish plot, a resistant subclone taking over after therapy" width="760"></a>

Eight synthetic clones of a tumour over 100 weeks (#674), drawn by one fish series. The host gives each clone's parent and its cancer cell fraction at every time, its descendants included; the renderer lays every clone out inside its parent, centred, once when the fish column is registered, and draws each edge as a monotone curve through the samples. Therapy starts at week 60: the sensitive clones shrink and a resistant subclone that was barely present takes over.

**Code:** [fish_plot.rs](../examples/fish_plot.rs), `main`

**Theme:** the documented look (`Theme::default()`), clones coloured by category

**Run:** `cargo run --locked --release -p figgy-renderer --example fish_plot -- target/fish-plot`

## Clonal evolution (Muller plot)

<a href="../examples/fish_plot.rs"><img src="../assets/gallery-muller.png" alt="The same clones stacked from their parents' bottom edge as a Muller plot" width="760"></a>

The same clones with `FishLayout::Stacked`: each clone sits on its parent's lower edge, after its earlier siblings, so the bands fill the tumour from the bottom up.

**Code:** [fish_plot.rs](../examples/fish_plot.rs), `main`

**Theme:** the documented look (`Theme::default()`), clones coloured by category

**Run:** `cargo run --locked --release -p figgy-renderer --example fish_plot -- target/fish-plot`

## Sequence logo

<a href="../examples/sequence_logo.rs"><img src="../assets/gallery-sequence-logo.png" alt="Sequence logo of a 16-position transcription factor binding motif" width="760"></a>

A synthetic transcription factor motif of 16 positions (#671). The host computes each position's information content (2 bits minus the entropy of its base frequencies) and each base's height, its frequency times that content. Each base is one category bar series whose bars draw its letter (`CategoryBarSeries::letter`), stretched to the bar, and the group stacks each position's bars by size (`StackOrder::Ascending`), so the most frequent base stands on top. Picks, the highlight and the value labels are the bars'.

**Code:** [sequence_logo.rs](../examples/sequence_logo.rs)

**Theme:** the documented look (`Theme::default()`), with the bases' conventional colours

**Run:** `cargo run --locked -p figgy-renderer --example sequence_logo -- target/sequence-logo`

## Circos plot

<a href="../examples/circos.rs"><img src="../assets/gallery-circos.png" alt="Circos plot of a synthetic human genome: cytoband ideogram, copy-number, heatmap and coverage rings, and structural-variant links" width="760"></a>

A synthetic human genome wound round a circle (#666), from the outside in: the chromosome ideogram as cytobands (range bars drawn as annular sectors on the polar genome axis, the centromeres red), a copy-number ring (log2 ratio per 1 Mb bin as points coloured by value), a heatmap ring (a class per 5 Mb bin, range bars again), a coverage ring (a filled line) and structural-variant links (ribbons between the two breakpoints' intervals, translocations red). The ideogram is the parent; every other ring is a polar subplot docked inside it (`DockSide::Inner`), sharing the genome axis through `link_x`, so the rings' annuli follow the parent's size and a pointer belongs to the ring under it.

**Code:** [circos.rs](../examples/circos.rs), [support/circos.rs](../examples/support/circos.rs)

**Theme:** the documented look (`Theme::default()`), with the stain and class colours

**Run:** `cargo run --locked --release -p figgy-renderer --example circos -- target/circos`

## Spatial omics: cells by type

<a href="../examples/spatial_omics.rs"><img src="../assets/gallery-spatial-cells.png" alt="A synthetic tissue section with 6,884 segmented cells coloured by cell type over the stained image" width="760"></a>

A synthetic tissue section as an imaging platform exports it (#661): the stained image as an `RgbImage` series and the segmented cells over it as one polygon series, each cell filled by its cluster code through a category table. The host computes the image, the cell boundaries (a Voronoi split of the nuclei) and the cluster codes; the outlines are one ragged column of `f32` vertex x with `u32` offsets, one group per cell, beside a `f32` y column.

**Code:** [spatial_omics.rs](../examples/spatial_omics.rs), `main`

**Theme:** the documented look (`Theme::default()`), with the cell types' own colours

**Run:** `cargo run --locked --release -p figgy-renderer --example spatial_omics -- target/spatial-omics`

## Spatial omics: transcripts

<a href="../examples/spatial_omics.rs"><img src="../assets/gallery-spatial-transcripts.png" alt="A 160 by 120 micron window of the same section with every transcript coloured by gene" width="760"></a>

A 160 × 120 µm window of the same registered columns: the cells as outlines and every decoded transcript as one scatter series coloured by its gene code through the point style table. A pick answers the transcript or the cell under the cursor.

**Code:** [spatial_omics.rs](../examples/spatial_omics.rs), `main`

**Theme:** the documented look (`Theme::default()`), with the genes' own colours

**Run:** `cargo run --locked --release -p figgy-renderer --example spatial_omics -- target/spatial-omics`

## Karyotype ideogram

<a href="../examples/ideogram.rs"><img src="../assets/gallery-karyotype.png" alt="The 24 human chromosomes with their GRCh38 cytogenetic bands and copy-number calls" width="760"></a>

The 24 human chromosomes with their 862 GRCh38 cytogenetic bands from the bundled UCSC band table (#679), on a categorical x axis with position down an inverted y axis. Three polygon series: the bands filled by stain class through a category table, the chromosome outlines, and synthetic copy-number calls beside the chromosomes (gains right, losses left). The host turns each band into a polygon, with the round ends and the narrowing at the centromere.

**Code:** [ideogram.rs](../examples/ideogram.rs), `main`

**Theme:** the documented look (`Theme::default()`), with the conventional stain colours

**Run:** `cargo run --locked --release -p figgy-renderer --example ideogram -- target/ideogram`

## Multichannel fluorescence image

<a href="../examples/fluorescence_channels.rs"><img src="../assets/gallery-fluorescence.png" alt="Cultured cells in three fluorescence channels: nuclei in blue, membranes in green and probe spots in magenta" width="760"></a>

A synthetic 384 by 384 pixel field of cultured cells (0.25 µm pixels) as one channel image series (#662): one grayscale matrix per dye, each shown in its own colour through its own contrast window and gamma and added, as a microscope viewer does. Nuclei are blue (a DNA stain), membranes green and single-molecule probe spots magenta. A fourth, far-red channel is registered but hidden (`visible: false`): it keeps its matrix and settings and adds nothing. The legend lists the drawn channels. A window, gamma, colour or visibility edit rewrites one channel entry and uploads no pixel.

**Code:** [fluorescence_channels.rs](../examples/fluorescence_channels.rs), `main`

**Theme:** the documented look (`Theme::default()`), with the dyes' own colours

**Run:** `cargo run --locked -p figgy-renderer --example fluorescence_channels -- target/fluorescence`

## Hi-C contact map

<a href="../examples/hic_contact_map.rs"><img src="../assets/gallery-hic.png" alt="Hi-C contact map of a 2 Mb region with three domains along the diagonal and two loops" width="760"></a>

A synthetic Hi-C matrix of chr8:126–128 Mb at 10 kb resolution (#663): 200 by 200 bins of normalized contact frequency as a heatmap, through a logarithmic colour bar from white to red, rows running down from the top as contact map viewers draw them. Topologically associating domains show as squares along the diagonal and two loops as points off it. Each matrix column is one bin, so the GPU column pool holds the only copy.

**Code:** [hic_contact_map.rs](../examples/hic_contact_map.rs), `chart`

**Theme:** the documented look (`Theme::default()`), with a white-to-red colour map

**Run:** `cargo run --locked -p figgy-renderer --example hic_contact_map -- target/hic`

## Hi-C contact map turned 45°

<a href="../examples/hic_contact_map.rs"><img src="../assets/gallery-hic-triangle.png" alt="The same Hi-C matrix turned 45 degrees: domains are triangles along the genomic axis" width="760"></a>

The same matrix drawn with `FieldProjection::Diagonal`: the diagonal lies along the genomic axis and the height is the distance between the two bins, so domains are triangles and loops their apexes. The distance axis stops at 1 Mb, as genome browsers crop it, and the plot cuts the cells above it. The turned view uploads nothing more: the renderer maps each pixel back to its cell.

**Code:** [hic_contact_map.rs](../examples/hic_contact_map.rs), `triangle_chart`

**Theme:** the documented look (`Theme::default()`), with a white-to-red colour map

**Run:** `cargo run --locked -p figgy-renderer --example hic_contact_map -- target/hic`

## Predicted aligned error (PAE)

<a href="../examples/alphafold_pae.rs"><img src="../assets/gallery-pae-matrix.png" alt="Predicted aligned error matrix of the U1A protein with one block of cells selected" width="760"></a>

A predicted aligned error matrix (#667) of the U1A protein (chain A of PDB entry 1URN, Oubridge et al., Nature 372, 1994; wwPDB data, CC0 1.0) as a heatmap: residue `i` (aligned) against residue `j` (scored), the expected error in Å through a green colour bar. The values are illustrative, computed by the host from the Cα trace as a prediction file would supply them. The host selects the block where the first helix is aligned and the second scored, as a box selection would, and reads the picked cells back with `ChartRef::selected_rows`.

**Code:** [alphafold_pae.rs](../examples/alphafold_pae.rs), `render`

**Theme:** the gallery chrome (`gallery::chart`), with a green colour map

**Run:** `cargo run --locked -p figgy-renderer --example alphafold_pae -- target/alphafold_pae`

## Structure coloured by pLDDT

<a href="../examples/alphafold_pae.rs"><img src="../assets/gallery-pae-structure.png" alt="The U1A protein as a cartoon coloured by pLDDT in the AlphaFold bands" width="760"></a>

The same protein as a cartoon coloured by its per-residue confidence (pLDDT, 0–100) in the AlphaFold bands. The residues the PAE selection names are written into a row set (`Renderer::upsert_row_set`) and the cartoon draws them highlighted through `highlight_rows` (#651): the host wires the two charts, the renderer only exports and imports rows.

**Code:** [alphafold_pae.rs](../examples/alphafold_pae.rs), `render`

**Theme:** the gallery chrome (`gallery::chart`), with the pLDDT bands as the colour map

**Run:** `cargo run --locked -p figgy-renderer --example alphafold_pae -- target/alphafold_pae`

## Pathway network

<a href="../examples/pathway_network.rs"><img src="../assets/gallery-pathway.png" alt="EGFR signalling pathway with about thirty proteins coloured by fold change" width="760"></a>

The EGFR signalling pathway, about thirty proteins (#669). Nodes are a scatter series, coloured by their log2 fold change in a treatment through the colour bar and sized by their number of partners; interactions are edge series that name the node series, so each edge reads its two end points from the node columns by row and is cut at their markers. Activations end in an arrow, inhibitions in a red bar, and bindings without a direction are grey. The layout is the host's hand-drawn diagram.

**Code:** [pathway_network.rs](../examples/pathway_network.rs), `pathway`

**Theme:** the documented look (`Theme::default()`), with a custom blue-white-red colour map

**Run:** `cargo run --locked --release -p figgy-renderer --example pathway_network -- target/pathway-network`

## Interactome

<a href="../examples/pathway_network.rs"><img src="../assets/gallery-interactome.png" alt="A synthetic interactome of 19,700 proteins and 283,000 interactions, every interaction drawn" width="760"></a>

A synthetic interactome the size of STRING 12.5's human network at high confidence: 19,700 proteins and 283,000 interactions, every interaction drawn, the proteins in communities on a ring placed by the host. An edge costs its two row numbers (8 bytes as whole-number `f32` columns); the end point positions are stored once, in the node columns. The example prints the registration and first export times; a second argument sets the interaction count.

**Code:** [pathway_network.rs](../examples/pathway_network.rs), `interactome`

**Theme:** the documented look (`Theme::default()`), with a turbo colour map by community

**Run:** `cargo run --locked --release -p figgy-renderer --example pathway_network -- target/pathway-network`

## Linked selection: cell embedding

<a href="../examples/linked_selection.rs"><img src="../assets/gallery-linked-embedding.png" alt="1800 cells in an embedding with one cluster selected" width="760"></a>

Linked selection across two charts (#651). 1800 cells of a synthetic single-cell experiment in an embedding; the host picks the cells of one cluster into the chart's picked selection, as a click or a lasso (`ChartMut::select_region`, #684) would, and reads them back with `ChartRef::selected_rows`.

**Code:** [linked_selection.rs](../examples/linked_selection.rs), `render`

**Theme:** `cool-slate`

**Run:** `cargo run --locked -p figgy-renderer --example linked_selection -- target/linked_selection`

## Linked selection: quality metrics

<a href="../examples/linked_selection.rs"><img src="../assets/gallery-linked-qc.png" alt="The same cells as total counts against mitochondrial fraction, the selected cells highlighted" width="760"></a>

The same cells as quality metrics, total counts against the mitochondrial fraction. The rows selected in the embedding are written to a row set with `Renderer::upsert_row_set`, and this chart's series highlights them through `highlight_rows`: the selected cluster is the low-count, high-mitochondrial group. The renderer only exports and imports rows; the host wires the charts.

**Code:** [linked_selection.rs](../examples/linked_selection.rs), `render`

**Theme:** `cool-slate`

**Run:** `cargo run --locked -p figgy-renderer --example linked_selection -- target/linked_selection`
