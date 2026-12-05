//! A synthetic protein–RNA complex for the cartoon series (#562): the
//! tests, the measurement and the gallery example build their scenes from
//! it. Nothing here is read from a structure file: the host builds ideal
//! secondary-structure elements and joins them with coil.
//!
//! - The protein (chain 0) is a three-stranded antiparallel β-sheet in the
//!   `z = 0` plane (strands 3.3 Å per residue along x, pleated ±0.9 Å in z,
//!   4.8 Å apart in y) packed against two α-helices behind it (3.6
//!   residues per turn, 1.5 Å rise, 2.3 Å radius, 9 Å below the sheet),
//!   joined by coil.
//! - The RNA (chain 1) is one strand of an A-form helix beside it: its
//!   phosphorus trace (8.7 Å radius, 2.8 Å rise, 32.7° per nucleotide),
//!   with each nucleotide's base as a small ring of atoms reaching in
//!   towards the helix axis, and its bonds, for a molecule series.
#![allow(dead_code)]

/// `SecondaryStructure` codes, as the host writes them.
pub const COIL: f64 = 0.0;
pub const HELIX: f64 = 1.0;
pub const STRAND: f64 = 2.0;
pub const NUCLEIC: f64 = 3.0;

/// The trace: one row per residue.
#[derive(Default, Clone)]
pub struct Trace {
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    pub z: Vec<f64>,
    pub structure: Vec<f64>,
    pub chain: Vec<f64>,
}

impl Trace {
    pub fn len(&self) -> usize {
        self.x.len()
    }

    pub fn point(&self, i: usize) -> [f64; 3] {
        [self.x[i], self.y[i], self.z[i]]
    }

    fn push(&mut self, p: [f64; 3], structure: f64, chain: f64) {
        self.x.push(p[0]);
        self.y.push(p[1]);
        self.z.push(p[2]);
        self.structure.push(structure);
        self.chain.push(chain);
    }

    fn last(&self) -> [f64; 3] {
        self.point(self.len() - 1)
    }

    /// `n` coil residues from the last row towards `to` (not reaching it),
    /// bowed out along `bow`.
    fn coil_to(&mut self, to: [f64; 3], n: usize, bow: [f64; 3], chain: f64) {
        let from = self.last();
        for k in 1..=n {
            let f = k as f64 / (n + 1) as f64;
            let lift = 4.0 * f * (1.0 - f);
            let p = [0, 1, 2].map(|a| from[a] + (to[a] - from[a]) * f + bow[a] * lift);
            self.push(p, COIL, chain);
        }
    }

    /// Append `other`'s rows, shifted by `offset`, with `chain` added to
    /// their chain ids.
    pub fn extend_shifted(&mut self, other: &Trace, offset: [f64; 3], chain: f64) {
        for i in 0..other.len() {
            let p = other.point(i);
            self.push(
                [p[0] + offset[0], p[1] + offset[1], p[2] + offset[2]],
                other.structure[i],
                other.chain[i] + chain,
            );
        }
    }
}

/// Atoms and bonds of the RNA's bases, for a molecule series.
#[derive(Default, Clone)]
pub struct Bases {
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    pub z: Vec<f64>,
    pub element: Vec<f64>,
    pub from: Vec<u32>,
    pub to: Vec<u32>,
}

impl Bases {
    fn atom(&mut self, p: [f64; 3], element: f64) -> u32 {
        self.x.push(p[0]);
        self.y.push(p[1]);
        self.z.push(p[2]);
        self.element.push(element);
        (self.x.len() - 1) as u32
    }

    fn bond(&mut self, a: u32, b: u32) {
        self.from.push(a);
        self.to.push(b);
    }
}

fn strand(t: &mut Trace, start: [f64; 3], dir: f64, n: usize, phase: usize) {
    for k in 0..n {
        let pleat = if (k + phase) % 2 == 0 { 0.9 } else { -0.9 };
        t.push(
            [start[0] + dir * 3.3 * k as f64, start[1], start[2] + pleat],
            STRAND,
            0.0,
        );
    }
}

/// An α-helix along x (`dir` ±1) from `start` (its axis), `n` residues.
fn helix(t: &mut Trace, start: [f64; 3], dir: f64, n: usize) {
    for k in 0..n {
        let a = (100.0 * k as f64).to_radians();
        t.push(
            [
                start[0] + dir * 1.5 * k as f64,
                start[1] + 2.3 * a.cos(),
                start[2] + 2.3 * a.sin(),
            ],
            HELIX,
            0.0,
        );
    }
}

