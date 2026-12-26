# Science diagrams

[← Gallery](../../../README.md#gallery) · [Lines, areas and stems](lines.md) · [Bars and distributions](distributions.md) · [Ranges and timelines](ranges.md) · [Fields and maps](fields.md) · [3D](3d.md) · [Polar and radial](polar.md) · **Science diagrams** · [Layouts and annotations](layouts.md) · [Styles and visual concepts](styles.md)

Click an image to open the example code that draws it. All data is synthetic
except the energy-level diagram, which draws the bundled NIST ASD exports for
He I; the images are native renderer output.
Each entry names the theme its example applies ([Themes](../USAGE.md#themes)):
a theme family, or a custom theme the example builds in its support code
(`examples/support/looks.rs`); some examples edit a copy first, such as the
palette order.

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

Alterations in 12 genes across 48 synthetic tumours as one tile matrix series (#648, #660): amplifications and deep deletions fill the cell, missense and truncating mutations are a bar across its middle third, fusions a triangle, over grey background cells. A cell with two alterations draws both, in entry order. The host sorts the genes by frequency and the samples by their altered genes; the entries keep their indices and both axes' `category_order` places them. The gene labels carry the host's frequencies, and the legend lists each glyph.

**Code:** [bio_matrices.rs](../examples/bio_matrices.rs), `oncoprint`

**Theme:** the documented look (`Theme::default()`), with the glyphs' own colours

**Run:** `cargo run --locked -p figgy-renderer --example bio_matrices -- target/bio-matrices`

## UpSet plot

<a href="../examples/bio_matrices.rs"><img src="../assets/gallery-upset.png" alt="UpSet plot of four gene lists" width="760"></a>

The overlap of four synthetic gene lists (#660): the host's intersections, largest first, as category bars, over the membership matrix in a subplot that follows their x. The matrix is a tile matrix with a dot in every cell, dark where the set is a member, and a line series joins each intersection's members. The set labels carry the host's set sizes.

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