/// The protein (91 residues): 3 strands, 2 helices and the coil between
/// them, chain 0.
pub fn protein() -> Trace {
    let mut t = Trace::default();
    t.push([-4.0, -6.0, 2.0], COIL, 0.0);
    t.push([-2.0, -3.0, 1.0], COIL, 0.0);
    strand(&mut t, [0.0, 0.0, 0.0], 1.0, 8, 0);
    t.coil_to([23.1, 4.8, 0.0], 4, [3.5, 0.0, 0.0], 0.0);
    strand(&mut t, [23.1, 4.8, 0.0], -1.0, 8, 1);
    t.coil_to([0.0, 9.6, 0.0], 4, [-3.5, 0.0, 0.0], 0.0);
    strand(&mut t, [0.0, 9.6, 0.0], 1.0, 8, 0);
    t.coil_to([27.0, 9.0, -9.0], 5, [3.0, 2.0, 0.0], 0.0);
    helix(&mut t, [27.0, 9.0, -9.0], -1.0, 18);
    t.coil_to([-1.0, 1.0, -9.0], 5, [-4.0, -2.0, -2.0], 0.0);
    helix(&mut t, [-1.0, 1.0, -9.0], 1.0, 17);
    t.coil_to([32.0, -8.0, -4.0], 11, [3.0, -3.0, 2.0], 0.0);
    t.push([32.0, -8.0, -4.0], COIL, 0.0);
    t
}

/// The RNA: `n` nucleotides of one A-form strand around the axis at
/// `(cx, cy)` along z from `z0`, chain `chain`; and its bases.
pub fn rna(n: usize, centre: [f64; 3], chain: f64) -> (Trace, Bases) {
    let mut t = Trace::default();
    let mut b = Bases::default();
    for k in 0..n {
        let a = (32.7 * k as f64).to_radians();
        let z = centre[2] + 2.8 * k as f64;
        let at = |r: f64, da: f64, dz: f64| {
            let a = a + da.to_radians();
            [centre[0] + r * a.cos(), centre[1] + r * a.sin(), z + dz]
        };
        let p = at(8.7, 0.0, 0.0);
        t.push(p, NUCLEIC, chain);
        // P, the sugar's C4' and C1', then a six-atom ring reaching in.
        let phosphorus = b.atom(p, 15.0);
        let c4 = b.atom(at(7.6, 8.0, -0.6), 6.0);
        let c1 = b.atom(at(6.3, 14.0, -0.8), 6.0);
        b.bond(phosphorus, c4);
        b.bond(c4, c1);
        let ring: Vec<u32> = (0..6)
            .map(|j| {
                let angle = (j as f64 * 60.0).to_radians();
                let r = 3.9 + 1.2 * angle.cos();
                let element = if j % 3 == 0 { 7.0 } else { 6.0 };
                b.atom(at(r, 18.0 + 16.0 * angle.sin(), -0.8), element)
            })
            .collect();
        b.bond(c1, ring[0]);
        for j in 0..6 {
            b.bond(ring[j], ring[(j + 1) % 6]);
        }
        let o = b.atom(at(2.6, 10.0, -0.8), 8.0);
        b.bond(ring[3], o);
    }
    (t, b)
}

/// The complex, sized like PDB 1URN: the protein (chain 0, 91 residues)
/// and a 21-nucleotide RNA (chain 1) beside it, in one trace of 112 rows,
/// and the RNA's bases.
pub fn complex() -> (Trace, Bases) {
    let mut trace = protein();
    let (rna, bases) = rna(21, [12.0, 30.0, -4.0], 1.0);
    trace.extend_shifted(&rna, [0.0; 3], 0.0);
    (trace, bases)
}

/// `copies` complexes on a square lattice 60 Å apart, each with its own
/// chain ids (two per copy): `complex()` repeated, for the scale scenes.
pub fn lattice(copies: usize) -> Trace {
    let (one, _) = complex();
    let side = (copies as f64).sqrt().ceil() as usize;
    let mut t = Trace::default();
    for copy in 0..copies {
        let offset = [
            (copy % side) as f64 * 60.0,
            (copy / side) as f64 * 60.0,
            0.0,
        ];
        t.extend_shifted(&one, offset, 2.0 * copy as f64);
    }
    t
}

/// The extent of the trace's rows on each axis.
pub fn extent(t: &Trace) -> [(f64, f64); 3] {
    let range = |v: &[f64]| {
        v.iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
                (lo.min(*x), hi.max(*x))
            })
    };
    [range(&t.x), range(&t.y), range(&t.z)]
}
